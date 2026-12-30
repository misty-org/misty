// Portions adapted from Spacedrive's crates/fs-watcher (https://github.com/spacedriveapp/spacedrive),
// Copyright 2026 Spacedrive Technology Inc., licensed under the Apache License, Version 2.0
// (https://www.apache.org/licenses/LICENSE-2.0). Changed for Misty. See NOTICE.
//! The one stream of the system's file events that Files keeps: on macOS a single FSEvents stream (item-level events with each item's file id,
//! resumable from an event id), elsewhere `notify`'s own watcher. It follows every folder open in a
//! window (`watch`) and the home folder while the search index runs (`search`). A platform handler
//! turns the raw events into `Event`s: it pairs the two halves of a rename into one `Renamed`
//! (by file id on macOS, by order on Windows), holds a changing file
//! until it settles, and the result goes out on one broadcast (`subscribe`) that Files' folders and
//! the index each follow. When the system, the handler or a subscriber falls behind and events are
//! lost, the places they covered are rescanned. When the set of followed places changes, the
//! stream is made again from the last event it saw, so nothing in between is missed. While the
//! index runs, the stream leaves out the busy areas the index never reads (Misty's own data, most
//! of `~/Library`, the Trash), unless a window shows a folder there. Events anywhere else the index
//! never reads, such as build output, are dropped on the way in (`Unread`): a build writes enough of
//! them to overrun the queue, which would cost a walk of the whole home folder.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc, LazyLock, Mutex, OnceLock, RwLock,
    },
    time::Instant,
};

mod bus;
mod handler;
mod macos;
#[cfg(any(not(target_os = "macos"), test))]
mod notify_raw;
mod windows;

#[cfg(target_os = "macos")]
#[path = "fsevents.rs"]
mod backend;
#[cfg(not(target_os = "macos"))]
#[path = "notify_stream.rs"]
mod backend;

pub(crate) use bus::{subscribe, Feeder, Subscription};
use handler::{Disk, Handler, Raw};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Created,
    Modified,
    Removed,
    Renamed { from: PathBuf, to: PathBuf },
    Rescan,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Event {
    pub path: PathBuf,
    pub kind: Kind,
    pub id: u64,
}

impl Event {
    pub(crate) fn new(path: PathBuf, kind: Kind, id: u64) -> Self {
        Self { path, kind, id }
    }

    pub(crate) fn changed(path: PathBuf) -> Self {
        Self::new(path, Kind::Modified, 0)
    }

    pub(crate) fn rescan(path: PathBuf, id: u64) -> Self {
        Self::new(path, Kind::Rescan, id)
    }

    pub(crate) fn renamed(from: PathBuf, to: PathBuf, id: u64) -> Self {
        Self {
            path: to.clone(),
            kind: Kind::Renamed { from, to },
            id,
        }
    }

    pub(crate) fn is_rescan(&self) -> bool {
        self.kind == Kind::Rescan
    }

    pub(crate) fn touched(&self) -> Vec<&Path> {
        match &self.kind {
            Kind::Renamed { from, to } => vec![from.as_path(), to.as_path()],
            _ => vec![self.path.as_path()],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Burst {
    pub events: Vec<Event>,
    pub through: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Root {
    pub path: PathBuf,
    pub recursive: bool,
}

pub(crate) const RESUMES: bool = cfg!(target_os = "macos");

/// Whether the index never reads a path.
pub(crate) type NeverReads = Arc<dyn Fn(&Path) -> bool + Send + Sync>;

/// What nobody listens for.
#[derive(Default)]
struct Unread {
    index: Option<NeverReads>,
    shown: Vec<PathBuf>,
}

impl Unread {
    fn covers(&self, path: &Path) -> bool {
        let Some(never_reads) = &self.index else {
            return false;
        };
        let shown = self
            .shown
            .iter()
            .any(|folder| folder.starts_with(path) || path.parent() == Some(folder.as_path()));
        !shown && never_reads(path)
    }

    fn drops(&self, raw: &Raw) -> bool {
        self.covers(&raw.path) && raw.to.as_deref().is_none_or(|to| self.covers(to))
    }
}

#[derive(Default)]
struct Hub {
    folders: HashMap<PathBuf, usize>,
    index: Option<PathBuf>,
    never_reads: Option<NeverReads>,
    resume: Option<u64>,
    watching: Vec<Root>,
    quieted: Vec<PathBuf>,
    stream: Option<backend::Stream>,
}

const QUIET_LIMIT: usize = 8;
const INPUT_BOUND: usize = 1024;
const MOST_HELD: usize = 50_000;

fn quiet_areas(home: &Path) -> Vec<PathBuf> {
    let library = home.join("Library");
    let mut areas: Vec<PathBuf> = misty_core::files::paths::misty_root_dir()
        .into_iter()
        .collect();
    areas.extend(
        [
            "Caches",
            "Application Support",
            "Containers",
            "Group Containers",
            "Logs",
            "Developer",
        ]
        .iter()
        .map(|name| library.join(name)),
    );
    areas.push(home.join(".Trash"));
    areas
}

static HUB: LazyLock<Mutex<Hub>> = LazyLock::new(Mutex::default);
static LAST: AtomicU64 = AtomicU64::new(0);
static ROOTS: LazyLock<Mutex<Vec<Root>>> = LazyLock::new(Mutex::default);
/// Read by the system's own callback, so it is never held while a stream is stopped.
static UNREAD: LazyLock<RwLock<Unread>> = LazyLock::new(RwLock::default);
static INPUT: OnceLock<mpsc::SyncSender<Vec<Raw>>> = OnceLock::new();
static DROPPED: AtomicBool = AtomicBool::new(false);

fn hub() -> std::sync::MutexGuard<'static, Hub> {
    HUB.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn roots() -> Vec<Root> {
    ROOTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

fn rescans(id: u64) -> Vec<Event> {
    roots()
        .into_iter()
        .map(|root| Event::rescan(root.path, id))
        .collect()
}

pub(crate) fn minimal(roots: Vec<Root>) -> Vec<Root> {
    let mut merged: HashMap<PathBuf, bool> = HashMap::new();
    for root in roots {
        *merged.entry(root.path).or_default() |= root.recursive;
    }
    let mut all: Vec<Root> = merged
        .into_iter()
        .map(|(path, recursive)| Root { path, recursive })
        .collect();
    all.sort_by(|a, b| a.path.cmp(&b.path));
    let mut kept: Vec<Root> = Vec::new();
    for root in all {
        let covered = kept
            .iter()
            .any(|outer| (outer.recursive || RESUMES) && root.path.starts_with(&outer.path));
        if !covered {
            kept.push(root);
        }
    }
    kept
}

impl Hub {
    fn wanted(&self) -> Vec<Root> {
        let folders = self.folders.keys().map(|path| Root {
            path: path.clone(),
            recursive: false,
        });
        let index = self.index.iter().map(|path| Root {
            path: path.clone(),
            recursive: true,
        });
        minimal(folders.chain(index).collect())
    }

    fn quiet(&self) -> Vec<PathBuf> {
        let Some(home) = &self.index else {
            return Vec::new();
        };
        quiet_areas(home)
            .into_iter()
            .filter(|area| area.starts_with(home) && area != home)
            .filter(|area| {
                !self.folders.keys().any(|folder| {
                    folder.starts_with(area) || area.parent() == Some(folder.as_path())
                })
            })
            .take(QUIET_LIMIT)
            .collect()
    }

    fn refresh(&mut self) -> Result<(), String> {
        *UNREAD
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Unread {
            index: self.never_reads.clone(),
            shown: self.folders.keys().cloned().collect(),
        };
        let wanted = self.wanted();
        let quiet = self.quiet();
        if wanted == self.watching
            && quiet == self.quieted
            && self.stream.is_some() != wanted.is_empty()
            && self.resume.is_none()
        {
            return Ok(());
        }
        self.stream = None;
        self.watching = wanted.clone();
        self.quieted = quiet.clone();
        *ROOTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = wanted.clone();
        if wanted.is_empty() {
            return Ok(());
        }
        pumping()?;
        let last = LAST.load(Ordering::SeqCst);
        let since = self.resume.take().or((last != 0).then_some(last));
        self.stream = Some(backend::Stream::start(&wanted, &quiet, since)?);
        Ok(())
    }
}

pub(crate) fn hold_folder(real: &Path) -> Result<(), String> {
    let mut hub = hub();
    *hub.folders.entry(real.to_path_buf()).or_default() += 1;
    hub.refresh()
}

pub(crate) fn release_folder(real: &Path) {
    let mut hub = hub();
    let last = hub.folders.get_mut(real).is_some_and(|count| {
        *count = count.saturating_sub(1);
        *count == 0
    });
    if last {
        hub.folders.remove(real);
        if let Err(error) = hub.refresh() {
            eprintln!("{error}");
        }
    }
}

pub(crate) fn follow_index(
    root: Option<PathBuf>,
    resume: Option<u64>,
    never_reads: Option<NeverReads>,
) -> Result<(), String> {
    let mut hub = hub();
    hub.index = root;
    hub.never_reads = never_reads;
    hub.resume = if hub.index.is_some() { resume } else { None };
    hub.refresh()
}

pub(crate) fn current_id() -> u64 {
    backend::current_id()
}

fn platform_handler() -> Box<dyn Handler> {
    if cfg!(target_os = "macos") {
        Box::new(macos::Mac::new(Disk))
    } else {
        Box::new(windows::Windows::default())
    }
}

fn pumping() -> Result<(), String> {
    if INPUT.get().is_some() {
        return Ok(());
    }
    let (sender, receiver) = mpsc::sync_channel(INPUT_BOUND);
    if INPUT.set(sender).is_err() {
        return Ok(());
    }
    std::thread::Builder::new()
        .name("misty-files-events".into())
        .spawn(move || pump(receiver, platform_handler()))
        .map(drop)
        .map_err(|error| format!("Files couldn't follow changes on the disk: {error}"))
}

fn feed(mut raws: Vec<Raw>) {
    {
        let unread = UNREAD
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        raws.retain(|raw| !unread.drops(raw));
    }
    if raws.is_empty() {
        return;
    }
    let Some(input) = INPUT.get() else { return };
    if let Err(mpsc::TrySendError::Full(_)) = input.try_send(raws) {
        DROPPED.store(true, Ordering::SeqCst);
        let _ = input.try_send(Vec::new());
    }
}

struct Pump {
    handler: Box<dyn Handler>,
    seen: u64,
}

impl Pump {
    fn new(handler: Box<dyn Handler>) -> Self {
        Self { handler, seen: 0 }
    }

    fn due(&self) -> Option<Instant> {
        self.handler.due()
    }

    fn step(&mut self, raws: Vec<Raw>, dropped: bool, now: Instant) -> Option<Burst> {
        let mut out = Vec::new();
        for raw in raws {
            self.seen = self.seen.max(raw.id);
            self.handler.take(raw, now, &mut out);
        }
        if dropped || self.handler.held() > MOST_HELD {
            self.handler.clear();
            out.extend(rescans(self.seen));
        }
        self.handler.tick(now, &mut out);
        if out.is_empty() {
            return None;
        }
        let through = self
            .handler
            .oldest()
            .map_or(self.seen, |oldest| self.seen.min(oldest.saturating_sub(1)));
        Some(Burst {
            events: out,
            through,
        })
    }
}

fn pump(receiver: mpsc::Receiver<Vec<Raw>>, handler: Box<dyn Handler>) {
    let mut pump = Pump::new(handler);
    loop {
        // Waits only until the next held event is due (a rename half's pairing window or a file's
        // settling time), since nothing pushes when a window ends; with nothing held it waits on
        // the system's events alone.
        let got = match pump.due() {
            Some(due) => receiver.recv_timeout(due.saturating_duration_since(Instant::now())),
            None => receiver
                .recv()
                .map_err(|_| mpsc::RecvTimeoutError::Disconnected),
        };
        let raws = match got {
            Ok(raws) => raws,
            Err(mpsc::RecvTimeoutError::Timeout) => Vec::new(),
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        };
        let dropped = DROPPED.swap(false, Ordering::SeqCst);
        if let Some(burst) = pump.step(raws, dropped, Instant::now()) {
            bus::broadcast(burst);
        }
    }
}

#[cfg(test)]
mod tests;
