// Adapted from Spacedrive's crates/fs-watcher (https://github.com/spacedriveapp/spacedrive),
// Copyright 2026 Spacedrive Technology Inc., licensed under the Apache License, Version 2.0
// (https://www.apache.org/licenses/LICENSE-2.0). Changed for Misty. See NOTICE.
use std::{
    collections::HashMap,
    hash::Hash,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use file_access::disk::fs_disk;

use super::{Event, Kind};

const LONGEST_HOLD: Duration = Duration::from_secs(2);

#[cfg_attr(all(target_os = "macos", not(test)), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Half {
    From,
    To,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    Created,
    Modified,
    Removed,
    Renamed(Half),
    Overflow,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Raw {
    pub path: PathBuf,
    pub to: Option<PathBuf>,
    pub change: Change,
    pub inode: Option<u64>,
    pub cookie: Option<usize>,
    pub id: u64,
}

impl Raw {
    pub(super) fn new(path: PathBuf, change: Change, id: u64) -> Self {
        Self {
            path,
            to: None,
            change,
            inode: None,
            cookie: None,
            id,
        }
    }
}

pub(super) trait Handler: Send {
    fn take(&mut self, raw: Raw, now: Instant, out: &mut Vec<Event>);
    fn tick(&mut self, now: Instant, out: &mut Vec<Event>);
    fn due(&self) -> Option<Instant>;
    fn oldest(&self) -> Option<u64>;
    fn held(&self) -> usize;
    fn clear(&mut self);
}

pub(super) trait Probe: Send {
    fn present(&self, path: &Path) -> bool;
    fn inode(&self, path: &Path) -> Option<u64>;
}

pub(super) struct Disk;

impl Probe for Disk {
    fn present(&self, path: &Path) -> bool {
        fs_disk::symlink_metadata(path).is_ok() && spelled(path)
    }

    #[cfg(unix)]
    fn inode(&self, path: &Path) -> Option<u64> {
        use std::os::unix::fs::MetadataExt;
        fs_disk::symlink_metadata(path).ok().map(|meta| meta.ino())
    }

    #[cfg(not(unix))]
    fn inode(&self, _path: &Path) -> Option<u64> {
        None
    }
}

#[cfg(target_os = "macos")]
fn spelled(path: &Path) -> bool {
    super::backend::spelled(path)
}

#[cfg(not(target_os = "macos"))]
fn spelled(_path: &Path) -> bool {
    true
}

struct Held {
    first: Instant,
    last: Instant,
    first_id: u64,
    last_id: u64,
}

pub(super) struct Settle {
    quiet: Duration,
    held: HashMap<PathBuf, Held>,
}

impl Settle {
    pub(super) fn new(quiet: Duration) -> Self {
        Self {
            quiet,
            held: HashMap::new(),
        }
    }

    pub(super) fn hold(&mut self, path: PathBuf, id: u64, now: Instant) {
        self.held
            .entry(path)
            .and_modify(|held| {
                held.last = now;
                held.last_id = held.last_id.max(id);
            })
            .or_insert(Held {
                first: now,
                last: now,
                first_id: id,
                last_id: id,
            });
    }

    pub(super) fn forget(&mut self, path: &Path) {
        self.held.remove(path);
    }

    pub(super) fn forget_below(&mut self, root: &Path) {
        self.held.retain(|path, _| !path.starts_with(root));
    }

    fn ready(&self, held: &Held) -> Instant {
        (held.last + self.quiet).min(held.first + LONGEST_HOLD)
    }

    pub(super) fn tick(&mut self, now: Instant, out: &mut Vec<Event>) {
        let mut ready: Vec<(u64, PathBuf)> = self
            .held
            .iter()
            .filter(|(_, held)| self.ready(held) <= now)
            .map(|(path, held)| (held.last_id, path.clone()))
            .collect();
        ready.sort();
        for (id, path) in ready {
            self.held.remove(&path);
            out.push(Event::new(path, Kind::Modified, id));
        }
    }

    pub(super) fn due(&self) -> Option<Instant> {
        self.held.values().map(|held| self.ready(held)).min()
    }

    pub(super) fn oldest(&self) -> Option<u64> {
        self.held.values().map(|held| held.first_id).min()
    }

    pub(super) fn len(&self) -> usize {
        self.held.len()
    }

    pub(super) fn clear(&mut self) {
        self.held.clear();
    }
}

struct Side {
    path: PathBuf,
    at: Instant,
    id: u64,
}

pub(super) struct Pairs<K> {
    window: Duration,
    from: HashMap<K, Side>,
    to: HashMap<K, Side>,
}

impl<K: Eq + Hash> Pairs<K> {
    pub(super) fn new(window: Duration) -> Self {
        Self {
            window,
            from: HashMap::new(),
            to: HashMap::new(),
        }
    }

    pub(super) fn leave(
        &mut self,
        key: K,
        path: PathBuf,
        id: u64,
        now: Instant,
        out: &mut Vec<Event>,
    ) {
        if let Some(to) = self.to.remove(&key) {
            let id = id.max(to.id);
            if to.path == path {
                out.push(Event::new(path, Kind::Removed, id));
            } else {
                out.push(Event::renamed(path, to.path, id));
            }
            return;
        }
        let side = Side { path, at: now, id };
        if let Some(older) = self.from.insert(key, side) {
            out.push(Event::new(older.path, Kind::Removed, older.id));
        }
    }

    pub(super) fn arrive(
        &mut self,
        key: K,
        path: PathBuf,
        id: u64,
        now: Instant,
        out: &mut Vec<Event>,
    ) {
        if let Some(from) = self.from.remove(&key) {
            let id = id.max(from.id);
            if from.path == path {
                out.push(Event::new(path, Kind::Created, id));
            } else {
                out.push(Event::renamed(from.path, path, id));
            }
            return;
        }
        let side = Side { path, at: now, id };
        if let Some(older) = self.to.insert(key, side) {
            out.push(Event::new(older.path, Kind::Created, older.id));
        }
    }

    pub(super) fn leaving(&self, key: &K) -> bool {
        self.from.contains_key(key)
    }

    pub(super) fn forget_leaving(&mut self, path: &Path) {
        self.from.retain(|_, side| side.path != path);
    }

    pub(super) fn forget_below(&mut self, root: &Path) {
        self.from.retain(|_, side| !side.path.starts_with(root));
        self.to.retain(|_, side| !side.path.starts_with(root));
    }

    pub(super) fn tick(&mut self, now: Instant, out: &mut Vec<Event>) {
        let window = self.window;
        let mut ended: Vec<Event> = Vec::new();
        self.from.retain(|_, side| {
            let open = now.saturating_duration_since(side.at) < window;
            if !open {
                ended.push(Event::new(side.path.clone(), Kind::Removed, side.id));
            }
            open
        });
        self.to.retain(|_, side| {
            let open = now.saturating_duration_since(side.at) < window;
            if !open {
                ended.push(Event::new(side.path.clone(), Kind::Created, side.id));
            }
            open
        });
        ended.sort_by_key(|event| event.id);
        out.extend(ended);
    }

    pub(super) fn due(&self) -> Option<Instant> {
        self.from
            .values()
            .chain(self.to.values())
            .map(|side| side.at + self.window)
            .min()
    }

    pub(super) fn oldest(&self) -> Option<u64> {
        self.from
            .values()
            .chain(self.to.values())
            .map(|side| side.id)
            .min()
    }

    pub(super) fn len(&self) -> usize {
        self.from.len() + self.to.len()
    }

    pub(super) fn clear(&mut self) {
        self.from.clear();
        self.to.clear();
    }
}

pub(super) fn earliest(a: Option<Instant>, b: Option<Instant>) -> Option<Instant> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

pub(super) fn lowest(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}
