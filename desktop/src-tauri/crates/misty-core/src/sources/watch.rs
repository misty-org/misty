// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Live changes to a source on this computer. The system's watcher (FSEvents, inotify,
//! ReadDirectoryChangesW) reports paths that changed; a burst is gathered until it has been quiet
//! for a moment, then each path is looked at once: what is there now goes into the store, what has
//! gone leaves it with everything under it, and the content pass is queued for what changed.
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::mpsc,
    time::Duration,
};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::sources::{
    millis,
    store::{self, Seen},
    Source, SourceId, Sources,
};

const QUIET: Duration = Duration::from_millis(400);
const SETTLED: Duration = Duration::from_secs(5);

type Keeper = dyn Fn(&Path) + Send + Sync;

static KEEPER: std::sync::OnceLock<Box<Keeper>> = std::sync::OnceLock::new();

pub fn set_version_keeper(keep: impl Fn(&Path) + Send + Sync + 'static) {
    let _ = KEEPER.set(Box::new(keep));
}

pub struct Watch {
    _watcher: RecommendedWatcher,
}

/// Starts following a place on this computer, and says whether it wasn't followed already.
pub fn start(sources: &'static Sources, source: &Source) -> bool {
    let Some(root) = source.local_root().map(Path::to_path_buf) else {
        return false;
    };
    if !crate::sources::index::may_look(&root) || !crate::sources::volumes::still_there(source) {
        stop(sources, &source.id);
        return false;
    }
    let mut watchers = sources
        .watchers
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if watchers.contains_key(&source.id) {
        return false;
    }
    let (sender, receiver) = mpsc::channel::<PathBuf>();
    let top = root.clone();
    let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Ok(event) = event {
            // The system lost count of the changes, so the whole place is walked again.
            if event.need_rescan() {
                let _ = sender.send(top.clone());
            }
            for path in event.paths {
                let _ = sender.send(path);
            }
        }
    });
    let Ok(mut watcher) = watcher else {
        return false;
    };
    if watcher.watch(&root, RecursiveMode::Recursive).is_err() {
        return false;
    }
    let id = source.id.clone();
    let name = source.name.clone();
    std::thread::Builder::new()
        .name(format!("misty-source-{}", &id.0[..8.min(id.0.len())]))
        .spawn(move || follow(sources, id, name, root, receiver))
        .ok();
    watchers.insert(source.id.clone(), Watch { _watcher: watcher });
    true
}

pub fn stop(sources: &Sources, id: &SourceId) {
    sources
        .watchers
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(id);
}

/// Stops following every place, when the person takes back access to Files.
pub fn stop_all(sources: &Sources) {
    sources
        .watchers
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clear();
}

/// Tells the version keeper about a burst of changes once they have settled, so a file being
/// written over and over is kept as it ends up.
fn keep_later(keep: &'static Keeper, changed: Vec<PathBuf>) {
    static WAITING: std::sync::Mutex<Option<BTreeSet<PathBuf>>> = std::sync::Mutex::new(None);
    let mut waiting = WAITING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(waiting) = waiting.as_mut() {
        waiting.extend(changed);
        return;
    }
    *waiting = Some(changed.into_iter().collect());
    drop(waiting);
    let _ = std::thread::Builder::new()
        .name("misty-versions".into())
        .spawn(move || {
            std::thread::sleep(SETTLED);
            let settled = WAITING
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take();
            for path in settled.into_iter().flatten() {
                let away = crate::files::disk::fs_files::symlink_metadata(&path)
                    .is_ok_and(|meta| crate::files::disk::placeholder(&meta));
                if !away {
                    keep(&path);
                }
            }
        });
}

/// Whether a walk leaves this path out, being in a folder of build output or the like.
fn skipped(relative: &str) -> bool {
    relative
        .split('/')
        .any(|name| crate::sources::index::SKIPPED_FOLDERS.contains(&name))
}

fn follow(
    sources: &'static Sources,
    id: SourceId,
    name: String,
    root: PathBuf,
    receiver: mpsc::Receiver<PathBuf>,
) {
    let Ok(store) = sources.store(&id) else {
        return;
    };
    while let Ok(first) = receiver.recv() {
        let mut burst = BTreeSet::new();
        burst.insert(first);
        while let Ok(next) = receiver.recv_timeout(QUIET) {
            burst.insert(next);
        }
        let walk = store
            .meta("walk")
            .ok()
            .flatten()
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(1);
        let mut seen = Vec::new();
        let mut marks = Vec::new();
        let mut walk_again = false;
        // An unplugged drive, or Files closed again, says every file has gone.
        let reachable = crate::sources::index::may_look(&root)
            && sources
                .source(&id)
                .is_ok_and(|source| crate::sources::volumes::still_there(&source));
        if !reachable {
            continue;
        }
        for path in burst {
            let Some(relative) = store::relative(&root, &path) else {
                continue;
            };
            if relative.is_empty() {
                walk_again = true;
                continue;
            }
            if skipped(&relative) {
                continue;
            }
            match crate::files::disk::fs_files::symlink_metadata(&path) {
                Ok(meta) => {
                    marks.push((relative.clone(), crate::files::disk::placeholder(&meta)));
                    // A folder moved in arrives as one change, with nothing said of what it holds.
                    walk_again |=
                        meta.is_dir() && store.get(&relative).is_ok_and(|had| had.is_none());
                    seen.push(Seen {
                        path: relative,
                        kind: if meta.is_dir() {
                            store::FOLDER
                        } else if meta.file_type().is_symlink() {
                            store::LINK
                        } else {
                            store::FILE
                        },
                        size: meta.len(),
                        modified: millis(meta.modified().ok()),
                        inode: None,
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    if let Ok(gone) = store.remove_under(&relative) {
                        for path in gone {
                            sources.content().remove(&id.0, &path);
                        }
                    }
                }
                Err(_) => {}
            }
        }
        let keeping = KEEPER
            .get()
            .filter(|_| sources.source(&id).is_ok_and(|source| source.versions));
        if let Some(keep) = keeping {
            let changed: Vec<PathBuf> = seen
                .iter()
                .filter(|item| item.kind == store::FILE)
                .filter_map(|item| store::absolute(&root, &item.path).ok())
                .collect();
            if !changed.is_empty() {
                keep_later(keep.as_ref(), changed);
            }
        }
        if !seen.is_empty() && store.put(walk, &seen).is_ok() {
            let _ = store.set_placeholders(&marks);
            if let Ok(jobs) = crate::sources::index::queue() {
                let _ = jobs.dispatch(crate::sources::index::ContentJob {
                    source: id.0.clone(),
                    name: name.clone(),
                });
            }
        }
        let _ = sources.content().commit();
        if walk_again {
            if let Ok(source) = sources.source(&id) {
                let _ = crate::sources::index::index_now(&source);
            }
        }
    }
}
