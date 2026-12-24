//! The jobs other devices and agents started here: starting one, how far it is, and stopping it,
//! whether the device asks or the person here takes back their yes.
use std::{
    cell::RefCell,
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        LazyLock, Mutex, MutexGuard, PoisonError,
    },
    time::{Duration, Instant},
};

use jobs::{Interrupt, Job, JobError, JobId, JobRow, Status};
use serde::Serialize;
use storage::store::Store;

use super::link::Ended;
use crate::files::{
    agent_authorize::inside, files_gate, listing::io_text, transfer::TransferResult,
};

/// How long one end waits without hearing from the other, as long as the server keeps a transfer.
pub(super) const QUIET: Duration = Duration::from_secs(10 * 60);

pub(super) const QUIT: &str = "Misty quit before this finished.";
/// A quit may not hang on a server that doesn't answer.
const LONGEST_LEAVE: Duration = Duration::from_secs(5);

static LEAVING: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicUsize = AtomicUsize::new(0);

pub(super) fn leaving() -> bool {
    LEAVING.load(Ordering::SeqCst)
}

/// Held by work with another device while it runs, so that a quit can wait for it to clean up.
pub(super) struct Busy;

impl Busy {
    pub(super) fn begin() -> Self {
        BUSY.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Ends what runs with other devices, for a quit: none of it can go on later, and the other end
/// should hear so now instead of waiting.
pub(crate) fn leave() {
    LEAVING.store(true, Ordering::SeqCst);
    let started = Instant::now();
    while BUSY.load(Ordering::SeqCst) > 0 && started.elapsed() < LONGEST_LEAVE {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Who started a job, and the places here that it reads or changes.
#[derive(Clone, Debug, Default)]
pub(super) struct Whose {
    /// None for an agent on this computer.
    pub(super) device: Option<String>,
    pub(super) agent: Option<String>,
    pub(super) places: Vec<PathBuf>,
    /// How many yeses had been taken back when this one's was looked at.
    pub(super) since: Option<u64>,
}

#[derive(Default)]
struct Started {
    jobs: Vec<(JobId, Whose)>,
    /// How many yeses were taken back since Misty opened, and which count was whose.
    count: u64,
    devices: HashMap<String, u64>,
    folders: HashMap<(String, PathBuf), u64>,
}

static STARTED: LazyLock<Mutex<Started>> = LazyLock::new(Mutex::default);

fn started() -> MutexGuard<'static, Started> {
    STARTED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Asked before a yes is looked at. A job whose yes was taken back after that doesn't start.
pub(super) fn now() -> u64 {
    started().count
}

thread_local! {
    static TURN: RefCell<Option<(u64, Store)>> = const { RefCell::new(None) };
}

/// One request of another device, from before its checks to its answer. All of it runs on one thread.
pub(super) struct Turn;

impl Turn {
    pub(super) fn begin(store: &Store) -> Self {
        let since = now();
        TURN.with(|turn| *turn.borrow_mut() = Some((since, store.clone())));
        Self
    }

    pub(super) fn since() -> Option<u64> {
        TURN.with(|turn| turn.borrow().as_ref().map(|(since, _)| *since))
    }

    pub(super) fn store() -> Option<Store> {
        TURN.with(|turn| turn.borrow().as_ref().map(|(_, store)| store.clone()))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        TURN.with(|turn| turn.borrow_mut().take());
    }
}

/// A place by its real path too, also when nothing is there yet.
fn spellings(place: &Path) -> Vec<PathBuf> {
    let real = files_gate::real_path(place).ok().or_else(|| {
        let folder = files_gate::real_path(place.parent()?).ok()?;
        Some(folder.join(place.file_name()?))
    });
    let mut all = vec![place.to_path_buf()];
    all.extend(real.filter(|real| real != place));
    all
}

fn touches(places: &[PathBuf], roots: &[PathBuf]) -> bool {
    places.iter().any(|place| {
        roots
            .iter()
            .any(|root| inside(place, root) || inside(root, place))
    })
}

impl Started {
    fn taken_back(&self, whose: &Whose) -> Option<&'static str> {
        let since = whose.since?;
        let device = whose.device.as_ref().and_then(|id| self.devices.get(id));
        if device.is_some_and(|at| *at > since) {
            return Some("This device may not open files on that computer any more.");
        }
        let folder = self.folders.iter().any(|((agent, root), at)| {
            *at > since
                && whose.agent.as_ref() == Some(agent)
                && touches(&whose.places, std::slice::from_ref(root))
        });
        folder.then_some("The person took this folder back. Nothing was done.")
    }
}

/// Starts jobs, unless the yes they need was taken back since it was looked at. Looking again,
/// starting and noting them is one step, so that a yes that is taken back stops each of them.
pub(super) fn begin<J: Job>(mut whose: Whose, jobs: Vec<J>) -> Result<Vec<JobId>, String> {
    let queue = crate::background::jobs()?;
    whose.places = whose.places.iter().flat_map(|at| spellings(at)).collect();
    let mut started = started();
    if let Some(why) = started.taken_back(&whose) {
        return Err(why.to_owned());
    }
    started
        .jobs
        .retain(|(id, _)| matches!(queue.get(*id), Ok(Some(row)) if !row.status.finished()));
    let mut ids = Vec::new();
    for job in jobs {
        match queue.dispatch(job) {
            Ok(id) => {
                started.jobs.push((id, whose.clone()));
                ids.push(id);
            }
            Err(error) => {
                drop(started);
                cancel(ids);
                return Err(error.to_string());
            }
        }
    }
    Ok(ids)
}

fn cancel(ids: Vec<JobId>) {
    if let Ok(queue) = crate::background::jobs() {
        for id in ids {
            let _ = queue.cancel(id);
        }
    }
}

impl Started {
    fn take(&mut self, stops: impl Fn(&Whose) -> bool) -> Vec<JobId> {
        let (ended, going): (Vec<_>, Vec<_>) = std::mem::take(&mut self.jobs)
            .into_iter()
            .partition(|(_, whose)| stops(whose));
        self.jobs = going;
        ended.into_iter().map(|(id, _)| id).collect()
    }
}

/// Stops what a device has running here. Its yes has to be gone before this is called.
pub(super) fn stop_for(device: &str) {
    let ids = {
        let mut started = started();
        started.count += 1;
        let count = started.count;
        started.devices.insert(device.to_owned(), count);
        started.take(|whose| whose.device.as_deref() == Some(device))
    };
    cancel(ids);
    crate::files::progress::stop_for(device);
}

/// Stops what an agent has running that reads or changes `root`, whether its run is here or on
/// another computer. Its yes has to be gone before this is called.
pub(crate) fn stop_for_agent(agent: &str, root: &Path) {
    let roots = spellings(root);
    let ids = {
        let mut started = started();
        started.count += 1;
        let count = started.count;
        for root in &roots {
            started
                .folders
                .insert((agent.to_owned(), root.clone()), count);
        }
        started
            .take(|whose| whose.agent.as_deref() == Some(agent) && touches(&whose.places, &roots))
    };
    cancel(ids);
}

#[derive(Debug, PartialEq, Serialize)]
pub(super) struct JobView {
    pub(super) id: String,
    pub(super) state: Status,
    pub(super) done: u64,
    pub(super) total: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) error: Option<String>,
    /// Tells an error that has a code of its own from the others.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) code: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) created: Option<Vec<String>>,
}

pub(super) fn view(row: JobRow) -> JobView {
    let progress = row.progress.unwrap_or_default();
    let result: Option<TransferResult> = row
        .output
        .and_then(|output| serde_json::from_value(output).ok());
    let failure = result
        .as_ref()
        .and_then(|result| result.failed.first())
        .map(|failure| failure.error.clone());
    let failed = failure.is_some();
    let error = row.error.or(failure);
    JobView {
        id: row.id.to_string(),
        // What couldn't be copied is never passed over as if all of it was.
        state: if failed { Status::Failed } else { row.status },
        done: progress.done,
        total: progress.total.max(progress.done),
        code: error.as_deref().and_then(super::expected::code_of),
        error,
        created: result.map(|result| result.created),
    }
}

pub(super) fn row(id: &str) -> Result<Option<JobRow>, String> {
    let Some(id) = JobId::parse(id) else {
        return Ok(None);
    };
    let row = crate::background::jobs()?
        .get(id)
        .map_err(|error| error.to_string())?;
    Ok(row.filter(|row| crate::files::jobs::shows(&row.kind)))
}

pub(super) fn said(name: &str, error: &io::Error) -> String {
    if matches!(
        error.kind(),
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded
    ) {
        format!("{name}: There isn't enough room on this disk.")
    } else {
        format!("{name}: {}", io_text(error))
    }
}

pub(super) fn job_error(ended: Ended) -> JobError {
    match ended {
        // Stopping at either end is the same to the person: it stopped.
        Ended::StoppedHere | Ended::StoppedThere => JobError::Interrupted(Interrupt::Cancel),
        Ended::Left => JobError::failed(QUIT),
        Ended::Failed(why) => JobError::Failed(why),
    }
}
