use std::path::{Path, PathBuf};
use std::process::Command;

use misty_core::storage::store::Store;

use super::clones;
use super::git::Git;
use super::remote::{checked_branch, checked_commit, checked_url, remote_key, repository_name};

const REMOTE: &str = "https://127.0.0.1:9/team/app.git";
const ACCOUNT: &str = "account-1";

struct Place {
    base: PathBuf,
    db: Store,
    clone: PathBuf,
    git: Git,
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn sh(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Misty Test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn place(name: &str) -> Place {
    let base = std::env::temp_dir().join(format!(
        "misty-repository-{name}-{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(base.join("data")).unwrap();
    let base = std::fs::canonicalize(base).unwrap();
    let db = Store::at(base.join("data").join("misty.db"));
    let clone = base.join("person").join("app");
    std::fs::create_dir_all(&clone).unwrap();
    sh(&clone, &["init", "-q"]);
    std::fs::write(clone.join("README.md"), "hello\n").unwrap();
    std::fs::create_dir_all(clone.join("src")).unwrap();
    std::fs::write(clone.join("src/main.rs"), "fn main() {}\n").unwrap();
    sh(&clone, &["add", "-A"]);
    sh(&clone, &["commit", "-q", "-m", "first"]);
    sh(&clone, &["remote", "add", "origin", REMOTE]);
    let git = Git::find().expect("git is installed on the test machine");
    Place {
        base,
        db,
        clone,
        git,
    }
}

#[test]
fn workbench_project_checkout_preserves_the_link_and_existing_directories() {
    let first = place("private-checkout");
    let other = place("second-copy");
    let key = remote_key(REMOTE).unwrap();
    let link = |account: &str, root: &Path| {
        let checked = clones::inspect(&first.git, root, &key, &[]).unwrap();
        clones::remember_project(&first.db, account, &key, checked)
    };
    link(ACCOUNT, &first.clone).unwrap();
    link(ACCOUNT, &first.clone).unwrap();
    assert!(link(ACCOUNT, &other.clone).is_err());
    link("different", &other.clone).unwrap();
    assert_eq!(
        clones::lookup(&first.db, ACCOUNT, &key).unwrap().unwrap(),
        first.clone
    );
    let parent = first.base.join("parent");
    let empty = parent.join("app");
    std::fs::create_dir_all(&empty).unwrap();
    let err = clones::clone_to(&first.git, REMOTE, &parent, &[], true).unwrap_err();
    assert!(err.contains("already exists"));
    assert!(std::fs::read_dir(empty).unwrap().next().is_none());
}

#[test]
fn remote_keys_match_the_servers() {
    let want = "github.com/misty-org/misty";
    for written in [
        "https://github.com/misty-org/misty",
        "https://GitHub.com/misty-org/misty.git",
        "https://github.com/misty-org/misty/",
        "https://github.com:443/misty-org/misty.git/",
        "ssh://git@github.com/misty-org/misty.git",
        "ssh://git@github.com:22/misty-org/misty",
        "git@github.com:misty-org/misty.git",
        "git@github.com:/misty-org/misty",
        "github.com:misty-org/misty.git",
    ] {
        assert_eq!(remote_key(written).as_deref(), Some(want), "{written}");
    }
    assert_eq!(
        remote_key("https://github.com/Misty-Org/Misty").as_deref(),
        Some("github.com/Misty-Org/Misty")
    );
    assert_eq!(
        repository_name("git@github.com:misty-org/misty.git").as_deref(),
        Some("misty")
    );
}

#[test]
fn only_remotes_git_reaches_without_a_secret_are_taken() {
    for valid in [
        "https://github.com/misty-org/misty",
        "https://git.example.com:8443/team/app.git/",
        "ssh://git@gitlab.example.com:2222/group/sub/app",
        "git@github.com:misty-org/misty.git",
        "gitserver:team/app",
        "  https://github.com/misty-org/misty  ",
    ] {
        assert!(checked_url(valid).is_ok(), "{valid}");
    }
    let long = format!("https://{}.com/x", "a".repeat(2048));
    for invalid in [
        "",
        "https://ana:token@github.com/misty-org/misty",
        "https://ana@github.com/misty-org/misty",
        "ssh://git:secret@github.com/misty-org/misty",
        "http://github.com/misty-org/misty",
        "file:///Users/ana/repo",
        "/Users/ana/repo",
        "../repo",
        "ext::sh -c touch% /tmp/pwned",
        "fd::17",
        "-uploadpack=touch /tmp/x",
        "git@github.com:-oProxyCommand=touch",
        "https://github.com/-misty",
        "https://github.com/misty org/misty",
        "https://github.com/misty\norg",
        "https://github.com/misty-org/misty?ref=main",
        "https://github.com/misty-org/misty#main",
        "https://github.com/",
        "https://-github.com/misty-org/misty",
        "C:repo",
        r"C:\Users\ana\repo",
        "git@github.com:",
        "https://github.com/misty-org%2Fmisty",
        "https://[::1]/team/app",
        "https://github.com:port/team/app",
        long.as_str(),
    ] {
        assert!(checked_url(invalid).is_err(), "{invalid:?}");
    }
}

#[test]
fn commits_and_branches_are_checked() {
    assert!(checked_commit(&"a1".repeat(20)).is_ok());
    assert!(checked_commit(&"0f".repeat(32)).is_ok());
    for bad in ["abc123", &"A1".repeat(20), "-a", ""] {
        assert!(checked_commit(bad).is_err(), "{bad}");
    }
    for fine in ["trunk", "release/2026.12"] {
        assert!(checked_branch(fine).is_ok());
    }
    for bad in [
        "-main",
        "a b",
        "a..b",
        "main.lock",
        "a~1",
        "/main",
        ".hidden",
        "feature/.x",
        "@",
    ] {
        assert!(checked_branch(bad).is_err(), "{bad}");
    }
}

#[test]
fn git_runs_without_the_callers_hooks_or_prompts() {
    let place = place("runner");
    std::fs::write(
        place.clone.join(".git/hooks/pre-commit"),
        "#!/bin/sh\nexit 1\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            place.clone.join(".git/hooks/pre-commit"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    std::fs::write(place.clone.join("more.txt"), "more").unwrap();
    sh(&place.clone, &["add", "more.txt"]);
    place
        .git
        .in_dir(&place.clone)
        .args([
            "-c",
            "user.name=Misty Test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-F",
            "-",
        ])
        .input(b"second\n".to_vec())
        .run()
        .unwrap();
    assert_eq!(sh(&place.clone, &["log", "-1", "--format=%s"]), "second");
    let refused = place
        .git
        .in_dir(&place.clone)
        .args([
            "-c",
            "user.name=Misty Test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--allow-empty",
            "-q",
            "-m",
            "third",
        ])
        .with_hooks()
        .run()
        .unwrap_err();
    assert!(
        refused.plain(None).starts_with("Git couldn't do that"),
        "{}",
        refused.plain(None)
    );
    let unreachable = place
        .git
        .in_dir(&place.clone)
        .network()
        .args(["ls-remote", "origin"])
        .run()
        .unwrap_err();
    assert!(
        unreachable
            .plain(Some("127.0.0.1"))
            .contains("couldn't reach 127.0.0.1"),
        "{}",
        unreachable.plain(Some("127.0.0.1"))
    );
    assert!(place.git.program().is_absolute());
}
