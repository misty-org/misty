use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use super::handler::{Change, Raw};
use super::{feed, notify_raw, Root};

pub(super) fn current_id() -> u64 {
    0
}

pub(super) struct Stream {
    _watcher: RecommendedWatcher,
}

impl Stream {
    pub(super) fn start(
        roots: &[Root],
        _quiet: &[std::path::PathBuf],
        _since: Option<u64>,
    ) -> Result<Self, String> {
        let failed =
            |error: notify::Error| format!("Files couldn't follow changes on the disk: {error}");
        let all: Vec<Root> = roots.to_vec();
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| match event {
                Ok(event) => feed(notify_raw::raws(event, &all)),
                Err(_) => feed(
                    all.iter()
                        .map(|root| Raw::new(root.path.clone(), Change::Overflow, 0))
                        .collect(),
                ),
            })
            .map_err(failed)?;
        for root in roots {
            let mode = if root.recursive {
                RecursiveMode::Recursive
            } else {
                RecursiveMode::NonRecursive
            };
            watcher.watch(&root.path, mode).map_err(failed)?;
        }
        Ok(Self { _watcher: watcher })
    }
}
