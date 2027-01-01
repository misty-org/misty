use super::*;

#[cfg(unix)]
#[test]
fn the_same_build_number_can_still_need_a_terminal_host_upgrade() {
    assert!(needs_handoff(APP_VERSION, APP_VERSION, true));
    assert!(!needs_handoff(APP_VERSION, APP_VERSION, false));
    assert!(needs_handoff("0.9.4", "0.9.5", false));
    assert!(!needs_handoff("0.9.5", "0.9.4", true));
}

#[test]
fn only_an_older_host_is_handed_over() {
    assert!(older("0.9.4", "0.9.5"));
    assert!(older("0.9.9", "0.10.0"));
    assert!(older("1.0.0-beta.1", "1.0.0"));
    assert!(!older("0.9.5", "0.9.5"));
    assert!(!older("0.10.0", "0.9.9"));
    assert!(!older("1.0.0", "1.0.0-beta.1"));
    assert!(!older("1.0.1", "1.0.0"));
}

#[test]
fn a_dev_build_keeps_its_hosts_apart_from_releases() {
    assert!(channel().starts_with("dev-"));
    let paths = session_paths("https://misty.example", "acct-1").unwrap();
    assert_eq!(paths.channel, channel());
    assert_eq!(
        paths.session,
        misty_core::protocol::paths::session_name("https://misty.example", "acct-1")
    );
    assert!(paths.dir.ends_with(
        Path::new("shared/host")
            .join(channel())
            .join(&paths.session)
    ));
}

#[test]
fn self_heal_backoff_starts_immediate_and_caps_cleanly() {
    assert_eq!(backoff_for_failure(0), Duration::ZERO);
    assert_eq!(backoff_for_failure(1), Duration::from_millis(500));
    assert_eq!(backoff_for_failure(2), Duration::from_secs(2));
    assert_eq!(backoff_for_failure(3), Duration::from_secs(5));
    assert_eq!(backoff_for_failure(10), Duration::from_secs(15));
}

#[cfg(unix)]
#[test]
fn detects_live_current_pid_and_dead_zero_pid() {
    assert!(is_pid_alive(std::process::id()));
    assert!(!is_pid_alive(0));
}

#[cfg(unix)]
#[test]
fn host_lock_held_reports_true_while_locked_and_false_otherwise() {
    let dir = std::env::temp_dir().join(format!("misty-host-lock-test-{}", std::process::id()));
    let paths = SessionPaths::new(&dir, "dev-test", "sess-test").unwrap();
    std::fs::create_dir_all(&paths.dir).unwrap();
    assert!(!host_lock_held(&paths));
    let file = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&paths.lock)
        .unwrap();
    assert!(!host_lock_held(&paths));
    file.try_lock().unwrap();
    assert!(host_lock_held(&paths));
    drop(file);
    assert!(!host_lock_held(&paths));
    let _ = std::fs::remove_dir_all(&dir);
}
