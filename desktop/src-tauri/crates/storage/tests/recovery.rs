#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use storage::tabs::recovery::RecoveryStore;

#[test]
fn unchanged_writes_are_skipped_and_failed_ones_wait() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("recovery.sqlite");
    let mut store = RecoveryStore::open(&path, || Ok(None)).unwrap();
    let secret = "private-workspace-url-and-title-0123456789";
    assert_eq!(store.write("workspace", 0, secret).unwrap().revision, 1);
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("CREATE TRIGGER forbid_write BEFORE INSERT ON recovery_records BEGIN SELECT RAISE(FAIL,'unexpected write'); END;").unwrap();
    assert_eq!(store.write("workspace", 0, secret).unwrap().revision, 1);
    assert_eq!(store.write("workspace", 1, secret).unwrap().revision, 1);
    let waiting = store.write("workspace", 1, "new value").unwrap();
    assert!(waiting.pending);
    assert_eq!(waiting.revision, 1);
    assert_eq!(store.read("workspace").unwrap().unwrap().value, "new value");
}

#[test]
fn a_repeated_write_after_a_restart_is_accepted_and_a_stale_one_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("recovery.sqlite");
    let mut store = RecoveryStore::open(&path, || Ok(None)).unwrap();
    store.write("workspace", 0, "first").unwrap();
    store.write("archive:original", 0, "raw").unwrap();
    assert!(store.write("archive:original", 1, "replacement").is_err());
    drop(store);
    let mut store = RecoveryStore::open(&path, || Ok(None)).unwrap();
    assert_eq!(store.write("workspace", 0, "first").unwrap().revision, 1);
    store.write("workspace", 1, "second").unwrap();
    assert!(store.write("workspace", 0, "stale").is_err());
    assert_eq!(store.read("workspace").unwrap().unwrap().value, "second");
}

#[test]
fn old_archives_are_retired_so_saving_never_stops_at_the_record_cap() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("recovery.sqlite");
    let mut store = RecoveryStore::open(&path, || Ok(None)).unwrap();
    store.write("workspace", 0, "first").unwrap();
    for n in 0..300 {
        store
            .write(&format!("archive:{n:04}"), 0, &format!("original {n}"))
            .unwrap();
    }
    assert!(store.read("archive:0299").unwrap().is_some());
    assert!(store.read("archive:0000").unwrap().is_none());
    assert_eq!(store.write("workspace", 1, "second").unwrap().revision, 2);
    assert_eq!(store.write("before-sync", 0, "kept").unwrap().revision, 1);
    let db = rusqlite::Connection::open(&path).unwrap();
    let archives: u64 = db
        .query_row(
            "SELECT count(*) FROM recovery_records WHERE record_key LIKE 'archive:%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(archives <= 32);
}

fn failing_inserts(path: &std::path::Path, on: bool) {
    let db = rusqlite::Connection::open(path).unwrap();
    db.execute_batch(if on {
        "CREATE TRIGGER fail_insert BEFORE INSERT ON recovery_records BEGIN SELECT RAISE(FAIL,'disk'); END;
         CREATE TRIGGER fail_update BEFORE UPDATE ON recovery_records BEGIN SELECT RAISE(FAIL,'disk'); END;"
    } else {
        "DROP TRIGGER fail_insert; DROP TRIGGER fail_update;"
    })
    .unwrap();
}

fn slots(dir: &std::path::Path) -> usize {
    std::fs::read_dir(dir.join("recovery-pending"))
        .map(|entries| entries.count())
        .unwrap_or(0)
}

#[test]
fn failed_saves_wait_in_one_slot_per_key_and_replay_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("recovery.sqlite");
    let mut store = RecoveryStore::open(&path, || Ok(None)).unwrap();
    store.write("workspace", 0, "first").unwrap();
    failing_inserts(&path, true);
    let secret = "pending-private-url-0123456789";
    for attempt in ["second", "third", secret] {
        let record = store.write("workspace", 1, attempt).unwrap();
        assert!(record.pending);
        assert_eq!(record.revision, 1);
    }
    assert_eq!(slots(dir.path()), 1);
    assert_eq!(store.pending_keys().unwrap(), vec!["workspace".to_string()]);
    let read = store.read("workspace").unwrap().unwrap();
    assert!(read.pending);
    assert_eq!((read.revision, read.value.as_str()), (1, secret));
    failing_inserts(&path, false);
    let landed = store.write("workspace", 1, secret).unwrap();
    assert!(!landed.pending);
    assert_eq!(landed.revision, 2);
    assert_eq!(slots(dir.path()), 0);
    assert!(store.pending_keys().unwrap().is_empty());
}

#[test]
fn pending_saves_replay_when_the_store_reopens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("recovery.sqlite");
    let mut store = RecoveryStore::open(&path, || Ok(None)).unwrap();
    store.write("workspace", 0, "saved").unwrap();
    failing_inserts(&path, true);
    assert!(store.write("workspace", 1, "waiting").unwrap().pending);
    drop(store);
    failing_inserts(&path, false);
    let store = RecoveryStore::open(&path, || Ok(None)).unwrap();
    let read = store.read("workspace").unwrap().unwrap();
    assert_eq!(
        (read.revision, read.value.as_str(), read.pending),
        (2, "waiting", false)
    );
    assert_eq!(slots(dir.path()), 0);
}
