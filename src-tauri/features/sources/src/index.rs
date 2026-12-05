// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Indexing a source, as two background jobs at low priority. `sources.index` walks a source on
//! this computer through the disk gate into its store in batches of 512, stamping every row with
//! the walk, then sweeps what the walk didn't see (unless that is most of the source, when the
//! source is marked degraded instead). `sources.content` then gives every file its content identity
//! and, for a source marked for contents, reads what it says into the content index. A walk that
//! is interrupted starts again; the content pass picks up where it stopped, since the store says
//! which files still wait.
use std::time::Duration;

use file_access::{
    disk::{walk, ItemKind},
    Access,
};
use jobs::{Job, JobContext, JobError, JobFuture, Priority, Unit};
use serde::{Deserialize, Serialize};

use crate::{
    bytes, store,
    store::{Seen, Sweep},
    text, Availability, SourceId, Sources,
};

const BATCH: usize = 512;
const CONTENT_BATCH: usize = 64;
const SKIPPED_FOLDERS: &[&str] = &[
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

fn millis(time: Option<std::time::SystemTime>) -> i64 {
    time.and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

fn failed(error: impl std::fmt::Display) -> JobError {
    JobError::failed(error)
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
        if file_access::disk::fs_disk::metadata(&root).is_err() {
            sources
                .set_availability(&id, Availability::Lost)
                .map_err(failed)?;
            return Ok(serde_json::json!({ "lost": true }));
        }
        let store = sources.store(&id).map_err(failed)?;
        let walk_id = store.begin_walk().map_err(failed)?;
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
        let walked = walk::walk(&root, Access::Read, walk::WalkFor::Person, &mut |step| {
            if cx.cancelled() {
                return Ok(walk::WalkFlow::Stop);
            }
            let name = step.item.name.to_string_lossy();
            let away = file_access::disk::placeholder_flags(step.item.flags);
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
        match store.sweep(walk_id).map_err(failed)? {
            Sweep::Swept(gone) => {
                for path in &gone {
                    sources.content().remove(&self.source, path);
                }
                sources
                    .set_availability(&id, Availability::Live)
                    .map_err(failed)?;
            }
            Sweep::Refused { would_remove, of } => {
                sources
                    .set_availability(&id, Availability::Degraded)
                    .map_err(failed)?;
                store
                    .set_meta("degraded", &format!("{would_remove} of {of}"))
                    .map_err(failed)?;
            }
        }
        sources.content().commit().map_err(failed)?;
        sources.set_indexed(&id).map_err(failed)?;
        crate::watch::start(sources, &source);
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
            if let Ok(jobs) = crate::index::queue() {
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

impl ContentJob {
    async fn pass(&mut self, cx: &JobContext) -> Result<serde_json::Value, JobError> {
        let sources = Sources::get().map_err(failed)?;
        let id = SourceId(self.source.clone());
        let source = sources.source(&id).map_err(failed)?;
        let store = sources.store(&id).map_err(failed)?;
        let provider =
            bytes::provider_for(&source, &sources.dir().join("cache")).map_err(failed)?;
        let mut done = 0u64;
        let mut read = 0u64;
        loop {
            cx.check()?;
            let batch = store.pending_content(CONTENT_BATCH).map_err(failed)?;
            if batch.is_empty() {
                break;
            }
            for record in batch {
                cx.check()?;
                let content_id = match record.content_id.clone() {
                    Some(known) => Some(known),
                    None => bytes::sampled_id(&*provider, &record.path, record.size)
                        .await
                        .ok(),
                };
                let mut text_state = 2;
                let kind = text::kind_of(&record.name);
                if source.contents && kind != text::Kind::None && record.size <= text::MOST_FILE {
                    if let Ok(bytes) = provider.read_range(&record.path, 0, record.size).await {
                        if let Some(body) = text::extract(&record.name, bytes).await {
                            sources
                                .content()
                                .put(&self.source, &record.path, &record.name, &body)
                                .map_err(failed)?;
                            if crate::meaning::wants_text() {
                                crate::meaning::hand(crate::meaning::Found {
                                    source: &id,
                                    path: &record.path,
                                    name: &record.name,
                                    content_id: content_id.as_deref(),
                                    read: crate::meaning::Read::Text(&body),
                                });
                            }
                            read += 1;
                        }
                    }
                    text_state = 1;
                }
                if source.contents
                    && crate::meaning::wants_pictures()
                    && crate::media::kind_of(&record.name) == Some(crate::media::Kind::Picture)
                    && record.size <= crate::meaning::MOST_PICTURE
                {
                    if let Ok(bytes) = provider.read_range(&record.path, 0, record.size).await {
                        crate::meaning::hand(crate::meaning::Found {
                            source: &id,
                            path: &record.path,
                            name: &record.name,
                            content_id: content_id.as_deref(),
                            read: crate::meaning::Read::Picture(&bytes),
                        });
                    }
                }
                if crate::media::kind_of(&record.name).is_some() {
                    let mut ranged =
                        crate::media::Ranged::new(provider.clone(), &record.path, record.size);
                    let read = tokio::task::block_in_place(|| {
                        crate::media::read(&record.name, &mut ranged)
                    });
                    if let Some(media) = read {
                        let _ = store.set_media(&record.path, &media);
                    }
                    let heard = store
                        .transcript(&record.path)
                        .ok()
                        .flatten()
                        .is_some_and(|(kept, _)| kept.is_some() && kept == content_id);
                    if source.contents && crate::media::speaks(&record.name) && !heard {
                        crate::media::ask_transcript(&id, &record.path, &record.name);
                    }
                }
                store
                    .set_content(&record.path, content_id.as_deref(), text_state)
                    .map_err(failed)?;
                done += 1;
                cx.set_done(done, Some(&record.name));
            }
            sources.content().commit().map_err(failed)?;
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        crate::sync::after_reading(&id);
        Ok(serde_json::json!({ "identified": done, "read": read }))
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

static QUEUE: std::sync::OnceLock<jobs::Jobs> = std::sync::OnceLock::new();

pub fn attach_queue(jobs: &jobs::Jobs) {
    let _ = QUEUE.set(jobs.clone());
}

pub fn queue() -> Result<&'static jobs::Jobs, String> {
    QUEUE
        .get()
        .ok_or_else(|| "Misty's background work hasn't started yet.".to_owned())
}

pub fn index_now(source: &crate::Source) -> Result<(), String> {
    let jobs = queue()?;
    let result = if source.kind.local() {
        jobs.dispatch(IndexJob {
            source: source.id.0.clone(),
            name: source.name.clone(),
        })
    } else {
        jobs.dispatch(crate::cloud::ListJob {
            source: source.id.0.clone(),
            name: source.name.clone(),
        })
    };
    result.map(drop).map_err(|error| error.to_string())
}
