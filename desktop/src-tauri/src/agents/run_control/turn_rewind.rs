pub(crate) use misty_agents::starts::run_control::turn_rewind::*;
use std::path::Path;

use misty_core::project::run_snapshots::{self as snapshots, finish_record};
use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime};

use crate::app::runtime::MistyRuntime;

pub(crate) fn snapshot_repository(root: &Path, folder: &Path) -> Result<git2::Repository, String> {
    snapshots::repository(root, folder)
}

pub(super) fn after_run<R: Runtime>(app: &AppHandle<R>, run_id: &str, event: &Value) {
    let kind = event["type"].as_str().unwrap_or("");
    if !matches!(
        kind,
        "invocation.completed" | "invocation.failed" | "invocation.canceled"
    ) {
        return;
    }
    let Some(root) = app
        .try_state::<MistyRuntime>()
        .and_then(|runtime| root(&runtime.environment.store()))
    else {
        return;
    };
    let run_id = run_id.to_owned();
    tauri::async_runtime::spawn_blocking(move || finish_record(&root, &run_id));
}

#[cfg(test)]
#[path = "turn_rewind_tests.rs"]
mod tests;
