use super::*;

#[cfg(unix)]
fn script(dir: &std::path::Path, name: &str, body: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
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
fn only_engines_with_a_status_command_are_asked_if_signed_in() {
    assert_eq!(sign_in_status_args("claude"), Some(&["auth", "status"][..]));
    assert_eq!(sign_in_status_args("codex"), Some(&["login", "status"][..]));
    assert_eq!(sign_in_status_args("nobody"), None);
}
