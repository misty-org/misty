// Run the production CLI in a disposable session. No host or external agent
// process is involved, and HOME and every XDG path belong to the fixture.
use std::{fs, path::Path, process::Command};

const HASH: &str = "0123456789abcdef0123456789abcdef";

fn cli(root: &Path, action: &str, target: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_misty-tui"));
    cmd.current_dir(root)
        .args(["integration", action, target])
        .env_clear()
        .env("HOME", root)
        .env("USERPROFILE", root)
        .env("HERDR_CONFIG_PATH", root.join("config.toml"))
        .env("HERDR_SESSION", format!("misty-{HASH}"))
        .env("HERDR_MANAGED_SESSION", format!("misty-{HASH}"))
        .env("HERDR_SOCKET_PATH", root.join("a.sock"))
        .env("HERDR_MANAGED_SOCKET_PATH", root.join("a.sock"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_STATE_HOME", root.join("state"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_CACHE_HOME", root.join("cache"));
    #[cfg(windows)]
    cmd.env("SystemRoot", std::env::var_os("SystemRoot").unwrap());
    cmd
}

fn isolated(home: &Path) -> std::path::PathBuf {
    let root = home.canonicalize().unwrap().join("tui").join(HASH);
    for folder in ["config/kilo", "config/opencode", "state", "cache", "data"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    root
}

#[test]
fn managed_integrations_install_and_uninstall_only_in_private_config() {
    let home = tempfile::tempdir().unwrap();
    let root = isolated(home.path());
    for (target, relative) in [
        ("opencode", "config/opencode/plugins/herdr-agent-state.js"),
        ("kilo", "config/kilo/plugin/herdr-agent-state.js"),
    ] {
        let script = root.join(relative);
        for var in [
            "HERDR_MANAGED_SESSION",
            "XDG_STATE_HOME",
            "HERDR_CONFIG_PATH",
        ] {
            let out = cli(&root, "install", target)
                .env_remove(var)
                .output()
                .unwrap();
            assert!(!out.status.success(), "{target} without {var}");
            assert!(!script.exists());
        }
        let out = cli(&root, "install", target).output().unwrap();
        assert!(out.status.success(), "{target}: {out:?}");
        assert!(script.is_file());
        let out = cli(&root, "uninstall", target).output().unwrap();
        assert!(out.status.success(), "{target}: {out:?}");
        assert!(!script.exists());
    }
    assert!(!root.join(".config").exists());
}

#[cfg(unix)]
#[test]
fn managed_integrations_refuse_redirected_files_and_directories() {
    let home = tempfile::tempdir().unwrap();
    let root = isolated(home.path());
    let other = home.path().join("other");
    fs::create_dir(&other).unwrap();
    std::os::unix::fs::symlink(&other, root.join("config/kilo/plugin")).unwrap();
    let config = other.join("cli.json");
    fs::write(&config, "{}").unwrap();
    fs::hard_link(&config, root.join("config/opencode/cli.json")).unwrap();
    for target in ["kilo", "opencode"] {
        for action in ["install", "uninstall"] {
            let out = cli(&root, action, target).output().unwrap();
            assert!(!out.status.success(), "{target} {action}");
        }
    }
    assert!(!other.join("herdr-agent-state.js").exists());
    assert_eq!(fs::read_to_string(config).unwrap(), "{}");
}
