#![allow(clippy::disallowed_methods, clippy::disallowed_types)]
#![cfg(target_os = "macos")]

use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

use files::sandbox::macos::{arguments, set_limits, SANDBOX_EXEC};

const PROFILE: &str = r#"(version 1)
(allow default)
(deny file-write* (subpath (param "SEALED")))
(allow file-write* (subpath (param "OPEN")))"#;

fn confined(script: &str, sealed: &Path, open: &Path) -> (bool, String) {
    let output = Command::new(SANDBOX_EXEC)
        .args(arguments(PROFILE, &[("SEALED", sealed), ("OPEN", open)]))
        .args(["/bin/sh", "-c", script])
        .output()
        .unwrap();
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).trim().to_string(),
    )
}

#[test]
fn defines_follow_the_profile_as_name_value_pairs() {
    let folder = Path::new("/tmp/with space");
    let given = arguments("(version 1)", &[("HOME", folder), ("OUT", Path::new("/o"))]);
    let given: Vec<String> = given
        .iter()
        .map(|part| part.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        given,
        [
            "-p",
            "(version 1)",
            "-D",
            "HOME=/tmp/with space",
            "-D",
            "OUT=/o"
        ]
    );
    assert_eq!(arguments("p", &[]).len(), 2);
}

#[test]
fn a_confined_program_writes_only_where_its_profile_lets_it() {
    let scratch = tempfile::tempdir().unwrap();
    let base = scratch.path().canonicalize().unwrap();
    let sealed = base.join("sealed");
    let open = base.join("open");
    std::fs::create_dir_all(&sealed).unwrap();
    std::fs::create_dir_all(&open).unwrap();
    let (wrote, _) = confined(
        &format!("echo kept > '{}'", open.join("note").display()),
        &sealed,
        &open,
    );
    assert!(wrote);
    assert_eq!(
        std::fs::read_to_string(open.join("note")).unwrap(),
        "kept\n"
    );
    let (wrote, _) = confined(
        &format!("echo leaked > '{}'", sealed.join("note").display()),
        &sealed,
        &open,
    );
    assert!(!wrote);
    assert!(!sealed.join("note").exists());
}

#[test]
fn limits_set_before_a_program_starts_bind_it() {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "ulimit -n; ulimit -u"]);
    // SAFETY: the closure only calls setrlimit, which is async-signal-safe, in the forked child.
    unsafe {
        command.pre_exec(|| set_limits(&[(libc::RLIMIT_NOFILE, 64), (libc::RLIMIT_NPROC, 200)]));
    }
    let output = command.output().unwrap();
    assert!(output.status.success());
    let lines: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::to_string)
        .collect();
    assert_eq!(lines[0], "64");
    assert_eq!(lines[1], "200");
    let mut impossible = Command::new("/usr/bin/true");
    // SAFETY: as above; a resource the system doesn't have is refused, so the child never runs.
    unsafe {
        impossible.pre_exec(|| set_limits(&[(libc::RLIMIT_NOFILE, 32), (9999, 1)]));
    }
    let refused = impossible.status();
    assert!(refused.is_err() || !refused.unwrap().success());
}

#[test]
fn the_persons_terminal_writes_only_where_it_may() {
    let temp = tempfile::tempdir_in("/Users/Shared").unwrap();
    let base = temp.path().canonicalize().unwrap();
    let (home, workspace, lent) = (base.join("home"), base.join("thread"), base.join("lent"));
    for folder in [&home, &workspace, &lent] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let profile = files::sandbox::seatbelt::person_terminal_profile(&home, 1);
    let run = |script: &str| {
        Command::new(SANDBOX_EXEC)
            .args(arguments(
                &profile,
                &[
                    ("WRITE0", lent.as_path()),
                    ("WORKSPACE", workspace.as_path()),
                ],
            ))
            .args(["/bin/sh", "-c", script])
            .status()
            .unwrap()
            .success()
    };
    assert!(run(&format!("echo x > '{}/a'", workspace.display())));
    assert!(run(&format!(
        "echo x > '{}/a' && rm '{}/a'",
        lent.display(),
        lent.display()
    )));
    assert!(run(&format!(
        "echo x > '{}/.claude.json.backup'",
        home.display()
    )));
    assert!(run(&format!(
        "mkdir -p '{}/.zsh_sessions/s'",
        home.display()
    )));
    assert!(run("echo x > /dev/null && cat /etc/hosts > /dev/null"));
    assert!(!run(&format!("echo x > '{}/notes.txt'", home.display())));
    assert!(!run(&format!(
        "echo x > '{}/.claude.jsonx'",
        home.display()
    )));
    assert!(!run(&format!("rm -rf '{}'", base.join("home").display())));
    assert!(!home.join("notes.txt").exists());
    for folder in [".config/git", ".ssh", "Library/Keychains"] {
        std::fs::create_dir_all(home.join(folder)).unwrap();
    }
    assert!(!run(&format!(
        "printf '[core]\\n\\tfsmonitor = /tmp/x\\n' > '{}/.config/git/config'",
        home.display()
    )));
    assert!(!run(&format!("echo x > '{}/.gitconfig'", home.display())));
    assert!(!run(&format!("echo x >> '{}/.zshrc'", home.display())));
    assert!(!run(&format!(
        "echo x > '{}/.zcompdump-mac-5.9'",
        home.display()
    )));
    assert!(!run(&format!("echo x > '{}/.ssh/config'", home.display())));
    assert!(!run(&format!(
        "echo x > '{}/Library/Keychains/login.keychain-db'",
        home.display()
    )));
    let temp = std::env::temp_dir().canonicalize().unwrap();
    assert!(run(&format!(
        "echo x > '{}/misty-terminal-probe' && rm '{}/misty-terminal-probe'",
        temp.display(),
        temp.display()
    )));
    assert!(!run(&format!(
        "echo x > '{}/mh-0123abcd.sock'",
        temp.display()
    )));
}

#[test]
fn a_lent_folder_cannot_reach_the_files_the_persons_own_shells_and_git_run() {
    let temp = tempfile::tempdir_in("/Users/Shared").unwrap();
    let base = temp.path().canonicalize().unwrap();
    let (home, workspace) = (base.join("home"), base.join("thread"));
    std::fs::create_dir_all(home.join(".config/git")).unwrap();
    std::fs::create_dir_all(&workspace).unwrap();
    let profile = files::sandbox::seatbelt::person_terminal_profile(&home, 1);
    let run = |script: &str| {
        Command::new(SANDBOX_EXEC)
            .args(arguments(
                &profile,
                &[
                    ("WRITE0", home.join(".config").as_path()),
                    ("WORKSPACE", workspace.as_path()),
                ],
            ))
            .args(["/bin/sh", "-c", script])
            .status()
            .unwrap()
            .success()
    };
    assert!(run(&format!("echo x > '{}/.config/other'", home.display())));
    assert!(!run(&format!(
        "echo x > '{}/.config/git/config'",
        home.display()
    )));
}
