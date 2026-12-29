//! Search where the index doesn't reach: another drive, a folder the index walks past, or the home
//! folder while it is still being indexed. It reads the names in the open folder and under it, the
//! nearest first, and stops at once when asked, after a while, or after many items. It never
//! follows a link, never looks inside a package, and keeps nothing.
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    time::{Duration, Instant, UNIX_EPOCH},
};

use misty_core::files::{
    disk::{files_allowed, CheckedDir, ItemKind},
    ops::{Callers, Kind, Op, OpContext},
    register_op, Access,
};
use serde::{Deserialize, Serialize};

use super::super::{
    asked_path,
    entry::{hidden_item, hidden_name, is_package_name, FileEntry},
    failed, files_gate,
    listing::io_text,
    progress::{self, Stop},
    runtime,
};
use super::{
    filter::{ScanFilter, MAX_DEPTH},
    gate,
    query::{min_score, normalize_case, score, Hit, Narrow},
    IndexState, MOST_RESULTS, SHARED, SUPERSEDED,
};

struct Limits {
    time: Duration,
    items: usize,
    found: usize,
}

const LIMITS: Limits = Limits {
    time: Duration::from_secs(10),
    items: 300_000,
    found: MOST_RESULTS,
};

/// Places that hold the whole disk again, or no files at all.
const NOT_FOLDERS: &[&str] = &["/System/Volumes", "/dev", "/proc", "/sys"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Limit {
    Time,
    Items,
    Found,
}

#[derive(Debug, Serialize)]
pub struct FolderFound {
    entries: Vec<FileEntry>,
    /// The limit that ended the search before it had looked everywhere.
    stopped: Option<Limit>,
}

#[derive(Deserialize)]
pub struct FolderSearchInput {
    path: String,
    query: String,
    #[serde(default)]
    narrow: Option<Narrow>,
}

pub struct FolderSearch;

impl Op for FolderSearch {
    const NAME: &'static str = "files.search_folder";
    const KIND: Kind = Kind::Query;
    const CALLERS: Callers = Callers::PERSON;
    type Input = FolderSearchInput;
    /// Nothing when the index already covers the folder.
    type Output = Option<FolderFound>;

    fn call(input: FolderSearchInput, cx: &OpContext) -> Result<Self::Output, String> {
        if !files_allowed() {
            return Ok(None);
        }
        let shown = asked_path(&input.path)?;
        let home = home();
        if home.as_deref().is_some_and(|home| indexed(&shown, home)) {
            return Ok(None);
        }
        let id = cx.op_id.clone().unwrap_or_else(runtime::new_op_id);
        let op = progress::Op::start(
            super::super::app()?,
            cx.caller.window(),
            &id,
            "Searching",
            0,
        );
        find(
            &shown,
            &input.query,
            &input.narrow.unwrap_or_default(),
            &ScanFilter::new(home.as_deref().unwrap_or(Path::new(""))),
            &LIMITS,
            &op.stop(),
        )
        .map(Some)
    }
}

register_op!(FolderSearch);

fn home() -> Option<PathBuf> {
    let home = CheckedDir::open_for_files(&dirs::home_dir()?, Access::Read).ok()?;
    Some(home.path().to_path_buf())
}

fn indexed(folder: &Path, home: &Path) -> bool {
    let ready = SHARED
        .get()
        .is_some_and(|shared| shared.status().state == IndexState::Ready);
    ready && files_gate::dir(folder, Access::Read).is_ok_and(|dir| covered(dir.path(), home))
}

fn covered(folder: &Path, home: &Path) -> bool {
    ScanFilter::new(home)
        .reach(folder)
        .is_some_and(|depth| depth < MAX_DEPTH)
}

fn find(
    shown: &Path,
    text: &str,
    narrow: &Narrow,
    filter: &ScanFilter,
    limits: &Limits,
    stop: &Stop,
) -> Result<FolderFound, String> {
    let began = Instant::now();
    let query = normalize_case(text);
    let bar = min_score(query.chars().count());
    let top =
        files_gate::dir(shown, Access::Read).map_err(|error| failed(shown, io_text(&error)))?;
    let real = top.path().to_path_buf();
    drop(top);
    let passes_by = |path: &Path| {
        NOT_FOLDERS
            .iter()
            .any(|place| path.starts_with(place) && !real.starts_with(place))
            || (filter.asks_first(path) && !filter.asks_first(&real))
    };
    let mut hits: Vec<(f32, Hit)> = Vec::new();
    let mut stopped = None;
    let mut seen = 0usize;
    let mut waiting = VecDeque::from([PathBuf::new()]);
    'folders: while let Some(inside) = waiting.pop_front() {
        if stop.stopped() {
            return Err(SUPERSEDED.into());
        }
        if query.is_empty() {
            break;
        }
        let read = files_gate::dir(&real.join(&inside), Access::Read).and_then(|dir| {
            let items = dir.read_dir()?;
            Ok((dir, items))
        });
        let (dir, items) = match read {
            Ok(read) => read,
            Err(error) if inside.as_os_str().is_empty() => {
                return Err(failed(shown, io_text(&error)))
            }
            Err(_) => continue,
        };
        // A folder can become a link between being listed and being opened.
        if !dir.path().starts_with(&real) {
            continue;
        }
        for item in items {
            if stop.stopped() {
                return Err(SUPERSEDED.into());
            }
            seen += 1;
            if seen > limits.items {
                stopped = Some(Limit::Items);
                break 'folders;
            }
            if began.elapsed() >= limits.time {
                stopped = Some(Limit::Time);
                break 'folders;
            }
            let name = item.name.to_string_lossy().into_owned();
            if hidden_name(&name) || hidden_item(dir.path(), &item) {
                continue;
            }
            let relative = inside.join(&item.name);
            let is_dir = item.kind == ItemKind::Dir;
            let points = score(&query, &name, is_dir);
            if points >= bar {
                let hit = Hit {
                    path: shown.join(&relative).to_string_lossy().into_owned(),
                    is_dir: is_dir && !is_package_name(&name),
                    name: name.clone(),
                    hidden: false,
                    size: item.len,
                    modified_ms: item
                        .modified
                        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
                        .map_or(0, |since| since.as_millis() as u64),
                };
                if narrow.passes(&hit) {
                    hits.push((points, hit));
                }
            }
            if is_dir && !is_package_name(&name) && !passes_by(&real.join(&relative)) {
                waiting.push_back(relative);
            }
        }
    }
    // The sort keeps the order they were found in, so the nearest comes first among equals.
    hits.sort_by(|(left, _), (right, _)| right.total_cmp(left));
    if hits.len() > limits.found {
        stopped = stopped.or(Some(Limit::Found));
    }
    let hits = hits.into_iter().map(|(_, hit)| hit).collect();
    let entries = gate(hits, limits.found, &|| !stop.stopped())?;
    Ok(FolderFound { entries, stopped })
}

#[cfg(test)]
#[path = "folder_tests.rs"]
mod tests;
