use super::*;

#[cfg(unix)]
fn script(dir: &std::path::Path, name: &str, body: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    downloads::make_executable(&path).unwrap();
    path
}

#[cfg(unix)]
fn shell(line: &str) -> Command {
    let mut command = Command::new("/bin/sh");
    command.arg("-c").arg(line);
    command
}

#[cfg(unix)]
#[tokio::test]
async fn a_capture_keeps_both_streams_and_the_exit_status() {
    let output = run_capture(
        &mut shell("echo out; echo err >&2; exit 4"),
        Duration::from_secs(10),
    )
    .await
    .unwrap();
    assert_eq!(output.stdout, "out\n");
    assert_eq!(output.stderr, "err\n");
    assert_eq!(output.status.and_then(|status| status.code()), Some(4));
    assert!(!output.timed_out);
}

#[cfg(unix)]
#[tokio::test]
async fn a_capture_is_cut_at_its_cap_and_still_drains_the_rest() {
    let output = run_capture_capped(
        &mut shell("head -c 100000 /dev/zero | tr '\\0' 'a'"),
        Duration::from_secs(10),
        10,
    )
    .await
    .unwrap();
    assert_eq!(output.stdout, "a".repeat(11));
    assert!(output.status.is_some_and(|status| status.success()));
}

#[cfg(unix)]
#[tokio::test]
async fn a_capture_that_runs_too_long_is_stopped() {
    let started = std::time::Instant::now();
    let output = run_capture(
        &mut shell("echo begun; sleep 30"),
        Duration::from_millis(300),
    )
    .await
    .unwrap();
    assert!(output.timed_out);
    assert!(output.status.is_none());
    assert!(started.elapsed() < Duration::from_secs(20));
}

#[tokio::test]
async fn a_program_that_isnt_there_is_an_error() {
    let mut command = Command::new("/definitely/not/a/program");
    assert!(run_capture(&mut command, Duration::from_secs(5))
        .await
        .is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn the_local_version_is_the_first_line_the_engine_prints() {
    let dir = tempfile::Builder::new().prefix("misty-").tempdir().unwrap();
    let bin = script(
        dir.path(),
        "engine",
        "[ \"$1\" = \"--version\" ] && printf '\\n  2.1.4 (Claude Code)\\nmore\\n'",
    );
    let probe = probe_local_version(&bin.to_string_lossy()).await;
    assert!(probe.installed);
    assert_eq!(probe.version.as_deref(), Some("2.1.4 (Claude Code)"));

    let silent = script(dir.path(), "silent", "exit 0");
    let probe = probe_local_version(&silent.to_string_lossy()).await;
    assert!(probe.installed);
    assert_eq!(probe.version, None);

    let missing = probe_local_version(&dir.path().join("none").to_string_lossy()).await;
    assert!(!missing.installed);
}

#[test]
fn a_tail_keeps_the_end_on_a_character_boundary() {
    assert_eq!(tail("  short \n", 100), "short");
    assert_eq!(tail("abcdef", 3), "def");
    assert_eq!(tail("aé", 1), "");
    assert_eq!(tail("xxé!", 2), "!");
}

#[test]
fn only_engines_with_a_status_command_are_asked_if_signed_in() {
    assert_eq!(sign_in_status_args("claude"), Some(&["auth", "status"][..]));
    assert_eq!(sign_in_status_args("codex"), Some(&["login", "status"][..]));
    assert_eq!(sign_in_status_args("nobody"), None);
}

#[cfg(unix)]
#[tokio::test]
async fn an_archive_unpacks_with_its_top_folder_stripped() {
    let dir = tempfile::Builder::new().prefix("misty-").tempdir().unwrap();
    let source = dir.path().join("src/pkg-1.0/bin");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("tool"), "#!/bin/sh\n").unwrap();
    let archive = dir.path().join("pkg.tar.gz");
    let made = std::process::Command::new("tar")
        .arg("-czf")
        .arg(&archive)
        .arg("-C")
        .arg(dir.path().join("src"))
        .arg("pkg-1.0")
        .status()
        .unwrap();
    assert!(made.success());

    let into = dir.path().join("out");
    downloads::unpack(&archive, &into, 1).await.unwrap();
    assert!(into.join("bin/tool").is_file());

    let whole = dir.path().join("whole");
    downloads::unpack(&archive, &whole, 0).await.unwrap();
    assert!(whole.join("pkg-1.0/bin/tool").is_file());

    std::fs::write(dir.path().join("bad.tar.gz"), "not an archive").unwrap();
    let error = downloads::unpack(&dir.path().join("bad.tar.gz"), &dir.path().join("bad"), 0)
        .await
        .unwrap_err();
    assert!(error.starts_with("Couldn't unpack"));
}

#[cfg(unix)]
#[test]
fn a_downloaded_program_is_made_runnable() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::Builder::new().prefix("misty-").tempdir().unwrap();
    let path = dir.path().join("tool");
    std::fs::write(&path, "x").unwrap();
    downloads::make_executable(&path).unwrap();
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o755);
    assert!(downloads::make_executable(&dir.path().join("missing")).is_err());
}

#[cfg(unix)]
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("misty-{name}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(unix)]
#[tokio::test]
async fn homebrew_uninstalls_its_package_quietly_and_says_when_it_cant() {
    use super::uninstall::{run, Removal};
    let dir = scratch("brew");
    let said = dir.join("said");
    let brew = script(
        &dir,
        "brew",
        &format!(
            "echo \"$@ $HOMEBREW_NO_AUTO_UPDATE $NONINTERACTIVE\" > '{}'",
            said.display()
        ),
    );
    let removal = Removal::Brew {
        brew: brew.clone(),
        name: "codex".into(),
        cask: true,
    };
    assert_eq!(removal.kind(), "brew");
    run("codex", "/opt/homebrew/bin/codex", removal)
        .await
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&said).unwrap(),
        "uninstall --cask codex 1 1\n"
    );

    let failing = script(&dir, "brew-fails", "echo 'Error: no such keg' >&2; exit 1");
    let error = run(
        "claude",
        "/opt/homebrew/bin/claude",
        Removal::Brew {
            brew: failing,
            name: "claude".into(),
            cask: false,
        },
    )
    .await
    .unwrap_err();
    assert!(
        error.starts_with("Homebrew couldn't uninstall it: "),
        "{error}"
    );
    assert!(error.contains("no such keg"), "{error}");

    let silent = script(&dir, "brew-silent", "exit 3");
    let error = run(
        "claude",
        "/opt/homebrew/bin/claude",
        Removal::Brew {
            brew: silent,
            name: "claude".into(),
            cask: false,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(error, "Homebrew couldn't uninstall it.");

    let missing = run(
        "claude",
        "/opt/homebrew/bin/claude",
        Removal::Brew {
            brew: dir.join("not-there"),
            name: "claude".into(),
            cask: false,
        },
    )
    .await
    .unwrap_err();
    assert!(missing.starts_with("Couldn't start Homebrew"), "{missing}");
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[tokio::test]
async fn a_makers_files_are_removed_and_missing_ones_skipped() {
    use super::uninstall::{run, Removal};
    let dir = scratch("maker-files");
    let bin = script(&dir, "claude", "echo 2.1.0");
    let versions = dir.join("share").join("claude");
    std::fs::create_dir_all(versions.join("2.1.0")).unwrap();
    std::fs::write(versions.join("2.1.0").join("claude"), "binary").unwrap();
    let link = dir.join("claude-link");
    std::os::unix::fs::symlink(&versions, &link).unwrap();
    let removal = Removal::Files(vec![
        bin.clone(),
        link.clone(),
        dir.join("never-there"),
        versions.clone(),
    ]);
    assert_eq!(removal.kind(), "maker");
    run("claude", &bin.to_string_lossy(), removal)
        .await
        .unwrap();
    assert!(!bin.exists());
    assert!(std::fs::symlink_metadata(&link).is_err());
    assert!(!versions.exists());
    assert!(dir.join("share").is_dir());
    let _ = std::fs::remove_dir_all(dir);
}
