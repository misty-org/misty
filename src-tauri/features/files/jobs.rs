//! Files' kinds of background job, and the bridge from the opId a window names its work by to the
//! job doing it. A transfer's progress goes out on `files://progress` to every window, carrying its
//! job id and status, so the Transfers list shows it and can pause it, resume it or stop it, and
//! a transfer that Misty picked up after a restart shows there too, under its job id.
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, MutexGuard},
};

use jobs::{JobEvent, JobId, Kinds, Outcome, Status};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::broadcast::error::RecvError;

use super::transfer::{TransferJob, TransferResult};

pub fn register(kinds: &mut Kinds) {
    kinds.add::<TransferJob>();
    kinds.add::<crate::sources_app::transfer::SourceTransferJob>();
    kinds.add::<crate::sources_app::transcribe::TranscribeJob>();
    kinds.add::<crate::sources_app::archives::ExportJob>();
    kinds.add::<crate::files::footage::ShotsJob>();
    kinds.add::<crate::files::footage::ProxyJob>();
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
    let id = jobs.dispatch(job).map_err(|error| error.to_string())?;
    by_op().insert(op_id.to_owned(), id);
    let outcome = jobs.wait(id).await;
    by_op().remove(op_id);
    match outcome {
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
    let Some(id) = by_op().get(op_id).copied() else {
        return false;
    };
    if let Ok(jobs) = crate::background::jobs() {
        let _ = jobs.cancel(id);
    }
    true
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
    Payload {
        op_id: op_of(event.id),
        job_id: event.id.to_string(),
        label: event.label,
        status: event.status,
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
                Ok(event) if event.kind == "files.transfer" || event.kind == "sources.transfer" => {
                    let _ = app.emit(super::progress::EVENT, payload(event));
                }
                Ok(_) | Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => break,
            }
        }
    });
}
