use std::path::{Path, PathBuf};
use std::process::Command;

use storage::store::Store;

use super::clones;
use super::git::Git;
use super::remote::{checked_branch, checked_commit, checked_url, remote_key, repository_name};
use super::worktree;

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

fn head(place: &Place) -> String {
    sh(&place.clone, &["rev-parse", "HEAD"])
}

fn linked(place: &Place) {
    clones::link(
        &place.db,
        &place.git,
        ACCOUNT,
        "git@127.0.0.1:team/app",
        &place.clone,
        &[],
    )
    .unwrap();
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
    link(ACCOUNT,&first.clone).unwrap();
    link(ACCOUNT,&first.clone).unwrap();
    assert!(link(ACCOUNT,&other.clone).is_err());
    link("different",&other.clone).unwrap();
    assert_eq!(clones::lookup(&first.db, ACCOUNT, &key).unwrap().unwrap(), first.clone);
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
fn a_clone_is_the_top_of_a_repository_whose_remote_matches() {
    let place = place("clone");
    let key = remote_key(REMOTE).unwrap();
    let checked = clones::inspect(&place.git, &place.clone, &key, &[]).unwrap();
    assert_eq!(checked.root, place.clone);
    assert_eq!(checked.remote, "origin");
    assert!(clones::inspect(&place.git, &place.clone.join("src"), &key, &[]).is_err());
    let other =
        clones::inspect(&place.git, &place.clone, "github.com/someone/else", &[]).unwrap_err();
    assert!(other.contains("another repository"), "{other}");
    let mine =
        clones::inspect(&place.git, &place.clone, &key, &[place.base.join("person")]).unwrap_err();
    assert!(mine.contains("own data"), "{mine}");
    let elsewhere = place.base.join("elsewhere");
    sh(
        &place.clone,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            elsewhere.to_str().unwrap(),
        ],
    );
    assert!(clones::inspect(&place.git, &elsewhere, &key, &[]).is_err());
    sh(
        &place.clone,
        &["config", "filter.sneaky.clean", "touch /tmp/never"],
    );
    let filtered = clones::inspect(&place.git, &place.clone, &key, &[]).unwrap_err();
    assert!(filtered.contains("filters"), "{filtered}");
    sh(&place.clone, &["config", "--unset", "filter.sneaky.clean"]);
    assert!(clones::inspect(&place.git, &place.base.join("data"), &key, &[]).is_err());

    linked(&place);
    let listed = clones::list(&place.db, ACCOUNT).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].remote_key, key);
    assert_eq!(
        clones::lookup(&place.db, ACCOUNT, &key).unwrap(),
        Some(place.clone.clone())
    );
    clones::forget(&place.db, ACCOUNT, &key).unwrap();
    assert_eq!(clones::lookup(&place.db, ACCOUNT, &key).unwrap(), None);
}

#[test]
fn comparison_worktrees_require_the_exact_clone_account_and_detached_commit() {
    let place = place("comparison");
    let base = head(&place);
    linked(&place);
    let folder = |owner: &str, thread: &str, commit: &str| {
        worktree::comparison_folder(&place.db, owner, thread, commit)
    };
    assert!(folder(ACCOUNT, "missing", &base).is_err());
    let mut paths = Vec::new();
    for id in ["comparison-one", "comparison-two"] {
        let tree = worktree::ensure(&place.db, &place.git, ACCOUNT, id, REMOTE, &base, &[]).unwrap();
        assert_eq!(folder(ACCOUNT, id, &base).unwrap(), tree.folder);
        paths.push(tree.folder.clone());
        assert!(folder("other-account", id, &base).is_err());
        assert!(folder(ACCOUNT, id, &"ab".repeat(20)).is_err());
        std::fs::write(tree.folder.join(".git"), "gitdir: /nowhere\n").unwrap();
        assert!(folder(ACCOUNT, id, &base).is_err());
    }
    assert_ne!(paths[0], paths[1]);
}

#[test]
fn a_repository_thread_works_in_a_detached_worktree_at_its_base() {
    let place = place("worktree");
    let base = head(&place);
    std::fs::write(
        place.clone.join(".git/hooks/post-checkout"),
        "#!/bin/sh\ntouch \"$GIT_DIR/../hooked\"\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            place.clone.join(".git/hooks/post-checkout"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    std::fs::write(
        place.clone.join("notes.txt"),
        "the person's own untracked work",
    )
    .unwrap();
    linked(&place);
    let folder = crate::engines::chat_folder::thread_folder(&place.db, "thread-1").unwrap();
    std::fs::create_dir_all(folder.join(".misty-sync")).unwrap();
    std::fs::write(folder.join(".misty-sync/state.json"), "{}").unwrap();
    std::fs::create_dir_all(folder.join("outputs")).unwrap();
    std::fs::write(folder.join("outputs/report.md"), "made earlier").unwrap();

    let made = worktree::ensure(
        &place.db,
        &place.git,
        ACCOUNT,
        "thread-1",
        REMOTE,
        &base,
        &[],
    )
    .unwrap();
    assert_eq!(made.folder, folder);
    assert_eq!(sh(&folder, &["rev-parse", "HEAD"]), base);
    assert_eq!(sh(&folder, &["rev-parse", "--abbrev-ref", "HEAD"]), "HEAD");
    assert_eq!(
        std::fs::read_to_string(folder.join("README.md")).unwrap(),
        "hello\n"
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("outputs/report.md")).unwrap(),
        "made earlier"
    );
    assert_eq!(
        std::fs::read_to_string(folder.join(".misty-sync/state.json")).unwrap(),
        "{}"
    );
    assert_eq!(sh(&folder, &["status", "--porcelain"]), "");
    let exclude = std::fs::read_to_string(place.clone.join(".git/info/exclude")).unwrap();
    assert!(exclude.contains("/.misty-sync/") && exclude.contains("/outputs/"));
    assert!(
        !place.clone.join("hooked").exists() && !folder.join("hooked").exists(),
        "the person's hook ran"
    );
    assert!(sh(&place.clone, &["worktree", "list", "--porcelain"]).contains("locked"));
    assert_eq!(
        worktree::recorded(&place.db, ACCOUNT, "thread-1").unwrap(),
        Some(made.clone())
    );

    std::fs::write(folder.join(".git"), "gitdir: /nowhere\n").unwrap();
    assert_eq!(
        made.git(&place.git)
            .args(["rev-parse", "HEAD"])
            .run()
            .unwrap()
            .text(),
        base
    );
    let again = worktree::ensure(
        &place.db,
        &place.git,
        ACCOUNT,
        "thread-1",
        REMOTE,
        &base,
        &[],
    )
    .unwrap();
    assert_eq!(again, made);
    assert_eq!(sh(&folder, &["rev-parse", "HEAD"]), base);

    std::fs::write(
        folder.join("src/main.rs"),
        "fn main() { println!(\"changed\"); }\n",
    )
    .unwrap();
    std::fs::write(folder.join("new.txt"), "new").unwrap();
    worktree::forget_thread(&place.db, ACCOUNT, "thread-1").unwrap();
    assert!(!folder.exists());
    assert!(worktree::recorded(&place.db, ACCOUNT, "thread-1")
        .unwrap()
        .is_none());
    assert!(!sh(&place.clone, &["worktree", "list", "--porcelain"]).contains("thread-1"));
    assert_eq!(
        std::fs::read_to_string(place.clone.join("notes.txt")).unwrap(),
        "the person's own untracked work"
    );
    assert_eq!(
        std::fs::read_to_string(place.clone.join("src/main.rs")).unwrap(),
        "fn main() {}\n"
    );
    assert_eq!(head(&place), base);
}

#[test]
fn a_folder_holding_other_files_is_never_replaced() {
    let place = place("occupied");
    let base = head(&place);
    linked(&place);
    let folder = crate::engines::chat_folder::thread_folder(&place.db, "thread-2").unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("draft.md"), "keep me").unwrap();
    let refused = worktree::ensure(
        &place.db,
        &place.git,
        ACCOUNT,
        "thread-2",
        REMOTE,
        &base,
        &[],
    )
    .unwrap_err();
    assert!(refused.contains("already holds files"), "{refused}");
    assert_eq!(
        std::fs::read_to_string(folder.join("draft.md")).unwrap(),
        "keep me"
    );
    assert!(worktree::recorded(&place.db, ACCOUNT, "thread-2")
        .unwrap()
        .is_none());
}

#[test]
fn a_base_the_remote_cant_give_is_refused_without_touching_anything() {
    let place = place("missing");
    linked(&place);
    let absent = "0123456789abcdef0123456789abcdef01234567";
    let refused = worktree::ensure(
        &place.db,
        &place.git,
        ACCOUNT,
        "thread-3",
        REMOTE,
        absent,
        &[],
    )
    .unwrap_err();
    assert!(refused.contains("127.0.0.1"), "{refused}");
    let folder = crate::engines::chat_folder::thread_folder(&place.db, "thread-3").unwrap();
    assert!(!folder.exists());
    let unset = worktree::ensure(
        &place.db,
        &place.git,
        "account-2",
        "thread-3",
        REMOTE,
        &head(&place),
        &[],
    )
    .unwrap_err();
    assert!(unset.contains("Set up the repository"), "{unset}");
}

#[test]
fn a_worktree_whose_folder_went_is_tidied_away() {
    let place = place("tidy");
    let base = head(&place);
    linked(&place);
    let made = worktree::ensure(
        &place.db,
        &place.git,
        ACCOUNT,
        "thread-4",
        REMOTE,
        &base,
        &[],
    )
    .unwrap();
    std::fs::remove_dir_all(&made.folder).unwrap();
    worktree::tidy(&place.db);
    assert!(worktree::recorded(&place.db, ACCOUNT, "thread-4")
        .unwrap()
        .is_none());
    assert!(!made.admin.exists());
    assert!(!sh(&place.clone, &["worktree", "list", "--porcelain"]).contains("thread-4"));
    assert!(!made.folder.exists());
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

#[test]
fn worker_checkout_is_local_detached_scoped_and_never_replaces_another_folder() {
    use super::worker_checkout::{detached, existing};
    let place = place("worker");
    let base = head(&place);
    linked(&place);
    let parent = worktree::ensure(&place.db, &place.git, ACCOUNT, "parent", REMOTE, &base, &[]).unwrap();
    let child = format!("worker_{}", uuid::Uuid::new_v4());
    let create = |account: &str, current: &Path, id: &str| {
        detached(&place.db, &place.git, account, "parent", current, id, &[], None)
    };
    assert!(create("unknown", &parent.folder, &child).is_err());
    assert!(create(ACCOUNT, &place.clone, &child).is_err());
    assert!(create(ACCOUNT, &parent.folder, "../elsewhere").is_err());
    let occupied = format!("worker_{}", uuid::Uuid::new_v4());
    let occupied_path = crate::engines::chat_folder::working_folder(&place.db, &occupied).unwrap();
    assert!(create(ACCOUNT, &parent.folder, &occupied).is_err());
    assert!(occupied_path.is_dir());
    std::fs::write(parent.folder.join("src/main.rs"), "private edits").unwrap();
    let folder = create(ACCOUNT, &parent.folder, &child).unwrap();
    assert_ne!(folder, parent.folder);
    assert_eq!(std::fs::read_to_string(folder.join("src/main.rs")).unwrap(), "fn main() {}\n");
    assert_eq!(sh(&folder, &["rev-parse", "HEAD"]), base);
    assert_eq!(sh(&folder, &["rev-parse", "--abbrev-ref", "HEAD"]), "HEAD");
    std::fs::write(folder.join("result"), "kept").unwrap();
    assert_eq!(create(ACCOUNT, &parent.folder, &child).unwrap(), folder);
    assert_eq!(std::fs::read_to_string(folder.join("result")).unwrap(), "kept");
    assert_eq!(existing(&place.db, ACCOUNT, &child).unwrap(), folder);
    assert!(existing(&place.db, "unknown", &child).is_err());
    let aside = folder.with_extension("aside");
    std::fs::rename(&folder, &aside).unwrap();
    std::fs::create_dir(&folder).unwrap();
    assert!(existing(&place.db, ACCOUNT, &child).is_err());
    std::fs::remove_dir(&folder).unwrap();
    std::fs::rename(&aside, &folder).unwrap();
    assert_eq!(existing(&place.db, ACCOUNT, &child).unwrap(), folder);
    std::fs::write(parent.folder.join(".git"), "gitdir: /no").unwrap();
    assert!(create(ACCOUNT, &parent.folder, &child).is_err());
}

#[test]
fn worker_checkout_selects_only_an_existing_branch_in_an_account_linked_clone() {
    use crate::agents::run_control::worker_target::Selection;
    use super::worker_checkout::detached;
    use serde_json::json;

    let place = place("placement");
    linked(&place);
    let base = head(&place);
    let parent = worktree::ensure(&place.db, &place.git, ACCOUNT, "parent", REMOTE, &base, &[]).unwrap();
    let id = || format!("worker_{}", uuid::Uuid::new_v4());
    let create = |key: &str, input: serde_json::Value| {
        let target = Selection::requested(&input).unwrap().unwrap();
        detached(&place.db, &place.git, ACCOUNT, "parent", &parent.folder, key, &[], Some(&target))
    };
    let branch = json!({"worktree":"new-child","baseBranch":"release/test"});
    sh(&place.clone, &["tag", "release/test"]);
    assert!(create(&id(), branch.clone()).is_err());
    sh(&place.clone, &["branch", "release/test"]);
    assert_eq!(sh(&create(&id(), branch).unwrap(), &["rev-parse", "HEAD"]), base);
    let other = place.base.join("person").join("second");
    std::fs::create_dir_all(&other).unwrap();
    sh(&other, &["init", "-q", "-b", "trunk"]);
    let alternate = "https://github.com/acme/alternate.git";
    sh(&other, &["remote","add","origin",alternate]);
    std::fs::write(other.join("README"), "alternate repo").unwrap();
    sh(&other, &["add","README"]);
    sh(&other, &["commit","-q","-m","approved base"]);
    let top = json!({"worktree":"new-top-level","repo":"github.com/acme/alternate","baseBranch":"trunk"});
    let child = id();
    clones::link(&place.db, &place.git, "other", alternate, &other, &[]).unwrap();
    assert!(create(&child, top.clone()).is_err());
    clones::link(&place.db, &place.git, ACCOUNT, alternate, &other, &[]).unwrap();
    let result = create(&child, top.clone()).unwrap();
    assert_eq!(std::fs::read_to_string(result.join("README")).unwrap(), "alternate repo");
    assert_eq!(sh(&result, &["rev-parse","--abbrev-ref","HEAD"]), "HEAD");
    assert_eq!(sh(&result, &["rev-parse","HEAD"]), sh(&other, &["rev-parse","HEAD"]));
    assert!(!result.join("src/main.rs").exists());
    sh(&other, &["commit","--allow-empty","-q","-m","new base"]);
    assert!(create(&child,top.clone()).is_err());
    sh(&other, &["remote","set-url","origin","https://github.com/acme/changed"]);
    assert!(create(&id(),top).is_err());
}
