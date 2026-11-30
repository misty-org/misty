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

use crate::{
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

pub fn start(sources: &'static Sources, source: &Source) {
    let Some(root) = source.local_root().map(Path::to_path_buf) else {
        return;
    };
    let mut watchers = sources
        .watchers
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if watchers.contains_key(&source.id) {
        return;
    }
    let (sender, receiver) = mpsc::channel::<PathBuf>();
    let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Ok(event) = event {
            for path in event.paths {
                let _ = sender.send(path);
            }
        }
    });
    let Ok(mut watcher) = watcher else {
        return;
    };
    if watcher.watch(&root, RecursiveMode::Recursive).is_err() {
        return;
    }
    let id = source.id.clone();
    let name = source.name.clone();
    std::thread::Builder::new()
        .name(format!("misty-source-{}", &id.0[..8.min(id.0.len())]))
        .spawn(move || follow(sources, id, name, root, receiver))
        .ok();
    watchers.insert(source.id.clone(), Watch { _watcher: watcher });
}

pub fn stop(sources: &Sources, id: &SourceId) {
    sources
        .watchers
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(id);
}

fn millis(time: Option<std::time::SystemTime>) -> i64 {
    time.and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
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
        for path in burst {
            let Some(relative) = store::relative(&root, &path) else {
                continue;
            };
            if relative.is_empty() {
                continue;
            }
            match file_access::disk::fs_disk::symlink_metadata(&path) {
                Ok(meta) => seen.push(Seen {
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
                }),
                Err(_) => {
                    if let Ok(gone) = store.remove_under(&relative) {
                        for path in gone {
                            sources.content().remove(&id.0, &path);
                        }
                    }
                }
            }
        }
        let keeping = KEEPER
            .get()
            .filter(|_| sources.source(&id).is_ok_and(|source| source.versions));
        if let Some(keep) = keeping {
            let changed: Vec<PathBuf> = seen
                .iter()
                .filter(|item| item.kind == store::FILE)
                .map(|item| store::absolute(&root, &item.path))
                .collect();
            if !changed.is_empty() {
                let keep: &'static Keeper = keep.as_ref();
                std::thread::spawn(move || {
                    std::thread::sleep(SETTLED);
                    for path in changed {
                        let away = file_access::disk::fs_disk::symlink_metadata(&path)
                            .is_ok_and(|meta| file_access::disk::placeholder(&meta));
                        if !away {
                            keep(&path);
                        }
                    }
                });
            }
        }
        let marks: Vec<(String, bool)> = seen
            .iter()
            .map(|item| {
                let away = file_access::disk::fs_disk::symlink_metadata(store::absolute(
                    &root, &item.path,
                ))
                .is_ok_and(|meta| file_access::disk::placeholder(&meta));
                (item.path.clone(), away)
            })
            .collect();
        if !seen.is_empty() && store.put(walk, &seen).is_ok() {
            let _ = store.set_placeholders(&marks);
            if let Ok(jobs) = crate::index::queue() {
                let _ = jobs.dispatch(crate::index::ContentJob {
                    source: id.0.clone(),
                    name: name.clone(),
                });
            }
        }
        let _ = sources.content().commit();
    }
}
