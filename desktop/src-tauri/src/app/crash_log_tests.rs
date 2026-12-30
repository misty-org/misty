#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use super::*;

#[test]
fn a_panic_is_written_to_the_crash_log_and_an_old_large_log_is_set_aside() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("logs");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("crash.log"),
        vec![b'x'; KEEP_BYTES as usize + 1],
    )
    .unwrap();
    misty_core::files::allow_engine_config_folder(home.path());
    install(home.path());
    assert_eq!(
        std::fs::metadata(folder.join("crash.1.log")).unwrap().len(),
        KEEP_BYTES + 1
    );
    assert_eq!(LOG_PATH.get(), Some(&folder.join("crash.log")));
    let thread = std::thread::Builder::new()
        .name("crash-log-test".into())
        .spawn(|| std::panic::panic_any(String::from("the needle broke")))
        .unwrap();
    assert!(thread.join().is_err());
    let _ = std::thread::spawn(|| std::panic::panic_any(7_u8)).join();
    let written = std::fs::read_to_string(folder.join("crash.log")).unwrap();
    assert!(written.contains("panicked on thread crash-log-test"));
    assert!(written.contains("the needle broke"));
    assert!(written.contains("(no message)"));
    assert!(written.contains(env!("CARGO_PKG_VERSION")));
    install(home.path());
}

#[test]
fn log_level_reloads_live_and_newest_host_log_scans_shared_host_tree() {
    reload_log_level(LogLevel::Warn);
    assert_eq!(current_log_level(), LogLevel::Warn);
    assert!(log_enabled(LogLevel::Error));
    assert!(log_enabled(LogLevel::Warn));
    assert!(!log_enabled(LogLevel::Info));
    reload_log_level(LogLevel::Debug);
    assert_eq!(current_log_level(), LogLevel::Debug);
    assert!(log_enabled(LogLevel::Debug));
    assert!(!log_enabled(LogLevel::Trace));
    reload_log_level(LogLevel::Info);

    let root = tempfile::tempdir().unwrap();
    let older = root
        .path()
        .join("shared/host/dev-default/a-1111111111111111/host.log");
    let newer = root
        .path()
        .join("shared/host/rel/a-2222222222222222/host.log");
    std::fs::create_dir_all(older.parent().unwrap()).unwrap();
    std::fs::create_dir_all(newer.parent().unwrap()).unwrap();
    std::fs::write(&older, "older line\n").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&newer, "newer line\n").unwrap();

    let found = newest_host_log(root.path()).expect("should locate host.log");
    assert_eq!(found, newer);
}
