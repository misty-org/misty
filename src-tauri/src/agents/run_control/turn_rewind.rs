use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime};

use super::tool_policy::RunFacts;
use super::turn_snapshots::{self as snapshots, Record};
use crate::app::runtime::MistyRuntime;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or_default()
}

fn root<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    Some(
        app.try_state::<MistyRuntime>()?
            .environment
            .misty_dir()
            .join("turn-snapshots"),
    )
}

fn folder_lock(folder: &Path) -> Arc<Mutex<()>> {
    static LOCKS: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> =
        LazyLock::new(Default::default);
    let key = ::files::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    LOCKS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .entry(key)
        .or_default()
        .clone()
}

fn snapshot_locked(root: &Path, folder: &Path) -> Result<git2::Oid, String> {
    let lock = folder_lock(folder);
    let _held = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    snapshots::snapshot(root, folder)
}

pub(crate) fn snapshot_of<R: Runtime>(
    app: &AppHandle<R>,
    folder: &Path,
) -> Result<(PathBuf, git2::Oid), String> {
    let root = root(app).ok_or("Misty isn't ready yet.")?;
    let id = snapshot_locked(&root, folder)?;
    Ok((root, id))
}

pub(crate) fn snapshot_repository(root: &Path, folder: &Path) -> Result<git2::Repository, String> {
    snapshots::repository(root, folder)
}

async fn folder_of<R: Runtime>(app: &AppHandle<R>, body: &Value) -> Option<PathBuf> {
    let runtime = app.try_state::<MistyRuntime>()?;
    if crate::engines::runs::wants(body) {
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
                    if let Ok(canonical) = ::files::fs::canonicalize(&asked) {
                        if ::files::fs::is_dir(&canonical) {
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
        return ::files::fs::is_dir(&folder).then_some(folder);
    }
    let scope = body["device_contexts"].as_array()?.iter().find(|context| {
        context["kind"] == "local_folder"
            && context["capabilities"]
                .as_array()
                .is_some_and(|granted| granted.iter().any(|name| name == "folder.write"))
    })?;
    let scope = scope["opaque_ref"].as_str()?.to_owned();
    runtime.agents.folder_root(scope).await.ok()
}

pub(super) async fn before_run<R: Runtime>(app: &AppHandle<R>, run_id: &str, body: &Value) {
    let facts = RunFacts::of_request(run_id, body);
    let conversation = body["conversation_id"].as_str().unwrap_or("").to_owned();
    if !facts.parent_run_id.is_empty() || facts.planning || conversation.is_empty() {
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

fn begin_record(root: &Path, run_id: String, account: String, conversation: String, folder: &Path) {
    static PRUNED: std::sync::Once = std::sync::Once::new();
    PRUNED.call_once(|| {
        snapshots::prune(root, now_ms() - snapshots::KEPT_DAYS * 24 * 60 * 60 * 1000)
    });
    if snapshots::read_record(root, &run_id).is_some() {
        return;
    }
    let before = snapshot_locked(root, folder).ok().map(|id| id.to_string());
    let _ = snapshots::write_record(
        root,
        &Record {
            run_id,
            account,
            conversation,
            folder: folder.to_string_lossy().into_owned(),
            before,
            after: None,
            started_at: now_ms(),
        },
    );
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

fn finish_record(root: &Path, run_id: &str) {
    let Some(mut record) = snapshots::read_record(root, run_id) else {
        return;
    };
    if record.before.is_none() || record.after.is_some() {
        return;
    }
    record.after = snapshot_locked(root, Path::new(&record.folder))
        .ok()
        .map(|id| id.to_string());
    let _ = snapshots::write_record(root, &record);
}

#[cfg(test)]
#[path = "turn_rewind_tests.rs"]
mod tests;
