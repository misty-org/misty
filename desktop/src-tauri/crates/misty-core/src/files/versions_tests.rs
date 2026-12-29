use std::path::Path;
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

/// As the person's own windows bring a version back.
fn restore_in_files(path: &Path, id: i64, who: &str) -> io::Result<()> {
    restore_for(path, id, who, WalkFor::Files, &gated::held_name())
}

struct ChosenLimit;

impl ChosenLimit {
    fn set(bytes: u64) -> Self {
        set_limit(bytes);
        Self
    }
}

impl Drop for ChosenLimit {
    fn drop(&mut self) {
        set_limit(LIMIT);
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
    let path = keys(&dir.path().join("thinned.txt")).0;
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

#[cfg(unix)]
#[test]
fn restoring_in_files_keeps_the_mode_and_the_words_it_replaces() {
    use std::os::unix::fs::PermissionsExt;
    let _serial = serial();
    let dir = scratch();
    let path = dir.path().join("plan.md");
    std::fs::write(&path, "first").unwrap();
    let kept = keep_for(&path, "files", WalkFor::Files).expect("a version");
    std::fs::write(&path, "second").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o440)).unwrap();

    restore_in_files(&path, kept, "person").unwrap();
    assert_eq!(text(&path), "first");
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o440);
    let second = list(&path)
        .into_iter()
        .find(|version| version.id != kept)
        .expect("what it replaced is a version");

    std::fs::remove_file(&path).unwrap();
    restore_in_files(&path, second.id, "person").unwrap();
    assert_eq!(text(&path), "second");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn restoring_a_version_that_keeping_the_current_one_drops_still_works() {
    let _serial = serial();
    let dir = scratch();
    let path = dir.path().join("plan.md");
    type Restore = fn(&Path, i64, &str) -> io::Result<()>;
    let ways: [Restore; 2] = [restore, restore_in_files];
    for (n, restore) in ways.into_iter().enumerate() {
        std::fs::write(&path, format!("the first draft {n}")).unwrap();
        let kept = keep(&path, "person").unwrap();
        let month_ago = now_ms() - (KEEP_DAYS + 1) * DAY;
        open()
            .unwrap()
            .execute(
                "UPDATE version SET at_ms = ?2 WHERE id = ?1",
                params![kept, month_ago],
            )
            .unwrap();
        std::fs::write(&path, format!("what it says now {n}")).unwrap();
        // Room for nothing: only what was just kept stays.
        let limit = ChosenLimit::set(1);
        restore(&path, kept, "person").unwrap();
        drop(limit);
        assert_eq!(text(&path), format!("the first draft {n}"));
        let now = list(&path).remove(0);
        assert_eq!(
            bytes_of(&path, now.id).unwrap(),
            format!("what it says now {n}").as_bytes()
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}

/// A file kept under the path it was asked for by, as versions were before, is found by its real one.
#[cfg(unix)]
#[test]
fn a_version_is_found_by_the_real_path_and_the_one_asked_for() {
    let _serial = serial();
    let dir = scratch();
    let real = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir(real.join("notes")).unwrap();
    std::os::unix::fs::symlink(real.join("notes"), real.join("shortcut")).unwrap();
    let (file, by_link) = (real.join("notes/plan.md"), real.join("shortcut/plan.md"));
    std::fs::write(&file, "first").unwrap();

    let kept = keep(&by_link, "agent").unwrap();
    assert_eq!(list(&file)[0].id, kept);
    assert_eq!(list(&by_link)[0].id, kept);

    open()
        .unwrap()
        .execute(
            "UPDATE version SET path = ?2 WHERE id = ?1",
            params![kept, key(&by_link)],
        )
        .unwrap();
    assert_eq!(list(&by_link)[0].id, kept);
    assert_eq!(bytes_of(&by_link, kept).unwrap(), b"first");
}

/// The app and its background program both keep versions, at the same moment too.
#[test]
fn versions_kept_at_the_same_moment_all_come_back() {
    let _serial = serial();
    let dir = scratch();
    let kept: Vec<_> = std::thread::scope(|scope| {
        let works: Vec<_> = (0..4)
            .map(|n| {
                let root = dir.path();
                scope.spawn(move || {
                    (0..8)
                        .map(|turn| {
                            let path = root.join(format!("{n}-{turn}.txt"));
                            // Half of them say the same, so they share what is stored.
                            let says = format!("{} {turn}", n % 2);
                            std::fs::write(&path, &says).unwrap();
                            let id = keep(&path, "agent").expect("a version");
                            (path, id, says)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        works
            .into_iter()
            .flat_map(|work| work.join().unwrap())
            .collect()
    });
    for (path, id, says) in kept {
        assert_eq!(bytes_of(&path, id).unwrap(), says.as_bytes());
    }
}

#[test]
fn a_file_that_could_not_be_kept_is_not_said_to_be() {
    let _serial = serial();
    let dir = scratch();
    assert_eq!(keep(&dir.path().join("gone.txt"), "agent"), None);
    assert_eq!(keep(dir.path(), "agent"), None);
}
