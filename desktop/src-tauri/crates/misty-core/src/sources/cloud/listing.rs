//! Lists a place for this computer's index.
use crate::jobs::{Job, JobContext, JobError, JobFuture, Priority, Unit};
use serde::{Deserialize, Serialize};

use super::{CloudProvider, Walked};
use crate::sources::{
    store::{self, Seen, Sweep},
    Availability, SourceError, SourceId, Sources,
};

#[derive(Serialize, Deserialize)]
pub struct ListJob {
    pub source: String,
    pub name: String,
}

impl ListJob {
    async fn list(&self, cx: &JobContext) -> Result<serde_json::Value, JobError> {
        let fail = |error: SourceError| JobError::failed(error);
        let sources = Sources::get().map_err(fail)?;
        let id = SourceId(self.source.clone());
        let source = sources.source(&id).map_err(fail)?;
        if source.local_root().is_some() {
            return Ok(serde_json::json!({ "skipped": true }));
        }
        let entries = match CloudProvider::for_source(&source) {
            Ok(provider) => provider.walk_while(&|| !cx.cancelled()).await,
            Err(error) => Err(error),
        };
        let Walked { found, left_out } = match entries {
            Ok(walked) => walked,
            Err(error) => {
                sources
                    .set_availability(&id, Availability::Degraded)
                    .map_err(fail)?;
                return Err(fail(error));
            }
        };
        cx.check()?;
        if !sources.has(&id).map_err(fail)? {
            return Ok(serde_json::json!({ "removed": true }));
        }
        let store = sources.store(&id).map_err(fail)?;
        let walk = store.begin_walk().map_err(fail)?;
        store.retry_unreadable().map_err(fail)?;
        let mut seen: Vec<Seen> = vec![Seen {
            path: String::new(),
            kind: store::FOLDER,
            size: 0,
            modified: 0,
            inode: None,
        }];
        let away: Vec<(String, bool)> = found
            .iter()
            .map(|entry| (entry.path.clone(), entry.online_only))
            .collect();
        seen.extend(found.into_iter().map(|entry| Seen {
            path: entry.path,
            kind: if entry.folder {
                store::FOLDER
            } else {
                store::FILE
            },
            size: entry.size,
            modified: entry.modified,
            inode: None,
        }));
        cx.set_total(seen.len() as u64, Unit::Items);
        let mut changed = false;
        for chunk in seen.chunks(512) {
            changed |= !store.put(walk, chunk).map_err(fail)?.is_empty();
            cx.advance(chunk.len() as u64, None);
        }
        store.set_placeholders(&away).map_err(fail)?;
        for folder in &left_out {
            store.keep_under(walk, &folder.path).map_err(fail)?;
        }
        let now = match store.sweep(walk).map_err(fail)? {
            Sweep::Swept(gone) => {
                changed |= !gone.is_empty();
                for path in gone {
                    sources.content().remove(&self.source, &path);
                }
                Availability::Live
            }
            Sweep::Refused { .. } => Availability::Degraded,
        };
        sources.set_availability(&id, now).map_err(fail)?;
        sources.content().commit().map_err(fail)?;
        sources.set_indexed(&id).map_err(fail)?;
        if let Ok(jobs) = crate::sources::index::queue() {
            let _ = jobs.dispatch(crate::sources::index::ContentJob {
                source: self.source.clone(),
                name: self.name.clone(),
            });
        }
        if changed || now != source.availability {
            crate::sources::index::announce();
        }
        Ok(serde_json::json!({
            "source": self.source,
            "listed": seen.len(),
            "leftOut": left_out,
        }))
    }
}

impl Job for ListJob {
    const KIND: &'static str = "sources.list";
    const MAX_RUNNING: usize = 2;

    fn label(&self) -> String {
        format!("Listing {}", self.name)
    }

    fn priority(&self) -> Priority {
        Priority::Low
    }

    fn dedup_key(&self) -> Option<String> {
        Some(self.source.clone())
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Box::pin(async move {
            loop {
                let listed = {
                    crate::sources::index::changes_heard(&self.source);
                    self.list(cx).await?
                };
                // What changed while this was read may lie in a folder already passed.
                if !crate::sources::index::changes_heard(&self.source) {
                    return Ok(listed);
                }
            }
        })
    }
}
