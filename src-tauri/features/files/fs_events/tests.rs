use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use notify::event::{CreateKind, EventKind, Flag, ModifyKind, RenameMode};

use super::handler::{Change, Half, Handler, Probe, Raw};
use super::linux::Linux;
use super::macos::Mac;
use super::windows::Windows;
use super::*;

fn root(path: &str, recursive: bool) -> Root {
    Root {
        path: PathBuf::from(path),
        recursive,
    }
}

#[derive(Default)]
struct Fake {
    present: HashSet<PathBuf>,
    inodes: HashMap<PathBuf, u64>,
}

impl Fake {
    fn with(mut self, path: &str, inode: u64) -> Self {
        self.present.insert(PathBuf::from(path));
        self.inodes.insert(PathBuf::from(path), inode);
        self
    }
}

impl Probe for Fake {
    fn present(&self, path: &Path) -> bool {
        self.present.contains(path)
    }

    fn inode(&self, path: &Path) -> Option<u64> {
        self.inodes.get(path).copied()
    }
}

fn raw(path: &str, change: Change, id: u64) -> Raw {
    Raw::new(PathBuf::from(path), change, id)
}

fn renamed_at(path: &str, inode: u64, id: u64) -> Raw {
    Raw {
        inode: Some(inode),
        ..raw(path, Change::Renamed(Half::Unknown), id)
    }
}

fn half(path: &str, half: Half, cookie: usize, id: u64) -> Raw {
    Raw {
        cookie: Some(cookie),
        ..raw(path, Change::Renamed(half), id)
    }
}

fn take(handler: &mut dyn Handler, raws: Vec<Raw>, now: Instant) -> Vec<Event> {
    let mut out = Vec::new();
    for raw in raws {
        handler.take(raw, now, &mut out);
    }
    handler.tick(now, &mut out);
    out
}

fn tick(handler: &mut dyn Handler, now: Instant) -> Vec<Event> {
    let mut out = Vec::new();
    handler.tick(now, &mut out);
    out
}

fn renamed(from: &str, to: &str, id: u64) -> Event {
    Event::renamed(PathBuf::from(from), PathBuf::from(to), id)
}

fn event(path: &str, kind: Kind, id: u64) -> Event {
    Event::new(PathBuf::from(path), kind, id)
}

#[test]
fn places_inside_a_followed_tree_share_its_stream() {
    let kept = minimal(vec![
        root("/home/me/Documents", false),
        root("/home/me", true),
        root("/Volumes/Disk", false),
        root("/Volumes/Disk", false),
    ]);
    assert_eq!(
        kept,
        vec![root("/Volumes/Disk", false), root("/home/me", true)]
    );
}

#[test]
fn the_index_skips_quiet_areas_unless_a_window_shows_one() {
    let mut hub = Hub {
        index: Some(PathBuf::from("/home/me")),
        ..Hub::default()
    };
    let caches = PathBuf::from("/home/me/Library/Caches");
    assert!(hub.quiet().contains(&caches));
    assert!(hub.quiet().len() <= QUIET_LIMIT);
    hub.folders.insert(caches.join("app"), 1);
    assert!(!hub.quiet().contains(&caches));
    hub.folders.clear();
    hub.folders.insert(PathBuf::from("/home/me/Library"), 1);
    assert!(!hub.quiet().contains(&caches));
    hub.index = None;
    assert!(hub.quiet().is_empty());
}

#[test]
fn a_finder_rename_arrives_as_one_rename_on_macos() {
    let mut mac = Mac::new(Fake::default().with("/home/me/b.txt", 42));
    let now = Instant::now();
    let out = take(
        &mut mac,
        vec![
            renamed_at("/home/me/a.txt", 42, 10),
            renamed_at("/home/me/b.txt", 42, 11),
        ],
        now,
    );
    assert_eq!(out, vec![renamed("/home/me/a.txt", "/home/me/b.txt", 11)]);
    assert_eq!(mac.held(), 0);
    assert!(tick(&mut mac, now + Duration::from_secs(5)).is_empty());
}

#[test]
fn the_new_name_may_come_first_on_macos() {
    let mut mac = Mac::new(Fake::default().with("/x/new", 7));
    let now = Instant::now();
    let first = take(&mut mac, vec![renamed_at("/x/new", 7, 3)], now);
    assert!(first.is_empty());
    let second = take(
        &mut mac,
        vec![renamed_at("/x/old", 7, 4)],
        now + Duration::from_millis(100),
    );
    assert_eq!(second, vec![renamed("/x/old", "/x/new", 4)]);
}

#[test]
fn a_case_only_rename_pairs_on_the_spelling_that_is_gone() {
    let mut mac = Mac::new(Fake::default().with("/x/Notes.txt", 9));
    let out = take(
        &mut mac,
        vec![
            renamed_at("/x/notes.txt", 9, 1),
            renamed_at("/x/Notes.txt", 9, 2),
        ],
        Instant::now(),
    );
    assert_eq!(out, vec![renamed("/x/notes.txt", "/x/Notes.txt", 2)]);
}

#[test]
fn halves_of_different_files_never_pair_on_macos() {
    let mut mac = Mac::new(Fake::default().with("/x/b", 2));
    let now = Instant::now();
    let out = take(
        &mut mac,
        vec![renamed_at("/x/a", 1, 1), renamed_at("/x/b", 2, 2)],
        now,
    );
    assert!(out.is_empty());
    assert!(tick(&mut mac, now + Duration::from_millis(499)).is_empty());
    let late = tick(&mut mac, now + macos::RENAME_WINDOW);
    assert_eq!(
        late,
        vec![
            event("/x/a", Kind::Removed, 1),
            event("/x/b", Kind::Created, 2)
        ]
    );
}

#[test]
fn a_rename_without_a_file_id_falls_back_to_what_is_on_disk() {
    let mut mac = Mac::new(Fake::default().with("/x/here", 5));
    let out = take(
        &mut mac,
        vec![
            raw("/x/gone", Change::Renamed(Half::Unknown), 1),
            raw("/x/here", Change::Renamed(Half::Unknown), 2),
        ],
        Instant::now(),
    );
    assert_eq!(out, vec![event("/x/gone", Kind::Removed, 1)]);
    assert_eq!(mac.held(), 1);
}

#[test]
fn a_writing_file_settles_before_it_is_told_on_macos() {
    let mut mac = Mac::new(Fake::default().with("/x/log", 1));
    let now = Instant::now();
    for step in 0..4u64 {
        let at = now + Duration::from_millis(100 * step);
        assert!(take(
            &mut mac,
            vec![raw("/x/log", Change::Modified, 10 + step)],
            at
        )
        .is_empty());
    }
    let quiet_from = now + Duration::from_millis(300);
    assert_eq!(mac.due(), Some(quiet_from + macos::SETTLE));
    assert!(tick(&mut mac, quiet_from + Duration::from_millis(499)).is_empty());
    assert_eq!(
        tick(&mut mac, quiet_from + macos::SETTLE),
        vec![event("/x/log", Kind::Modified, 13)]
    );
}

#[test]
fn a_file_that_never_stops_changing_is_still_told() {
    let mut mac = Mac::new(Fake::default().with("/x/log", 1));
    let now = Instant::now();
    let mut told = Vec::new();
    for step in 0..25u64 {
        let at = now + Duration::from_millis(100 * step);
        told.extend(take(
            &mut mac,
            vec![raw("/x/log", Change::Modified, step + 1)],
            at,
        ));
    }
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].kind, Kind::Modified);
}

#[test]
fn a_removal_drops_the_change_held_for_it() {
    let mut mac = Mac::new(Fake::default());
    let now = Instant::now();
    let out = take(
        &mut mac,
        vec![
            raw("/x/a", Change::Modified, 1),
            raw("/x/a", Change::Removed, 2),
        ],
        now,
    );
    assert_eq!(out, vec![event("/x/a", Kind::Removed, 2)]);
    assert!(tick(&mut mac, now + Duration::from_secs(5)).is_empty());
}

#[test]
fn coalesced_flags_are_read_against_the_disk_on_macos() {
    let mut mac = Mac::new(Fake::default().with("/x/back", 3));
    let out = take(
        &mut mac,
        vec![
            raw("/x/back", Change::Removed, 1),
            raw("/x/never", Change::Created, 2),
        ],
        Instant::now(),
    );
    assert_eq!(
        out,
        vec![
            event("/x/back", Kind::Created, 1),
            event("/x/never", Kind::Removed, 2)
        ]
    );
}

#[test]
fn inotify_halves_pair_by_cookie_once() {
    let mut linux = Linux::new(Fake::default());
    let now = Instant::now();
    let out = take(
        &mut linux,
        vec![
            half("/x/a", Half::From, 77, 0),
            half("/x/b", Half::To, 77, 0),
            Raw {
                to: Some(PathBuf::from("/x/b")),
                cookie: Some(77),
                ..raw("/x/a", Change::Renamed(Half::Unknown), 0)
            },
        ],
        now,
    );
    assert_eq!(out, vec![renamed("/x/a", "/x/b", 0)]);
    assert!(tick(&mut linux, now + Duration::from_secs(1)).is_empty());
}

#[test]
fn inotify_halves_with_other_cookies_stay_apart() {
    let mut linux = Linux::new(Fake::default());
    let now = Instant::now();
    let out = take(
        &mut linux,
        vec![half("/x/a", Half::From, 1, 0), half("/x/b", Half::To, 2, 0)],
        now,
    );
    assert!(out.is_empty());
    assert!(tick(&mut linux, now + Duration::from_millis(199)).is_empty());
    let mut late = tick(&mut linux, now + linux::RENAME_WINDOW);
    late.sort_by_key(|event| event.path.clone());
    assert_eq!(
        late,
        vec![
            event("/x/a", Kind::Removed, 0),
            event("/x/b", Kind::Created, 0)
        ]
    );
}

#[test]
fn a_new_file_where_one_moved_away_is_a_creation_on_linux() {
    let mut linux = Linux::new(Fake::default());
    let now = Instant::now();
    let out = take(
        &mut linux,
        vec![
            half("/x/a", Half::From, 5, 0),
            raw("/x/a", Change::Created, 0),
        ],
        now,
    );
    assert_eq!(out, vec![event("/x/a", Kind::Created, 0)]);
    assert!(tick(&mut linux, now + Duration::from_secs(1)).is_empty());
}

#[test]
fn linux_settles_changes_for_a_tenth_of_a_second() {
    let mut linux = Linux::new(Fake::default());
    let now = Instant::now();
    assert!(take(&mut linux, vec![raw("/x/a", Change::Modified, 0)], now).is_empty());
    assert!(tick(&mut linux, now + Duration::from_millis(99)).is_empty());
    assert_eq!(
        tick(&mut linux, now + linux::SETTLE),
        vec![event("/x/a", Kind::Modified, 0)]
    );
}

#[test]
fn windows_pairs_a_rename_and_a_move_by_name() {
    let mut windows = Windows::default();
    let now = Instant::now();
    let out = take(
        &mut windows,
        vec![
            raw("C:/x/a.txt", Change::Renamed(Half::From), 0),
            raw("C:/x/b.txt", Change::Renamed(Half::To), 0),
            raw("C:/x/c.txt", Change::Removed, 0),
            raw("C:/y/c.txt", Change::Created, 0),
            raw("C:/y/d.txt", Change::Created, 0),
        ],
        now,
    );
    assert_eq!(
        out,
        vec![
            renamed("C:/x/a.txt", "C:/x/b.txt", 0),
            renamed("C:/x/c.txt", "C:/y/c.txt", 0),
            event("C:/y/d.txt", Kind::Created, 0),
        ]
    );
    assert!(tick(&mut windows, now + Duration::from_secs(1)).is_empty());
}

#[test]
fn a_lone_removal_on_windows_is_told_after_its_window() {
    let mut windows = Windows::default();
    let now = Instant::now();
    assert!(take(&mut windows, vec![raw("C:/x/a", Change::Removed, 0)], now).is_empty());
    assert_eq!(
        tick(&mut windows, now + windows::WINDOW),
        vec![event("C:/x/a", Kind::Removed, 0)]
    );
}

#[test]
fn an_overflow_rescans_its_place_and_drops_what_was_held_there() {
    let mut mac = Mac::new(Fake::default());
    let now = Instant::now();
    let out = take(
        &mut mac,
        vec![
            raw("/home/me/deep/a", Change::Modified, 1),
            raw("/elsewhere/b", Change::Modified, 2),
            renamed_at("/home/me/deep/c", 4, 3),
            raw("/home/me", Change::Overflow, 4),
        ],
        now,
    );
    assert_eq!(out, vec![Event::rescan(PathBuf::from("/home/me"), 4)]);
    assert_eq!(mac.held(), 1);
    assert_eq!(
        tick(&mut mac, now + Duration::from_secs(5)),
        vec![event("/elsewhere/b", Kind::Modified, 2)]
    );
}

#[test]
fn notify_overflow_with_no_path_rescans_every_root() {
    let roots = [root("/a", false), root("/b", true)];
    let overflow = notify::Event::new(EventKind::Other).set_flag(Flag::Rescan);
    let raws = notify_raw::raws(overflow, &roots);
    assert_eq!(
        raws,
        vec![
            raw("/a", Change::Overflow, 0),
            raw("/b", Change::Overflow, 0)
        ]
    );
}

#[test]
fn notify_events_keep_their_rename_cookie() {
    let from = notify::Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::From)))
        .add_path(PathBuf::from("/x/a"))
        .set_tracker(9);
    let both = notify::Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
        .add_path(PathBuf::from("/x/a"))
        .add_path(PathBuf::from("/x/b"))
        .set_tracker(9);
    let created =
        notify::Event::new(EventKind::Create(CreateKind::File)).add_path(PathBuf::from("/x/c"));
    assert_eq!(
        notify_raw::raws(from, &[]),
        vec![half("/x/a", Half::From, 9, 0)]
    );
    assert_eq!(
        notify_raw::raws(both, &[]),
        vec![Raw {
            to: Some(PathBuf::from("/x/b")),
            cookie: Some(9),
            ..raw("/x/a", Change::Renamed(Half::Unknown), 0)
        }]
    );
    assert_eq!(
        notify_raw::raws(created, &[]),
        vec![raw("/x/c", Change::Created, 0)]
    );
}

fn followed_roots() -> Vec<Root> {
    vec![root("/followed/one", false), root("/followed/two", true)]
}

fn set_roots() {
    *ROOTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = followed_roots();
}

#[test]
fn events_lost_on_the_way_in_rescan_every_root() {
    set_roots();
    let mut pump = Pump::new(Box::new(Mac::new(Fake::default())));
    let now = Instant::now();
    assert!(pump
        .step(
            vec![raw("/followed/one/a", Change::Modified, 5)],
            false,
            now
        )
        .is_none());
    let burst = pump
        .step(Vec::new(), true, now)
        .expect("a lost batch is told");
    assert_eq!(
        burst.events,
        vec![
            Event::rescan(PathBuf::from("/followed/one"), 5),
            Event::rescan(PathBuf::from("/followed/two"), 5)
        ]
    );
    assert!(pump.due().is_none());
}

#[test]
fn a_burst_never_claims_past_what_is_still_held() {
    let mut pump = Pump::new(Box::new(Mac::new(Fake::default().with("/x/new", 1))));
    let now = Instant::now();
    let burst = pump
        .step(
            vec![
                raw("/x/slow", Change::Modified, 10),
                raw("/x/new", Change::Created, 11),
            ],
            false,
            now,
        )
        .expect("the creation is told at once");
    assert_eq!(burst.events, vec![event("/x/new", Kind::Created, 11)]);
    assert_eq!(burst.through, 9);
    let settled = pump
        .step(Vec::new(), false, now + macos::SETTLE)
        .expect("the change is told once it settles");
    assert_eq!(settled.events, vec![event("/x/slow", Kind::Modified, 10)]);
    assert_eq!(settled.through, 11);
}

#[test]
fn a_subscriber_that_falls_behind_rescans_every_root() {
    set_roots();
    let events = bus::subscribe_bounded(1);
    let first = Burst {
        events: vec![event("/followed/one/a", Kind::Created, 1)],
        through: 1,
    };
    let second = Burst {
        events: vec![event("/followed/one/b", Kind::Created, 2)],
        through: 2,
    };
    bus::broadcast(first.clone());
    bus::broadcast(second);
    let caught = events
        .recv_timeout(Duration::from_secs(1))
        .expect("the first burst is kept");
    let mut expected = first.events;
    expected.extend(
        followed_roots()
            .into_iter()
            .map(|root| Event::rescan(root.path, 1)),
    );
    assert_eq!(caught.events, expected);
    assert!(events.recv_timeout(Duration::from_millis(10)).is_err());
}

#[test]
fn a_rename_touches_both_of_its_names() {
    let event = renamed("/x/a", "/y/b", 3);
    assert_eq!(event.path, PathBuf::from("/y/b"));
    assert_eq!(event.touched(), vec![Path::new("/x/a"), Path::new("/y/b")]);
}
