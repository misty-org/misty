// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
//! Search: a names-only index of the home folder, fuzzy and typo-tolerant. It lives in
//! `files-index/` in this build's Misty data folder (tantivy's index and its scan manifest, both
//! its own files, never `misty.db`), and runs only while the person lets Files in.
//!
//! One thread owns the index: its one writer and the manifest. Everything else sends it a message:
//! the shared file event stream's bursts, Files' own changes (`note_*`) and a change of the disk
//! grant (`grant_changed`). It walks the home folder only the first time, after a schema change,
//! or when the system says events were lost (then at most once in `WALK_AGAIN_AFTER`, so a busy
//! disk can't keep it walking); otherwise it resumes from the last event it took
//! (kept in the manifest) and applies only what changed. Searches read the index on their own
//! threads and never wait for it. The state goes out on `files://index` as an `IndexStatus`.
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering},
        mpsc, Arc, LazyLock, Mutex, OnceLock, RwLock,
    },
    time::{Duration, Instant},
};

use misty_core::files::{
    disk::{files_allowed, CheckedDir},
    Access,
};
use serde::Serialize;
use tantivy::IndexReader;
use tauri::{AppHandle, Emitter};

use super::entry::FileEntry;
use super::fs_events::{self, Burst, Kind, RESUMES};
use super::listing::Lister;
use super::{asked_path, blocking, person_window};

mod catalog;
mod filter;
mod folder;
mod query;
mod scan;

use catalog::{Catalog, Fields};

pub const EVENT: &str = "files://index";

const MOST_RESULTS: usize = 500;
const DEBOUNCE: Duration = Duration::from_millis(100);
const MAX_DELAY: Duration = Duration::from_secs(1);
/// The least time between two walks of the home folder in one run.
const WALK_AGAIN_AFTER: Duration = Duration::from_secs(30 * 60);
const SUPERSEDED: &str = "superseded";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum IndexState {
    Off,
    Indexing,
    Ready,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexStatus {
    pub state: IndexState,
    pub files: u64,
}

enum Message {
    Events(Burst),
    Note(PathBuf),
    Opened(PathBuf),
    Grant,
}

struct Shared {
    app: AppHandle,
    sender: mpsc::Sender<Message>,
    reader: RwLock<Option<(IndexReader, Fields)>>,
    following: AtomicBool,
    state: AtomicU8,
    files: AtomicU64,
}

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();
static TURNS: AtomicU64 = AtomicU64::new(1);
static LATEST: LazyLock<Mutex<HashMap<String, u64>>> = LazyLock::new(Mutex::default);

impl Shared {
    fn status(&self) -> IndexStatus {
        let state = match self.state.load(Ordering::SeqCst) {
            1 => IndexState::Indexing,
            2 => IndexState::Ready,
            _ => IndexState::Off,
        };
        let state = if files_allowed() {
            state
        } else {
            IndexState::Off
        };
        IndexStatus {
            state,
            files: self.files.load(Ordering::SeqCst),
        }
    }

    fn emit(&self) {
        let _ = self.app.emit(EVENT, self.status());
    }

    fn set_state(&self, state: IndexState) {
        let value = match state {
            IndexState::Off => 0,
            IndexState::Indexing => 1,
            IndexState::Ready => 2,
        };
        if self.state.swap(value, Ordering::SeqCst) != value {
            self.emit();
        }
    }

    fn reader(&self) -> Option<(IndexReader, Fields)> {
        self.reader
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn published(&self) {
        if let Some((reader, _)) = self.reader() {
            if reader.reload().is_ok() {
                self.files
                    .store(reader.searcher().num_docs(), Ordering::SeqCst);
            }
        }
        self.emit();
    }

    fn send(&self, message: Message) {
        let _ = self.sender.send(message);
    }
}

struct Open {
    catalog: Catalog,
    home: PathBuf,
    asked_home: PathBuf,
    resumable: bool,
}

struct Actor {
    shared: Arc<Shared>,
    root: PathBuf,
    open: Option<Open>,
    /// When the last walk of the home folder ended.
    walked: Option<Instant>,
    /// When to walk it again, after events were lost.
    walk_at: Option<Instant>,
}

/// When a walk asked for `now` may start.
fn next_walk(walked: Option<Instant>, now: Instant) -> Instant {
    walked.map_or(now, |walked| now.max(walked + WALK_AGAIN_AFTER))
}

#[derive(Default)]
struct Batch {
    changed: BTreeSet<PathBuf>,
    rescan: BTreeSet<PathBuf>,
    last: u64,
    grant: bool,
}

impl Batch {
    fn add(&mut self, message: Message) {
        match message {
            Message::Grant => self.grant = true,
            Message::Note(path) => {
                self.changed.insert(path);
            }
            Message::Opened(path) => {
                self.rescan.insert(path);
            }
            Message::Events(burst) => {
                self.last = self.last.max(burst.through);
                for event in burst.events {
                    match event.kind {
                        Kind::Rescan => {
                            self.rescan.insert(event.path);
                        }
                        Kind::Renamed { from, to } => {
                            self.changed.insert(from);
                            self.changed.insert(to);
                        }
                        Kind::Created | Kind::Modified | Kind::Removed => {
                            self.changed.insert(event.path);
                        }
                    }
                }
            }
        }
    }

    fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.rescan.is_empty() && self.last == 0
    }
}

fn keep_going() -> bool {
    files_allowed()
}

impl Actor {
    fn run(mut self, receiver: mpsc::Receiver<Message>) {
        let _priority = filter::BackgroundPriority::enter();
        self.grant();
        loop {
            // Nothing announces that a put-off walk is due, so only then does it wait for a time.
            let first = match self.walk_at {
                Some(due) => receiver.recv_timeout(due.saturating_duration_since(Instant::now())),
                None => receiver
                    .recv()
                    .map_err(|_| mpsc::RecvTimeoutError::Disconnected),
            };
            let mut batch = Batch::default();
            match first {
                Ok(first) => batch.add(first),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            if self.walk_at.is_some_and(|due| due <= Instant::now()) {
                self.full_scan(fs_events::current_id());
            }
            let started = Instant::now();
            while !batch.grant {
                let left = MAX_DELAY.saturating_sub(started.elapsed());
                if left.is_zero() {
                    break;
                }
                match receiver.recv_timeout(DEBOUNCE.min(left)) {
                    Ok(message) => batch.add(message),
                    Err(mpsc::RecvTimeoutError::Timeout) => break,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
            let grant = batch.grant;
            if !batch.is_empty() {
                self.apply(batch);
            }
            if grant || !files_allowed() {
                self.grant();
            }
        }
    }

    fn publish(&self) {
        self.shared.published();
    }

    fn grant(&mut self) {
        match (files_allowed(), self.open.is_some()) {
            (true, false) => {
                if let Err(error) = self.start() {
                    eprintln!("{error}");
                    self.stop();
                }
            }
            (false, true) => self.stop(),
            _ => {}
        }
    }

    fn stop(&mut self) {
        self.shared.following.store(false, Ordering::SeqCst);
        if let Err(error) = fs_events::follow_index(None, None, None) {
            eprintln!("{error}");
        }
        self.open = None;
        self.walked = None;
        self.walk_at = None;
        self.shared.set_state(IndexState::Off);
    }

    fn start(&mut self) -> Result<(), String> {
        self.shared.set_state(IndexState::Indexing);
        let asked_home = dirs::home_dir().ok_or("Files' search index found no home folder.")?;
        let home = CheckedDir::open_for_files(&asked_home, Access::Read)
            .map(|dir| dir.path().to_path_buf())
            .map_err(|error| format!("Files' search index can't read the home folder: {error}"))?;
        let mut catalog = catalog::open(&self.root)?;
        *self
            .shared
            .reader
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
            Some((catalog.reader.clone(), catalog.fields));
        self.shared.published();
        let stored = catalog::stored_event(&catalog.manifest)?;
        let resume = stored.filter(|id| RESUMES && *id <= fs_events::current_id());
        let progress = if resume.is_none() && RESUMES {
            catalog::stored_progress(&catalog.manifest)?
                .filter(|progress| progress.from != 0 && progress.from <= fs_events::current_id())
        } else {
            None
        };
        if resume.is_some() {
            // A walk drops these by itself.
            let shared = self.shared.clone();
            scan::forget_generated(&mut catalog, &home, &move || shared.published())?;
        }
        let start_id = fs_events::current_id();
        let filter = filter::ScanFilter::new(&home);
        self.shared.following.store(true, Ordering::SeqCst);
        fs_events::follow_index(
            Some(home.clone()),
            resume.or(progress.as_ref().map(|progress| progress.from)),
            Some(Arc::new(move |path: &Path| filter.never_reads(path))),
        )?;
        self.open = Some(Open {
            catalog,
            home,
            asked_home,
            resumable: resume.is_some(),
        });
        if resume.is_none() {
            match progress {
                Some(progress) => self.walk_home(progress.from, progress.after),
                None => self.full_scan(start_id),
            }
        }
        if files_allowed() && self.open.is_some() {
            self.shared.set_state(IndexState::Ready);
        }
        Ok(())
    }

    fn full_scan(&mut self, start_id: u64) {
        self.walk_home(start_id, None);
    }

    /// Walks the home folder again after events were lost: now, or once the last walk is long
    /// enough ago. Until then the index goes on taking changes, and quitting keeps the walk owed.
    fn walk_again(&mut self) {
        let now = Instant::now();
        let due = next_walk(self.walked, now);
        if due <= now {
            self.full_scan(fs_events::current_id());
            return;
        }
        if self.walk_at.is_some() {
            return;
        }
        self.walk_at = Some(due);
        let Some(open) = self.open.as_mut() else {
            return;
        };
        open.resumable = false;
        let _ = catalog::forget_event(&open.catalog.manifest);
        if RESUMES {
            let from = fs_events::current_id();
            if let Err(error) = catalog::store_progress(&open.catalog.manifest, from, None) {
                eprintln!("{error}");
            }
        }
    }

    fn walk_home(&mut self, start_id: u64, after: Option<String>) {
        self.walk_at = None;
        let shared = self.shared.clone();
        let publish = move || shared.published();
        let Some(open) = self.open.as_mut() else {
            return;
        };
        self.shared.set_state(IndexState::Indexing);
        let _ = catalog::forget_event(&open.catalog.manifest);
        open.resumable = false;
        let checkpoints = RESUMES && start_id != 0;
        if checkpoints {
            if let Err(error) =
                catalog::store_progress(&open.catalog.manifest, start_id, after.as_deref())
            {
                eprintln!("{error}");
            }
        }
        let mut part_done = |catalog: &catalog::Catalog, part: &str| {
            if checkpoints {
                catalog::store_progress(&catalog.manifest, start_id, Some(part))
            } else {
                Ok(())
            }
        };
        match scan::scan(
            &mut open.catalog,
            &open.home,
            after.as_deref(),
            &keep_going,
            &publish,
            &mut part_done,
        ) {
            Ok(_) => {
                open.resumable = RESUMES;
                if checkpoints {
                    if let Err(error) = catalog::store_event(&open.catalog.manifest, start_id) {
                        eprintln!("{error}");
                    }
                    if let Err(error) = catalog::forget_progress(&open.catalog.manifest) {
                        eprintln!("{error}");
                    }
                }
            }
            Err(error) => {
                if files_allowed() {
                    eprintln!("Files' search index couldn't walk the home folder: {error}");
                }
            }
        }
        self.walked = Some(Instant::now());
        self.publish();
        if files_allowed() {
            self.shared.set_state(IndexState::Ready);
        }
    }

    fn real(open: &Open, path: PathBuf) -> PathBuf {
        match path.strip_prefix(&open.asked_home) {
            Ok(inside) if open.asked_home != open.home => open.home.join(inside),
            _ => path,
        }
    }

    fn apply(&mut self, batch: Batch) {
        if !files_allowed() {
            return;
        }
        let Some(open) = self.open.as_mut() else {
            return;
        };
        let changed: BTreeSet<PathBuf> = batch
            .changed
            .into_iter()
            .map(|path| Self::real(open, path))
            .collect();
        let (whole, rescan): (BTreeSet<PathBuf>, BTreeSet<PathBuf>) = batch
            .rescan
            .into_iter()
            .map(|path| Self::real(open, path))
            .partition(|path| open.home.starts_with(path));
        if !whole.is_empty() {
            self.walk_again();
            if self.walk_at.is_none() {
                return;
            }
        }
        let Some(open) = self.open.as_mut() else {
            return;
        };
        let shared = self.shared.clone();
        let publish = move || shared.published();
        match scan::apply(
            &mut open.catalog,
            &open.home,
            &changed,
            &rescan,
            &keep_going,
            &publish,
        ) {
            Ok(changes) => {
                if changes.any() {
                    self.shared.published();
                }
                if open.resumable && batch.last != 0 {
                    if let Err(error) = catalog::store_event(&open.catalog.manifest, batch.last) {
                        eprintln!("{error}");
                    }
                }
            }
            Err(error) => {
                if files_allowed() {
                    eprintln!("Files' search index couldn't take a change: {error}");
                }
            }
        }
    }
}

fn shared(app: &AppHandle) -> Option<&'static Arc<Shared>> {
    if let Some(shared) = SHARED.get() {
        return Some(shared);
    }
    let root = catalog::root()?;
    let mut receiver = None;
    let shared = SHARED.get_or_init(|| {
        let (sender, taken) = mpsc::channel();
        receiver = Some(taken);
        Arc::new(Shared {
            app: app.clone(),
            sender,
            reader: RwLock::new(None),
            following: AtomicBool::new(false),
            state: AtomicU8::new(0),
            files: AtomicU64::new(0),
        })
    });
    if let Some(receiver) = receiver {
        let events = fs_events::subscribe();
        let forward = shared.clone();
        let spawned = std::thread::Builder::new()
            .name("misty-files-index-events".into())
            .spawn(move || {
                while let Some(burst) = events.recv() {
                    if forward.following.load(Ordering::SeqCst) {
                        forward.send(Message::Events(burst));
                    }
                }
            });
        if let Err(error) = spawned {
            eprintln!("Files' search index couldn't follow changes: {error}");
        }
        let actor = Actor {
            shared: shared.clone(),
            root,
            open: None,
            walked: None,
            walk_at: None,
        };
        let spawned = std::thread::Builder::new()
            .name("misty-files-index".into())
            .spawn(move || actor.run(receiver));
        if let Err(error) = spawned {
            eprintln!("Files' search index couldn't start: {error}");
        }
    }
    Some(shared)
}

pub fn start_indexing(app: &AppHandle) {
    if let Some(shared) = shared(app) {
        shared.send(Message::Grant);
    }
}

pub fn grant_changed() {
    if let Some(shared) = SHARED.get() {
        shared.send(Message::Grant);
    }
}

fn note(path: &Path) {
    if let Some(shared) = SHARED.get() {
        if shared.following.load(Ordering::SeqCst) {
            shared.send(Message::Note(path.to_path_buf()));
        }
    }
}

pub fn folder_opened(root: PathBuf) {
    if let Some(shared) = SHARED.get() {
        if shared.following.load(Ordering::SeqCst) {
            shared.send(Message::Opened(root));
        }
    }
}

pub fn note_added(path: &Path) {
    note(path);
}

pub fn note_removed(path: &Path) {
    note(path);
}

pub fn note_renamed(from: &Path, to: &Path) {
    note(from);
    note(to);
}

fn gate(
    hits: Vec<query::Hit>,
    limit: usize,
    current: &dyn Fn() -> bool,
) -> Result<Vec<FileEntry>, String> {
    let mut found: Vec<FileEntry> = Vec::new();
    let mut rest = hits.as_slice();
    while found.len() < limit && !rest.is_empty() {
        if !current() {
            return Err(SUPERSEDED.into());
        }
        let take = (limit - found.len()).max(16).min(rest.len());
        let (chunk, after) = rest.split_at(take);
        rest = after;
        let mut by_folder: BTreeMap<&Path, Vec<usize>> = BTreeMap::new();
        for (index, hit) in chunk.iter().enumerate() {
            let path = Path::new(&hit.path);
            if let Some(parent) = path.parent() {
                by_folder.entry(parent).or_default().push(index);
            }
        }
        let mut shown: Vec<Option<FileEntry>> = vec![None; chunk.len()];
        for (parent, indexes) in by_folder {
            let Ok(dir) = CheckedDir::open_for_files(parent, Access::Read) else {
                continue;
            };
            let Ok(lister) = Lister::new(&dir, parent, false) else {
                continue;
            };
            for index in indexes {
                let Some(name) = Path::new(&chunk[index].path).file_name() else {
                    continue;
                };
                shown[index] = lister.one(name).ok().flatten();
            }
        }
        found.extend(shown.into_iter().flatten());
    }
    found.truncate(limit);
    Ok(found)
}

fn search(
    shared: &Shared,
    text: &str,
    scope: Option<PathBuf>,
    narrow: &query::Narrow,
    limit: usize,
    current: &dyn Fn() -> bool,
) -> Result<Vec<FileEntry>, String> {
    let Some((reader, fields)) = shared.reader() else {
        return Ok(Vec::new());
    };
    let scope = match scope {
        Some(scope) => Some(
            CheckedDir::open_for_files(&scope, Access::Read)
                .map(|dir| dir.path().to_path_buf())
                .map_err(|error| super::failed(&scope, error))?,
        ),
        None => None,
    };
    let hits = match query::matches(
        &reader,
        &fields,
        text,
        scope.as_deref(),
        narrow,
        limit,
        current,
    )? {
        Ok(hits) => hits,
        Err(query::Superseded) => return Err(SUPERSEDED.into()),
    };
    gate(hits, limit, current)
}

fn next_turn(label: &str) -> u64 {
    let turn = TURNS.fetch_add(1, Ordering::SeqCst);
    LATEST
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(label.to_owned(), turn);
    turn
}

fn is_latest(label: &str, turn: u64) -> bool {
    LATEST
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(label)
        .is_none_or(|latest| *latest == turn)
}

#[tauri::command]
pub async fn files_search(
    webview: tauri::Webview,
    query: String,
    scope: Option<String>,
    limit: usize,
    narrow: Option<query::Narrow>,
) -> Result<Vec<FileEntry>, String> {
    person_window(&webview)?;
    let narrow = narrow.unwrap_or_default();
    let scope = scope
        .filter(|scope| !scope.trim().is_empty())
        .map(|scope| asked_path(&scope))
        .transpose()?;
    let label = format!(
        "{}\u{0}{}\u{0}{limit}",
        webview.label(),
        scope
            .as_deref()
            .map(|scope| scope.display().to_string())
            .unwrap_or_default()
    );
    let turn = next_turn(&label);
    if query.trim().is_empty() || !files_allowed() {
        return Ok(Vec::new());
    }
    let Some(shared) = SHARED.get().cloned() else {
        return Ok(Vec::new());
    };
    blocking(move || {
        let current = || is_latest(&label, turn);
        search(
            &shared,
            &query,
            scope,
            &narrow,
            limit.clamp(1, MOST_RESULTS),
            &current,
        )
    })
    .await
}

#[tauri::command]
pub async fn files_index_status(webview: tauri::Webview) -> Result<IndexStatus, String> {
    person_window(&webview)?;
    Ok(SHARED
        .get()
        .map(|shared| shared.status())
        .unwrap_or(IndexStatus {
            state: IndexState::Off,
            files: 0,
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::fs_events::Event;

    #[test]
    fn a_burst_keeps_rescans_apart_and_remembers_its_last_event() {
        let mut batch = Batch::default();
        batch.add(Message::Events(Burst {
            events: vec![
                Event::new(PathBuf::from("/home/a.txt"), Kind::Modified, 7),
                Event::rescan(PathBuf::from("/home/deep"), 9),
                Event::renamed(PathBuf::from("/home/old"), PathBuf::from("/home/new"), 8),
            ],
            through: 9,
        }));
        batch.add(Message::Note(PathBuf::from("/home/b.txt")));
        assert_eq!(batch.last, 9);
        assert_eq!(batch.changed.len(), 4);
        assert!(batch.changed.contains(&PathBuf::from("/home/old")));
        assert!(batch.changed.contains(&PathBuf::from("/home/new")));
        assert_eq!(batch.rescan.len(), 1);
        assert!(!batch.grant);
    }

    #[test]
    fn a_second_walk_of_the_home_folder_waits_its_turn() {
        let now = Instant::now();
        assert_eq!(next_walk(None, now), now);
        assert_eq!(next_walk(Some(now), now), now + WALK_AGAIN_AFTER);
        assert_eq!(
            next_walk(Some(now), now + WALK_AGAIN_AFTER * 2),
            now + WALK_AGAIN_AFTER * 2
        );
    }

    fn hit(path: &Path) -> query::Hit {
        query::Hit {
            path: path.to_string_lossy().into_owned(),
            name: path.file_name().unwrap().to_string_lossy().into_owned(),
            is_dir: false,
            hidden: false,
            size: 0,
            modified_ms: 0,
        }
    }

    #[test]
    fn found_names_are_shown_only_while_they_still_exist_and_are_still_wanted() {
        let dir = tempfile::Builder::new()
            .prefix("misty-search-gate-")
            .tempdir()
            .unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join("b")).unwrap();
        std::fs::write(root.join("a.txt"), b"x").unwrap();
        std::fs::write(root.join("b/c.txt"), b"x").unwrap();
        let hits = vec![
            hit(&root.join("a.txt")),
            hit(&root.join("gone.txt")),
            hit(&root.join("missing/d.txt")),
            hit(&root.join("b/c.txt")),
        ];
        let shown = gate(hits.clone(), 10, &|| true).unwrap();
        let names: Vec<&str> = shown.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, vec!["a.txt", "c.txt"]);
        assert_eq!(gate(hits.clone(), 1, &|| true).unwrap().len(), 1);
        assert_eq!(gate(hits, 10, &|| false).unwrap_err(), SUPERSEDED);
        assert!(gate(Vec::new(), 10, &|| false).unwrap().is_empty());
    }

    #[test]
    fn a_burst_of_grants_and_creations_is_not_empty() {
        let mut batch = Batch::default();
        assert!(batch.is_empty());
        batch.add(Message::Grant);
        assert!(batch.grant);
        batch.add(Message::Events(Burst {
            events: vec![Event::new(PathBuf::from("/home/x"), Kind::Created, 3)],
            through: 3,
        }));
        assert!(!batch.is_empty());
        assert_eq!(batch.last, 3);
    }

    #[test]
    fn a_newer_search_from_the_same_window_replaces_the_older() {
        let first = next_turn("files-test-window");
        let second = next_turn("files-test-window");
        assert!(!is_latest("files-test-window", first));
        assert!(is_latest("files-test-window", second));
    }
}
