use std::path::{Path, PathBuf};

use misty_core::project::run_snapshots::{self as snapshots, begin_record, finish_record};
use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime};

use super::tool_policy::RunFacts;
use crate::app::runtime::MistyRuntime;

pub(super) fn root<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    Some(
        app.try_state::<MistyRuntime>()?
            .environment
            .misty_dir()
            .join(snapshots::STORE),
    )
}

pub(crate) fn snapshot_of<R: Runtime>(
    app: &AppHandle<R>,
    folder: &Path,
) -> Result<(PathBuf, git2::Oid), String> {
    let root = root(app).ok_or("Misty isn't ready yet.")?;
    let id = snapshots::take(&root, folder)?;
    Ok((root, id))
}

pub(crate) fn snapshot_repository(root: &Path, folder: &Path) -> Result<git2::Repository, String> {
    snapshots::repository(root, folder)
}

async fn folder_of<R: Runtime>(app: &AppHandle<R>, body: &Value) -> Option<PathBuf> {
    let runtime = app.try_state::<MistyRuntime>()?;
    if !crate::engines::runs::wants(body) {
        return None;
    }
    let conversation = body["conversation_id"].as_str().unwrap_or("").to_owned();
    let account = body["account"].as_str().unwrap_or("").to_owned();
    let requested_ws = body["workspace_folder"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let db = runtime.environment.store();
    let folder = tokio::task::spawn_blocking(move || {
        if let Some(ws) = requested_ws {
            let asked = PathBuf::from(&ws);
            if asked.is_absolute() && !account.is_empty() {
                if let Ok(canonical) = misty_core::files::fs::canonicalize(&asked) {
                    if misty_core::files::fs::is_dir(&canonical) {
                        if let Ok(conn) = db.connect() {
                            if crate::engines::store::in_linked_project(&conn, &account, &canonical)
                                .unwrap_or(false)
                            {
                                return Some(canonical);
                            }
                        }
                    }
                }
            }
            return None;
        }
        if conversation.is_empty() {
            return None;
        }
        crate::engines::chat_folder::working_folder(&db, &conversation).ok()
    })
    .await
    .ok()
    .flatten()?;
    misty_core::files::fs::is_dir(&folder).then_some(folder)
}

pub(super) async fn before_run<R: Runtime>(app: &AppHandle<R>, run_id: &str, body: &Value) {
    let facts = RunFacts::of_request(run_id, body);
    let conversation = body["conversation_id"].as_str().unwrap_or("").to_owned();
    if facts.planning || conversation.is_empty() {
        return;
    }
    let Some(root) = root(app) else { return };
    let Some(folder) = folder_of(app, body).await else {
        return;
    };
    let run_id = run_id.to_owned();
    let _ = tokio::task::spawn_blocking(move || {
        begin_record(&root, run_id, facts.account, conversation, &folder)
    })
    .await;
}

pub(super) fn after_run<R: Runtime>(app: &AppHandle<R>, run_id: &str, event: &Value) {
    let kind = event["type"].as_str().unwrap_or("");
    if !matches!(
        kind,
        "invocation.completed" | "invocation.failed" | "invocation.canceled"
    ) {
        return;
    }
    let Some(root) = root(app) else { return };
    let run_id = run_id.to_owned();
    tauri::async_runtime::spawn_blocking(move || finish_record(&root, &run_id));
}

#[cfg(test)]
#[path = "turn_rewind_tests.rs"]
mod tests;
