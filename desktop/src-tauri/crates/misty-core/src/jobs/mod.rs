// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! Misty's background work. A job is a typed piece of work with its own saved state: it is queued
//! by priority, runs on the async runtime's work-stealing threads, reports its progress, and can be
//! paused, resumed and cancelled. Every job is a row in `jobs.db`, so the history survives quitting
//! Misty; a job that declares itself resumable picks up from its last saved state when Misty starts
//! again, and one that doesn't is marked failed with the reason instead of lingering.
mod context;
mod manager;
mod store;

use std::{fmt, future::Future, pin::Pin};

use serde::{de::DeserializeOwned, Deserialize, Serialize};

pub use context::JobContext;
pub use manager::{Jobs, Kinds, Outcome};
pub use store::JobRow;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(transparent)]
pub struct JobId(pub uuid::Uuid);

impl JobId {
    pub fn new() -> Self {
        Self(uuid::Uuid::new_v4())
    }

    pub fn parse(text: &str) -> Option<Self> {
        uuid::Uuid::parse_str(text).ok().map(Self)
    }
}

impl Default for JobId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for JobId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Queued,
    Running,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

impl Status {
    pub fn finished(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub(crate) fn from_str(text: &str) -> Option<Self> {
        Some(match text {
            "queued" => Self::Queued,
            "running" => Self::Running,
            "paused" => Self::Paused,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            _ => return None,
        })
    }
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Low,
    #[default]
    Normal,
    High,
}

impl Priority {
    pub(crate) fn rank(self) -> i64 {
        match self {
            Self::Low => -1,
            Self::Normal => 0,
            Self::High => 1,
        }
    }

    pub(crate) fn from_rank(rank: i64) -> Self {
        match rank {
            r if r < 0 => Self::Low,
            0 => Self::Normal,
            _ => Self::High,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    #[default]
    Items,
    Bytes,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub unit: Unit,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobEvent {
    pub id: JobId,
    pub kind: String,
    pub label: String,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<Progress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<serde_json::Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interrupt {
    Pause,
    Cancel,
    Yield,
}

#[derive(Debug, thiserror::Error)]
pub enum JobError {
    #[error("interrupted")]
    Interrupted(Interrupt),
    #[error("{0}")]
    Failed(String),
    #[error("Misty couldn't save this job: {0}")]
    State(String),
    #[error("Misty couldn't read its job list: {0}")]
    Store(String),
    #[error("No job of that kind is known.")]
    UnknownKind,
    #[error("That job isn't there any more.")]
    NotFound,
    #[error("That job can't be resumed.")]
    NotResumable,
}

impl JobError {
    pub fn failed(reason: impl fmt::Display) -> Self {
        Self::Failed(reason.to_string())
    }
}

impl From<rusqlite::Error> for JobError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Store(error.to_string())
    }
}

pub type JobResult<T = serde_json::Value> = Result<T, JobError>;

pub type JobFuture<'a> = Pin<Box<dyn Future<Output = JobResult> + Send + 'a>>;

pub trait Job: Serialize + DeserializeOwned + Send + Sync + 'static {
    const KIND: &'static str;
    const RESUMABLE: bool = true;
    const MAX_RUNNING: usize = usize::MAX;

    fn label(&self) -> String;

    fn priority(&self) -> Priority {
        Priority::Normal
    }

    fn dedup_key(&self) -> Option<String> {
        None
    }

    fn keep_record(&self) -> bool {
        true
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a>;

    /// Called when the job is cancelled while it waits or is paused, so it won't run again: the
    /// place to clear what an earlier run left unfinished. A running job sees the cancel itself.
    fn abandon(&mut self) {}
}

pub(crate) trait Erased: Send + Sync {
    fn kind(&self) -> &'static str;
    fn resumable(&self) -> bool;
    fn max_running(&self) -> usize;
    fn label(&self) -> String;
    fn priority(&self) -> Priority;
    fn keep_record(&self) -> bool;
    fn state(&self) -> JobResult<Vec<u8>>;
    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a>;
    fn abandon(&mut self);
}

impl<J: Job> Erased for J {
    fn kind(&self) -> &'static str {
        J::KIND
    }

    fn resumable(&self) -> bool {
        J::RESUMABLE
    }

    fn max_running(&self) -> usize {
        J::MAX_RUNNING
    }

    fn label(&self) -> String {
        Job::label(self)
    }

    fn priority(&self) -> Priority {
        Job::priority(self)
    }

    fn keep_record(&self) -> bool {
        Job::keep_record(self)
    }

    fn state(&self) -> JobResult<Vec<u8>> {
        encode(self)
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        Job::run(self, cx)
    }

    fn abandon(&mut self) {
        Job::abandon(self)
    }
}

type Work = Box<dyn FnOnce(&JobContext) -> JobResult + Send>;

pub(crate) struct Passing {
    pub(crate) kind: &'static str,
    pub(crate) label: String,
    pub(crate) priority: Priority,
    pub(crate) work: std::sync::Mutex<Option<Work>>,
}

impl Erased for Passing {
    fn kind(&self) -> &'static str {
        self.kind
    }

    fn resumable(&self) -> bool {
        false
    }

    fn max_running(&self) -> usize {
        usize::MAX
    }

    fn label(&self) -> String {
        self.label.clone()
    }

    fn priority(&self) -> Priority {
        self.priority
    }

    fn keep_record(&self) -> bool {
        false
    }

    fn state(&self) -> JobResult<Vec<u8>> {
        Err(JobError::NotResumable)
    }

    fn run<'a>(&'a mut self, cx: &'a JobContext) -> JobFuture<'a> {
        let work = self
            .work
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        Box::pin(async move {
            match work {
                Some(work) => tokio::task::block_in_place(|| work(cx)),
                None => Err(JobError::failed("This work already ran.")),
            }
        })
    }

    fn abandon(&mut self) {}
}

pub fn encode<T: Serialize + ?Sized>(state: &T) -> JobResult<Vec<u8>> {
    rmp_serde::to_vec_named(state).map_err(|error| JobError::State(error.to_string()))
}

pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> JobResult<T> {
    rmp_serde::from_slice(bytes).map_err(|error| JobError::State(error.to_string()))
}
