// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Indexing a source, as two background jobs at low priority. `sources.index` walks a source on
//! this computer through the disk gate into its store in batches of 512, stamping every row with
//! the walk, then sweeps what the walk didn't see (unless that is most of the source, when the
//! source is marked degraded until the next walk misses the same). `sources.content` then gives every file its content identity
//! and, for a source marked for contents, reads what it says into the content index. A walk that
//! is interrupted starts again; the content pass picks up where it stopped, since the store says
//! which files still wait.
use std::{
    collections::BTreeSet,
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use crate::files::{
    disk::{walk, ItemKind},
    Access,
};
use crate::jobs::{Job, JobContext, JobError, JobFuture, Priority, Unit};
use serde::{Deserialize, Serialize};

use crate::sources::{
    bytes, millis, store,
    store::{Record, Seen, Store, Sweep},
    text, Availability, SourceError, SourceId, Sources,
};

const BATCH: usize = 512;
const CONTENT_BATCH: usize = 64;
pub(crate) const SKIPPED_FOLDERS: &[&str] = &[
    "node_modules",
    ".git",
    "target",
    ".venv",
    "venv",
    "__pycache__",
    ".next",
    ".cache",
    ".Trash",
    ".Spotlight-V100",
    ".fseventsd",
    "$RECYCLE.BIN",
    "System Volume Information",
];

fn failed(error: impl std::fmt::Display) -> JobError {
    JobError::failed(error)
}

/// Whether Misty may look at a folder now without macOS asking the person: work that starts by
/// itself waits until they have allowed Files, and opened a folder macOS protects.
pub(crate) fn may_look(root: &std::path::Path) -> bool {
    crate::files::disk::check_files(root, Access::Read).is_ok()
        && crate::files::protected::may_read_unasked(root)
}

#[derive(Serialize, Deserialize)]
pub struct IndexJob {
    pub source: String,
    pub name: String,
}

impl IndexJob {
    fn walk(&mut self, cx: &JobContext) -> Result<serde_json::Value, JobError> {
        let sources = Sources::get().map_err(failed)?;
        let id = SourceId(self.source.clone());
        let source = sources.source(&id).map_err(failed)?;
        let Some(root) = source.local_root().map(|root| root.to_path_buf()) else {
            return Ok(serde_json::json!({ "skipped": true }));
        };
        if !may_look(&root) {
            return Ok(serde_json::json!({ "skipped": true }));
        }
        if !crate::sources::volumes::still_there(&source) {
            crate::sources::watch::stop(sources, &id);
            sources
                .set_availability(&id, Availability::Lost)
                .map_err(failed)?;
            return Ok(serde_json::json!({ "lost": true }));
        }
        let store = sources.store(&id).map_err(failed)?;
        let walk_id = store.begin_walk().map_err(failed)?;
        store.retry_unreadable().map_err(failed)?;
        store
            .put(
                walk_id,
                &[Seen {
                    path: String::new(),
                    kind: store::FOLDER,
                    size: 0,
                    modified: 0,
                    inode: None,
                }],
            )
            .map_err(failed)?;
        let mut batch = Vec::with_capacity(BATCH);
        let mut marks: Vec<(String, bool)> = Vec::new();
        let mut seen = 0u64;
        let mut changed = Vec::new();
        cx.set_total(0, Unit::Items);
        let walked = walk::walk(&root, Access::Read, walk::WalkFor::Files, &mut |step| {
            if cx.cancelled() {
                return Ok(walk::WalkFlow::Stop);
            }
            let name = step.item.name.to_string_lossy();
            let away = crate::files::disk::placeholder_flags(step.item.flags);
            let kind = match step.item.kind {
                ItemKind::Dir if SKIPPED_FOLDERS.contains(&name.as_ref()) => {
                    return Ok(walk::WalkFlow::SkipDir)
                }
                ItemKind::Dir => store::FOLDER,
                ItemKind::File => store::FILE,
                ItemKind::Link => store::LINK,
                ItemKind::Other => return Ok(walk::WalkFlow::Continue),
            };
            let relative =
                store::relative(std::path::Path::new(""), step.relative).unwrap_or_default();
            marks.push((relative.clone(), away));
            batch.push(Seen {
                path: relative,
                kind,
                size: step.item.len,
                modified: millis(step.item.modified),
                inode: Some(step.item.ino),
            });
            seen += 1;
            if away && kind == store::FOLDER {
                if batch.len() >= BATCH {
                    changed.extend(store.put(walk_id, &batch).map_err(std::io::Error::other)?);
                    store
                        .set_placeholders(&std::mem::take(&mut marks))
                        .map_err(std::io::Error::other)?;
                    batch.clear();
                }
                return Ok(walk::WalkFlow::SkipDir);
            }
            if batch.len() >= BATCH {
                changed.extend(store.put(walk_id, &batch).map_err(std::io::Error::other)?);
                store
                    .set_placeholders(&std::mem::take(&mut marks))
                    .map_err(std::io::Error::other)?;
                batch.clear();
                cx.set_done(seen, Some(&name));
            }
            Ok(walk::WalkFlow::Continue)
        });
        if let Some(interrupt) = cx.interrupted() {
            return Err(JobError::Interrupted(interrupt));
        }
        walked.map_err(failed)?;
        changed.extend(store.put(walk_id, &batch).map_err(failed)?);
        store.set_placeholders(&marks).map_err(failed)?;
        cx.set_done(seen, None);
        // A drive pulled out halfway looks like a folder whose files have gone.
        if !crate::sources::volumes::still_there(&source) {
            sources
                .set_availability(&id, Availability::Lost)
                .map_err(failed)?;
            return Ok(serde_json::json!({ "lost": true }));
        }
        match store.sweep(walk_id).map_err(failed)? {
            Sweep::Swept(gone) => {
                for path in &gone {
                    sources.content().remove(&self.source, path);
                }
                sources
                    .set_availability(&id, Availability::Live)
                    .map_err(failed)?;
            }
            Sweep::Refused { .. } => {
                sources
                    .set_availability(&id, Availability::Degraded)
                    .map_err(failed)?;
            }
        }
        sources.content().commit().map_err(failed)?;
        sources.set_indexed(&id).map_err(failed)?;
        crate::sources::watch::start(sources, &source);
        Ok(serde_json::json!({ "seen": seen, "changed": changed.len() }))
    }
}

impl Job for IndexJob {
    const KIND: &'static str = "sources.index";

    fn label(&self) -> String {
        format!("Indexing {}", self.name)
    }

    fn priority(&self) -> Priority {
        Priority::Low
    }

    fn dedup_key(&self) -> Option<String> {
        Some(self.source.clone())
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(async move {
            let walked = tokio::task::block_in_place(|| self.walk(cx))?;
            if let Ok(jobs) = crate::sources::index::queue() {
                let _ = jobs.dispatch(ContentJob {
                    source: self.source.clone(),
                    name: self.name.clone(),
                });
            }
            Ok(walked)
        })
    }
}

#[derive(Serialize, Deserialize)]
pub struct ContentJob {
    pub source: String,
    pub name: String,
}

/// What reading one file came to.
struct Read {
    content_id: Option<String>,
    said: Option<String>,
    media: Option<crate::sources::media::Media>,
    text_state: i64,
}

async fn read_one(
    provider: &std::sync::Arc<dyn bytes::ByteProvider>,
    record: &Record,
    contents: bool,
) -> Result<Read, SourceError> {
    let content_id = match record.content_id.clone() {
        Some(known) => known,
        None => bytes::sampled_id(&**provider, &record.path, record.size).await?,
    };
    // What a key or a password file says never goes into an index.
    let secret = crate::files::secrets::closed_to_agents(std::path::Path::new(&record.path));
    let readable = contents
        && !secret
        && text::kind_of(&record.name) != text::Kind::None
        && record.size <= text::MOST_FILE;
    let said = if readable {
        let bytes = bytes::read_whole(&**provider, &record.path, 0, record.size).await?;
        text::extract(&record.name, bytes).await
    } else {
        None
    };
    let media = crate::sources::media::kind_of(&record.name).and_then(|_| {
        let mut ranged =
            crate::sources::media::Ranged::new(provider.clone(), &record.path, record.size);
        tokio::task::block_in_place(|| crate::sources::media::read(&record.name, &mut ranged))
    });
    Ok(Read {
        content_id: Some(content_id),
        said,
        media,
        text_state: if contents {
            store::READ
        } else {
            store::IDENTIFIED
        },
    })
}

fn keep(
    sources: &Sources,
    store: &Store,
    source: &str,
    record: &Record,
    read: &Read,
) -> crate::sources::SourceResult<()> {
    match &read.said {
        Some(said) => sources
            .content()
            .put(source, &record.path, &record.name, said)?,
        None => sources.content().remove(source, &record.path),
    }
    if let Some(media) = &read.media {
        store.set_media(&record.path, media)?;
    }
    store.set_read(record, read.content_id.as_deref(), read.text_state)
}

impl ContentJob {
    async fn pass(&mut self, cx: &JobContext) -> Result<serde_json::Value, JobError> {
        let sources = Sources::get().map_err(failed)?;
        let id = SourceId(self.source.clone());
        let source = sources.source(&id).map_err(failed)?;
        if source.local_root().is_some_and(|root| !may_look(root)) {
            return Ok(serde_json::json!({ "skipped": true }));
        }
        let store = sources.store(&id).map_err(failed)?;
        let provider = bytes::provider_for(&source, &sources.cache()).map_err(failed)?;
        let mut done = 0u64;
        let mut said = 0u64;
        loop {
            cx.check()?;
            // The person may have taken the place away, or stopped its contents being read.
            let Ok(source) = sources.source(&id) else {
                return Ok(serde_json::json!({ "removed": true }));
            };
            let batch = store.pending_content(CONTENT_BATCH).map_err(failed)?;
            if batch.is_empty() {
                break;
            }
            for record in batch {
                cx.check()?;
                if !sources.has(&id).map_err(failed)? {
                    return Ok(serde_json::json!({ "removed": true }));
                }
                let read = match read_one(&provider, &record, source.contents).await {
                    Ok(read) => read,
                    Err(error @ (SourceError::Offline(_) | SourceError::SignedOut)) => {
                        // The rest waits for the place to answer again.
                        sources
                            .set_availability(&id, Availability::Degraded)
                            .map_err(failed)?;
                        sources.content().commit().map_err(failed)?;
                        return Err(failed(error));
                    }
                    Err(_)
                        if source.local_root().is_some()
                            && !crate::sources::volumes::still_there(&source) =>
                    {
                        sources
                            .set_availability(&id, Availability::Lost)
                            .map_err(failed)?;
                        return Ok(serde_json::json!({ "lost": true }));
                    }
                    Err(_) => Read {
                        content_id: None,
                        said: None,
                        media: None,
                        text_state: store::UNREADABLE,
                    },
                };
                said += u64::from(read.said.is_some());
                keep(sources, &store, &self.source, &record, &read).map_err(failed)?;
                done += 1;
                cx.set_done(done, Some(&record.name));
            }
            sources.content().commit().map_err(failed)?;
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        crate::sources::sync::after_reading(&id);
        Ok(serde_json::json!({ "identified": done, "read": said }))
    }
}

impl Job for ContentJob {
    const KIND: &'static str = "sources.content";
    const MAX_RUNNING: usize = 1;

    fn label(&self) -> String {
        format!("Reading {}", self.name)
    }

    fn priority(&self) -> Priority {
        Priority::Low
    }

    fn dedup_key(&self) -> Option<String> {
        Some(self.source.clone())
    }

    fn keep_record(&self) -> bool {
        false
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(async move {
            cx.set_total(0, Unit::Items);
            self.pass(cx).await
        })
    }
}

static QUEUE: std::sync::OnceLock<crate::jobs::Jobs> = std::sync::OnceLock::new();

pub fn attach_queue(jobs: &crate::jobs::Jobs) {
    let _ = QUEUE.set(jobs.clone());
}

pub fn queue() -> Result<&'static crate::jobs::Jobs, String> {
    QUEUE
        .get()
        .ok_or_else(|| "Misty's background work hasn't started yet.".to_owned())
}

/// Ends what is still being read of a place that was removed.
pub(crate) fn stop_work(source: &crate::sources::SourceId) {
    let Ok(jobs) = queue() else {
        return;
    };
    let kinds = [
        IndexJob::KIND,
        ContentJob::KIND,
        crate::sources::cloud::ListJob::KIND,
    ];
    for row in jobs.list(i32::MAX as usize).unwrap_or_default() {
        if kinds.contains(&row.kind.as_str())
            && row.dedup_key.as_deref() == Some(source.0.as_str())
            && !row.status.finished()
        {
            let _ = jobs.cancel(row.id);
        }
    }
}

static ANNOUNCER: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// What to call when a listing found a place changed.
pub fn set_announcer(call: fn()) {
    let _ = ANNOUNCER.set(call);
}

pub(crate) fn announce() {
    if let Some(call) = ANNOUNCER.get() {
        call();
    }
}

/// The places something changed in since their listing under way began.
static CHANGED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn changed_places() -> MutexGuard<'static, BTreeSet<String>> {
    CHANGED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether something changed in a place since this was last asked.
pub(crate) fn changes_heard(source: &str) -> bool {
    changed_places().remove(source)
}

/// Lists a place again because something in it changed: once more after the listing under way, if
/// there is one, since that may have passed the change already.
pub fn changed(source: &crate::sources::Source) -> Result<(), String> {
    if source.local_root().is_none() {
        changed_places().insert(source.id.0.clone());
    }
    index_now(source)
}

pub fn index_now(source: &crate::sources::Source) -> Result<(), String> {
    let jobs = queue()?;
    let result = if source.local_root().is_some() {
        jobs.dispatch(IndexJob {
            source: source.id.0.clone(),
            name: source.name.clone(),
        })
    } else {
        jobs.dispatch(crate::sources::cloud::ListJob {
            source: source.id.0.clone(),
            name: source.name.clone(),
        })
    };
    result.map(drop).map_err(|error| error.to_string())
}
