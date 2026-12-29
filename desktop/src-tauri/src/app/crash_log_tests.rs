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
