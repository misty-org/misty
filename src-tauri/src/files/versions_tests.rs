use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard};

use super::*;

static SERIAL: Mutex<()> = Mutex::new(());

pub(crate) fn serial() -> MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn scratch() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("misty-versions-")
        .tempdir()
        .unwrap()
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

struct ChosenLimit;

impl ChosenLimit {
    fn set(bytes: u64) -> Self {
        CHOSEN_LIMIT.store(bytes, Ordering::SeqCst);
        Self
    }
}

impl Drop for ChosenLimit {
    fn drop(&mut self) {
        CHOSEN_LIMIT.store(LIMIT, Ordering::SeqCst);
    }
}

#[test]
fn the_bytes_an_agent_replaces_are_kept_and_come_back() {
    let _serial = serial();
    let dir = scratch();
    let path = dir.path().join("plan.md");
    std::fs::write(&path, "the person's draft").unwrap();

    let kept = keep(&path, "agent").expect("the earlier bytes are kept");
    std::fs::write(&path, "the agent's rewrite").unwrap();

    let versions = list(&path);
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].id, kept);
    assert_eq!(versions[0].who, "agent");
    assert_eq!(versions[0].size, "the person's draft".len() as u64);

    restore(&path, kept, "person").unwrap();
    assert_eq!(text(&path), "the person's draft");

    let versions = list(&path);
    assert_eq!(versions.len(), 2, "restoring keeps what it replaced");
    let rewrite = versions
        .iter()
        .find(|version| version.id != kept)
        .expect("the agent's rewrite is a version now");
    assert_eq!(rewrite.who, "person");
    restore(&path, rewrite.id, "person").unwrap();
    assert_eq!(text(&path), "the agent's rewrite");
}

#[test]
fn a_version_belongs_to_its_own_file() {
    let _serial = serial();
    let dir = scratch();
    let (mine, other) = (dir.path().join("mine.txt"), dir.path().join("other.txt"));
    std::fs::write(&mine, "mine").unwrap();
    std::fs::write(&other, "other").unwrap();
    let kept = keep(&mine, "agent").unwrap();

    assert!(list(&other).is_empty());
    assert!(restore(&other, kept, "agent").is_err());
    assert_eq!(text(&other), "other");
}

#[test]
fn the_same_bytes_saved_twice_are_one_version() {
    let _serial = serial();
    let dir = scratch();
    let path = dir.path().join("notes.txt");
    std::fs::write(&path, "unchanged").unwrap();

    let first = keep(&path, "files").unwrap();
    let second = keep(&path, "agent").unwrap();

    assert_eq!(first, second);
    let versions = list(&path);
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].who, "agent");
}

#[test]
fn versions_thin_out_with_age() {
    let _serial = serial();
    let dir = scratch();
    let path = key(&dir.path().join("thinned.txt"));
    let db = open().unwrap();
    let now = now_ms();
    let minute = 60 * 1000;
    let hour_three_days_ago = (now - 3 * DAY) / HOUR * HOUR;
    let day_ten_days_ago = (now - 10 * DAY) / DAY * DAY;
    let times = [
        now - HOUR,
        now - 2 * HOUR,
        hour_three_days_ago + 10 * minute,
        hour_three_days_ago + 20 * minute,
        hour_three_days_ago - HOUR + 5 * minute,
        day_ten_days_ago + HOUR,
        day_ten_days_ago + 5 * HOUR,
        now - 40 * DAY,
    ];
    for (index, at) in times.iter().enumerate() {
        db.execute(
            "INSERT INTO version (path, hash, size, at_ms, who) VALUES (?1, ?2, 1, ?3, 'agent')",
            params![path, format!("{:064x}", 0xfeed_0000_u64 + index as u64), at],
        )
        .unwrap();
    }

    thin(&db, &path, now);

    let mut left: Vec<i64> = list(Path::new(&path))
        .into_iter()
        .map(|version| version.at_ms)
        .collect();
    left.sort_unstable();
    let mut wanted = vec![
        now - HOUR,
        now - 2 * HOUR,
        hour_three_days_ago + 20 * minute,
        hour_three_days_ago - HOUR + 5 * minute,
        day_ten_days_ago + 5 * HOUR,
    ];
    wanted.sort_unstable();
    assert_eq!(left, wanted);
}

#[test]
fn the_size_cap_lets_go_of_the_oldest_first() {
    let _serial = serial();
    let _limit = ChosenLimit::set(30);
    let dir = scratch();
    let (older, newer) = (dir.path().join("older.txt"), dir.path().join("newer.txt"));
    std::fs::write(&older, "a".repeat(20)).unwrap();
    std::fs::write(&newer, "b".repeat(20)).unwrap();

    keep(&older, "agent").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    keep(&newer, "agent").unwrap();

    assert!(list(&older).is_empty());
    assert_eq!(list(&newer).len(), 1);
}
