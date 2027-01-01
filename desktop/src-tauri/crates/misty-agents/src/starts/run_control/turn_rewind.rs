use super::tool_policy::RunFacts;
use misty_core::clock::now_ms;
use misty_core::project::run_snapshots::{self as snapshots, begin_record};
use misty_core::storage::store::Store;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub fn root(db: &Store) -> Option<PathBuf> {
    crate::starts::chat_folder::data_dir(db).map(|data| data.join(snapshots::STORE))
}

pub fn snapshot_of(db: &Store, folder: &Path) -> Result<(PathBuf, git2::Oid), String> {
    let root = root(db).ok_or("Misty isn't ready yet.")?;
    let id = snapshots::take(&root, folder)?;
    Ok((root, id))
}

pub async fn folder_of(db: &Store, body: &Value) -> Option<PathBuf> {
    if !crate::starts::runs::wants(body) {
        return None;
    }
    let conversation = body["conversation_id"].as_str().unwrap_or("").to_owned();
    let account = body["account"].as_str().unwrap_or("").to_owned();
    let requested_ws = body["workspace_folder"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let db = db.clone();
    let folder = tokio::task::spawn_blocking(move || {
        if let Some(ws) = requested_ws {
            let asked = PathBuf::from(&ws);
            if asked.is_absolute() && !account.is_empty() {
                if let Ok(canonical) = misty_core::files::fs::canonicalize(&asked) {
                    if misty_core::files::fs::is_dir(&canonical) {
                        if let Ok(conn) = db.connect() {
                            if crate::starts::store::in_linked_project(&conn, &account, &canonical)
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
        crate::starts::chat_folder::working_folder(&db, &conversation).ok()
    })
    .await
    .ok()
    .flatten()?;
    misty_core::files::fs::is_dir(&folder).then_some(folder)
}

/// Keeps what is in a run's folder before the run touches it. Says which folder that was, and what it is kept as.
pub async fn before_run(db: &Store, run_id: &str, body: &Value) -> Option<(PathBuf, String)> {
    let facts = RunFacts::of_request(run_id, body);
    let conversation = body["conversation_id"].as_str().unwrap_or("").to_owned();
    if facts.planning || conversation.is_empty() {
        return None;
    }
    let root = root(db)?;
    let folder = folder_of(db, body).await?;
    let run_id = run_id.to_owned();
    tokio::task::spawn_blocking(move || {
        let now = now_ms();
        begin_record(&root, run_id.clone(), facts.account, conversation, &folder);
        // A run that had to wait again was kept earlier, and others may have worked in the folder since.
        let kept = snapshots::read_record(&root, &run_id).filter(|kept| kept.started_at >= now)?;
        Some((PathBuf::from(kept.folder), kept.before?))
    })
    .await
    .ok()
    .flatten()
}
