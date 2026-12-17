// Exercise the production Herdr plugin installer against a local repository.
// The process has no credentials. Git allows only file transport.
#![cfg(unix)]

use std::{fs, path::Path, process::Command};

const SOURCE: &str = "fixture/collection/nested";
const URL: &str = "https://github.com/fixture/collection.git";

fn command(home: &Path, binary: &str) -> Command {
    let mut cmd = Command::new(binary);
    cmd.current_dir(home)
        .env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .env("TMPDIR", home)
        .env("GIT_ALLOW_PROTOCOL", "file")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null");
    cmd
}

fn commit(home: &Path, version: &str) {
    let repo = home.join("repo");
    fs::create_dir_all(repo.join("nested")).unwrap();
    fs::write(
        repo.join("nested/herdr-plugin.toml"),
        format!(
            r#"id = "misty.fixture"
name = "Test"
version = "{version}"
min_herdr_version = "0.9.0"
[[build]]
command = ["/usr/bin/touch", "built"]
"#
        ),
    )
    .unwrap();
    let git = |args: &[&str]| {
        let result = command(home, "git")
            .current_dir(&repo)
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(result.status.success(), "{args:?} {result:?}");
    };
    if !repo.join(".git").exists() {
        git(&["init", "-b", "main"]);
    }
    git(&["add", "nested"]);
    git(&["commit", "-m", "fixture"]);
}

fn plugin(home: &Path, tag: char, args: &[&str], success: bool) -> String {
    let hash = tag.to_string().repeat(32);
    let root = home.join("tui").join(&hash);
    fs::create_dir_all(&root).unwrap();
    let output = command(home, env!("CARGO_BIN_EXE_misty-tui"))
        .env("GIT_CONFIG_COUNT", "1")
        .env(
            "GIT_CONFIG_KEY_0",
            format!("url.file://{}/repo.insteadOf", home.display()),
        )
        .env("GIT_CONFIG_VALUE_0", URL)
        .env("HERDR_CONFIG_PATH", root.join("config.toml"))
        .env("HERDR_SESSION", format!("misty-{hash}"))
        .env("HERDR_MANAGED_SESSION", format!("misty-{hash}"))
        .env("HERDR_SOCKET_PATH", root.join("a.sock"))
        .env("HERDR_MANAGED_SOCKET_PATH", root.join("a.sock"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_STATE_HOME", root.join("state"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_CACHE_HOME", root.join("cache"))
        .arg("plugin")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.success(), success, "{args:?} {output:?}");
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn scoped_install_update_and_uninstall_keep_other_sessions_and_user_config_intact() {
    let fixture = tempfile::tempdir_in("/tmp").unwrap();
    let home = fixture.path().canonicalize().unwrap();
    let run = |args: &[&str], ok: bool| plugin(&home, 'a', args, ok);
    commit(&home, "0.1.0");
    assert!(run(&["install", SOURCE], false).contains("--yes"));
    for bad_ref in ["--yes", "../branch", "dest:other"] {
        assert!(run(&["install", SOURCE, "--yes", "--ref", bad_ref], false)
            .contains("Invalid plugin Git reference"));
    }
    assert!(run(&["install", SOURCE, "--yes", "--ref", "main"], true).contains("0.1.0"));
    assert!(run(&["list"], true).contains("misty.fixture"));
    assert!(!plugin(&home, 'b', &["list"], true).contains("misty.fixture"));
    let config = run(&["config-dir", "misty.fixture"], true);
    let config = Path::new(config.trim());
    assert!(config.starts_with(home.join("tui").join("a".repeat(32))));
    fs::write(config.join("preference"), "keep").unwrap();
    commit(&home, "0.2.0");
    assert!(run(&["update", "misty.fixture", "--yes"], true).contains("0.2.0"));
    assert!(run(&["update", SOURCE, "--yes"], true).contains("already up to date"));
    assert!(run(&["uninstall", SOURCE], true).contains("Uninstalled misty.fixture"));
    assert!(!run(&["list"], true).contains("misty.fixture"));
    assert_eq!(
        fs::read_to_string(config.join("preference")).unwrap(),
        "keep"
    );
}
