//! What agents on this computer are doing to files, for the owner's other devices with the same
//! folder open. It is kept in memory and holds which files a step names, never what is in them.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError, RwLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::project::disk;
use crate::project::run_files::{self, RunFiles};
use crate::project::run_snapshots::{self as snapshots, Record};

/// Shorter than any limit on how long a request may take.
const LONGEST_WAIT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 15 });
/// How long a run's last snapshot may take after the run ended.
const LAST_SNAPSHOT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 25 });
const LOOK_EVERY: Duration = Duration::from_millis(200);
pub const MOST_KEPT: usize = 4_000;
const MOST_KEPT_BYTES: usize = 8 * 1024 * 1024;

/// One step of a run that may change files, or with no `item`, the run's end.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunStep {
    pub run_id: String,
    pub item: Option<Value>,
}

impl RunStep {
    fn is_command(&self) -> bool {
        self.item
            .as_ref()
            .is_some_and(|item| item["type"] == "command")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSteps {
    /// Where to go on from next time.
    pub cursor: String,
    pub steps: Vec<RunStep>,
    /// Steps since the last time are gone, so what they did can't be told.
    pub missed: bool,
}

struct Kept {
    folder: PathBuf,
    size: usize,
    step: RunStep,
}

#[derive(Default)]
struct State {
    /// The number of the first step in `kept`.
    first: u64,
    kept: VecDeque<Kept>,
    size: usize,
    /// How each step of a run under way was last told, since most news about one is its output.
    last: HashMap<String, HashMap<String, String>>,
}

type Stores = Box<dyn Fn() -> Vec<PathBuf> + Send + Sync>;
type Owns = Box<dyn Fn(&str) -> bool + Send + Sync>;

pub struct RunLog {
    /// Tells the steps of this program from those of an earlier one.
    id: String,
    state: Mutex<State>,
    news: Condvar,
    stores: Stores,
    owns: Owns,
}

static SERVED: RwLock<Option<Arc<RunLog>>> = RwLock::new(None);

/// Lets projects on this computer answer about its runs. Only the agents host does this.
pub fn serve(log: &Arc<RunLog>) {
    *SERVED.write().unwrap_or_else(PoisonError::into_inner) = Some(log.clone());
}

pub(crate) fn served() -> Result<Arc<RunLog>, String> {
    SERVED
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .ok_or_else(|| "Agents don\u{2019}t run here.".into())
}

/// Paths as they are on this computer, since another one can't tell which folder they start from.
pub fn absolutize_value(folder: &Path, value: &mut Value) {
    match value {
        Value::String(path) if !path.is_empty() => {
            *value = json!(folder.join(&*path).to_string_lossy());
        }
        Value::Array(places) => places
            .iter_mut()
            .filter_map(|place| place.get_mut("path"))
            .for_each(|path| absolutize_value(folder, path)),
        _ => {}
    }
}

pub fn canonical_folder(path: &Path) -> PathBuf {
    disk::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

impl RunLog {
    /// `stores` are where snapshots of runs are kept, and `owns` says whether an account's runs
    /// belong to the person this log answers.
    pub fn new(
        stores: impl Fn() -> Vec<PathBuf> + Send + Sync + 'static,
        owns: impl Fn(&str) -> bool + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            id: uuid::Uuid::new_v4().simple().to_string(),
            state: Mutex::default(),
            news: Condvar::new(),
            stores: Box::new(stores),
            owns: Box::new(owns),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Records one step (or, when `item` is `None`, the end) of a run working in `folder`.
    pub fn record_step(
        &self,
        folder: &Path,
        run_id: &str,
        dedup_id: Option<&str>,
        item: Option<Value>,
    ) {
        let folder = canonical_folder(folder);
        let mut state = self.lock();
        let mut size = run_id.len();
        let item = match (dedup_id, item) {
            (Some(id), Some(told)) => {
                let written = told.to_string();
                size += written.len();
                let last = state.last.entry(run_id.to_owned()).or_default();
                if last.insert(id.to_owned(), written.clone()) == Some(written) {
                    return;
                }
                Some(told)
            }
            (None, Some(told)) => {
                size += told.to_string().len();
                Some(told)
            }
            (_, None) => {
                state.last.remove(run_id);
                None
            }
        };
        state.size += size;
        state.kept.push_back(Kept {
            folder,
            size,
            step: RunStep {
                run_id: run_id.to_owned(),
                item,
            },
        });
        while state.kept.len() > MOST_KEPT || state.size > MOST_KEPT_BYTES {
            let Some(old) = state.kept.pop_front() else {
                break;
            };
            state.size -= old.size;
            state.first += 1;
        }
        drop(state);
        self.news.notify_all();
    }

    fn cursor(&self, at: u64) -> String {
        format!("{}:{at}", self.id)
    }

    /// The steps after a cursor of runs that share files with `root`, as soon as there are any.
    /// Without a cursor it answers where to start from. It says nothing after a while.
    pub fn wait(&self, root: &Path, after: Option<&str>) -> RunSteps {
        let root = canonical_folder(root);
        let deadline = Instant::now() + LONGEST_WAIT;
        let mut state = self.lock();
        let next = |state: &State| state.first + state.kept.len() as u64;
        let from = after
            .and_then(|after| {
                after
                    .strip_prefix(&self.id)?
                    .strip_prefix(':')?
                    .parse::<u64>()
                    .ok()
            })
            .filter(|from| (state.first..=next(&state)).contains(from));
        let Some(from) = from else {
            return RunSteps {
                cursor: self.cursor(next(&state)),
                steps: Vec::new(),
                missed: after.is_some(),
            };
        };
        loop {
            // Steps may have been dropped while this waited.
            let missed = state.first > from;
            let skip = usize::try_from(from.saturating_sub(state.first)).unwrap_or(usize::MAX);
            let steps: Vec<RunStep> = state
                .kept
                .iter()
                .skip(skip)
                .filter(|kept| {
                    // The names in a command start from the run's folder, not from one inside it.
                    kept.folder.starts_with(&root)
                        || (root.starts_with(&kept.folder) && !kept.step.is_command())
                })
                .map(|kept| kept.step.clone())
                .collect();
            let left = deadline.saturating_duration_since(Instant::now());
            if missed || !steps.is_empty() || left.is_zero() {
                return RunSteps {
                    cursor: self.cursor(next(&state)),
                    steps: if missed { Vec::new() } else { steps },
                    missed,
                };
            }
            state = self
                .news
                .wait_timeout(state, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    fn record(&self, run_id: &str) -> Option<(PathBuf, Record)> {
        (self.stores)().into_iter().find_map(|store| {
            let record = snapshots::read_record(&store, run_id)?;
            (self.owns)(&record.account).then_some((store, record))
        })
    }

    /// See `run_files::run_files`. `None` when this computer has no snapshot of such a run, or when
    /// the run worked in another folder.
    pub fn files(
        &self,
        root: &Path,
        run_id: &str,
        paths: &[String],
        ended: bool,
    ) -> Result<Option<RunFiles>, String> {
        let deadline = Instant::now() + LAST_SNAPSHOT;
        loop {
            let Some((store, record)) = self.record(run_id) else {
                return Ok(None);
            };
            // Whoever took the first snapshot takes the last one, right after the run ended.
            if ended
                && record.before.is_some()
                && record.after.is_none()
                && Instant::now() < deadline
            {
                std::thread::sleep(LOOK_EVERY);
                continue;
            }
            return run_files::run_files(&store, &record, Some(root), paths, ended);
        }
    }
}

