//! Files' kinds of background job, and the bridge from the opId a window names its work by to the
//! job doing it. A transfer's progress goes out on `files://progress` to every window, carrying its
//! job id and status, so the Transfers list shows it and can pause it, resume it or stop it, and
//! a transfer that Misty picked up after a restart shows there too, under its job id.
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, MutexGuard},
};

use jobs::{Job, JobEvent, JobId, Kinds, Outcome, Status};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::broadcast::error::RecvError;

use super::remote::{BetweenJob, ReceiveJob, SendJob};
use super::transfer::{TransferJob, TransferResult};
use crate::sources_app::{archives::ExportJob, transfer::SourceTransferJob};
use sources::sync::SyncJob;

/// The kinds the Transfers list shows.
const SHOWN: [&str; 6] = [
    TransferJob::KIND,
    SourceTransferJob::KIND,
    ExportJob::KIND,
    SendJob::KIND,
    ReceiveJob::KIND,
    BetweenJob::KIND,
];

pub(crate) fn shows(kind: &str) -> bool {
    SHOWN.contains(&kind)
}

/// The other device doesn't wait for one that is on its way to it or from it.
pub(crate) fn can_pause(kind: &str) -> bool {
    ![SendJob::KIND, ReceiveJob::KIND, BetweenJob::KIND].contains(&kind)
}

pub fn register(kinds: &mut Kinds) {
    kinds.add::<TransferJob>();
    kinds.add::<SourceTransferJob>();
    kinds.add::<ExportJob>();
    kinds.add::<SendJob>();
    kinds.add::<ReceiveJob>();
    kinds.add::<BetweenJob>();
}

static BY_OP: LazyLock<Mutex<HashMap<String, JobId>>> = LazyLock::new(Mutex::default);

fn by_op() -> MutexGuard<'static, HashMap<String, JobId>> {
    BY_OP
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Payload {
    op_id: String,
    job_id: String,
    label: String,
    status: Status,
    can_pause: bool,
    done_bytes: u64,
    total_bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    item: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

pub(crate) async fn run_transfer<J: jobs::Job>(
    op_id: &str,
    job: J,
) -> Result<TransferResult, String> {
    let jobs = crate::background::jobs()?;
    // Known before the job is, so even its first event goes out under the window's own id.
    let id = JobId::new();
    by_op().insert(op_id.to_owned(), id);
    if let Err(error) = jobs.dispatch_as(id, job) {
        by_op().remove(op_id);
        return Err(error.to_string());
    }
    if super::progress::stopped_early(op_id) {
        let _ = jobs.cancel(id);
    }
    match jobs.wait(id).await {
        Outcome::Completed(value) => {
            serde_json::from_value(value).map_err(|error| error.to_string())
        }
        Outcome::Cancelled => Ok(TransferResult {
            cancelled: true,
            ..TransferResult::default()
        }),
        Outcome::Failed(reason) => Err(reason),
    }
}

pub(crate) fn cancel_for_op(op_id: &str) -> bool {
    // A transfer picked up after a restart goes by its job's own id.
    let known = by_op().get(op_id).copied();
    let Some(id) = known.or_else(|| JobId::parse(op_id)) else {
        return false;
    };
    crate::background::jobs().is_ok_and(|jobs| jobs.cancel(id).is_ok())
}

/// Stops every job that reads or writes the person's own files, for when they close the computer to
/// Files. Each clears what it had half made on its way out.
pub(super) fn stop_all(jobs: &jobs::Jobs) {
    let rows = jobs.list(i32::MAX as usize).unwrap_or_default();
    for row in rows {
        let ours = SHOWN.contains(&row.kind.as_ref()) || row.kind == SyncJob::KIND;
        if ours && !row.status.finished() {
            let _ = jobs.cancel(row.id);
        }
    }
}

fn op_of(id: JobId) -> String {
    by_op()
        .iter()
        .find(|(_, job)| **job == id)
        .map(|(op, _)| op.clone())
        .unwrap_or_else(|| id.to_string())
}

fn payload(event: JobEvent) -> Payload {
    let progress = event.progress.unwrap_or_default();
    let op_id = op_of(event.id);
    if event.status.finished() {
        by_op().remove(&op_id);
    }
    Payload {
        op_id,
        job_id: event.id.to_string(),
        label: event.label,
        status: event.status,
        can_pause: can_pause(&event.kind),
        done_bytes: progress.done,
        total_bytes: progress.total.max(progress.done),
        item: progress.item,
        error: event.error,
    }
}

pub(crate) fn forward(app: &AppHandle, queue: &jobs::Jobs) {
    let mut events = queue.subscribe();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) if SHOWN.contains(&event.kind.as_ref()) => {
                    let _ = app.emit(super::progress::EVENT, payload(event));
                }
                Ok(_) | Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => break,
            }
        }
    });
}
