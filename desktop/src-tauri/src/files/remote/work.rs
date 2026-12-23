//! The jobs other devices started here: starting one, how far it is, and stopping it, whether the
//! device asks or the person here takes back their yes.
use std::{
    collections::HashMap,
    io,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        LazyLock, Mutex, MutexGuard, PoisonError,
    },
    time::{Duration, Instant},
};

use jobs::{Interrupt, Job, JobError, JobId, JobRow, Status};
use serde::Serialize;

use super::link::Ended;
use crate::files::listing::io_text;
use crate::files::transfer::TransferResult;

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

static STARTED: LazyLock<Mutex<HashMap<String, Vec<JobId>>>> = LazyLock::new(Mutex::default);

fn started() -> MutexGuard<'static, HashMap<String, Vec<JobId>>> {
    STARTED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn begin<J: Job>(device: &str, job: J) -> Result<JobId, String> {
    let queue = crate::background::jobs()?;
    let id = queue.dispatch(job).map_err(|error| error.to_string())?;
    let mut started = started();
    let own = started.entry(device.to_owned()).or_default();
    own.retain(|id| matches!(queue.get(*id), Ok(Some(row)) if !row.status.finished()));
    own.push(id);
    Ok(id)
}

pub(super) fn stop_for(device: &str) {
    let own = started().remove(device).unwrap_or_default();
    if let Ok(queue) = crate::background::jobs() {
        for id in own {
            let _ = queue.cancel(id);
        }
    }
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
