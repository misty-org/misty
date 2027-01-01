pub(crate) use misty_agents::starts::chat_folder::*;
use std::path::{Path, PathBuf};

use misty_core::storage::store::Store;
use rusqlite::params;
use tauri::State;

use super::commands::{blocking, person_window};
use super::store;
use crate::app::runtime::MistyRuntime;

const CHAT: &str = "chat";

pub(crate) fn thread_folder(db: &Store, conversation: &str) -> Result<PathBuf, String> {
    folder_path(db, conversation)
}

pub(crate) fn outputs_of(folder: &Path) -> PathBuf {
    folder.join(OUTPUTS)
}

pub(crate) fn chat_of_folder(db: &Store, folder: &Path) -> Option<String> {
    let root = chats_root(db)?;
    let name = folder.strip_prefix(&root).ok()?;
    let mut parts = name.components();
    let first = parts.next()?.as_os_str().to_str()?.to_owned();
    (parts.next().is_none() && folder_name(&first).is_ok()).then_some(first)
}

fn job_folder(db: &Store, run_id: &str) -> Result<PathBuf, String> {
    let root = runs_root(db).ok_or("Misty couldn't find its data folder.")?;
    let folder = root.join(folder_name(run_id)?);
    make_working(&folder)?;
    Ok(folder)
}

fn last_chat_folder(db: &Store, account: &str, agent: &str) -> Option<PathBuf> {
    let connection = db.connect().ok()?;
    let mut statement = connection
        .prepare(
            "SELECT id FROM agent_chats
             WHERE account = ?1 AND kind = 'conversation' AND json_extract(document, '$.agentId') = ?2
             ORDER BY updated_at DESC LIMIT 20",
        )
        .ok()?;
    let chats: Vec<String> = statement
        .query_map(params![account, agent], |row| row.get(0))
        .ok()?
        .flatten()
        .collect();
    chats.iter().find_map(|chat| current(db, chat))
}

pub(crate) fn for_run(
    db: &Store,
    account: &str,
    conversation: &str,
    agent: &str,
    run_id: &str,
) -> Result<PathBuf, String> {
    if !conversation.is_empty() {
        return working_folder(db, conversation);
    }
    if !agent.is_empty() {
        if let Some(folder) = last_chat_folder(db, account, agent) {
            return Ok(folder);
        }
    }
    job_folder(db, run_id)
}

pub(crate) fn run_folder(db: &Store, run_id: &str) -> Option<PathBuf> {
    if run_id.is_empty() {
        return None;
    }
    super::runs::folder_of(run_id)
        .filter(|folder| is_scratch(db, folder))
        .filter(|folder| misty_core::files::fs::is_dir(folder))
}

pub(crate) fn current(db: &Store, conversation: &str) -> Option<PathBuf> {
    folder_path(db, conversation)
        .ok()
        .filter(|folder| misty_core::files::fs::is_dir(folder))
}

pub(crate) fn end_run(db: &Store, run_id: &str) {
    let (Some(root), Ok(name)) = (runs_root(db), folder_name(run_id)) else {
        return;
    };
    let folder = root.join(name);
    if misty_core::files::fs::is_dir(&folder) {
        let _ = misty_core::files::fs::remove_dir_all(&folder);
    }
}

pub(crate) fn forget_chat(db: &Store, account: &str, conversation: &str) -> Result<(), String> {
    folder_name(conversation)?;
    store::forget_chat(db, account, conversation)?;
    crate::artifacts::outputs::forget_chat(db, account, conversation)?;
    super::thread_turns::forget(db, conversation);
    if side_parent(db, conversation).is_some() {
        return db
            .connect()
            .map_err(|error| error.to_string())?
            .execute(
                "DELETE FROM chat_side_chats WHERE thread = ?1",
                params![conversation],
            )
            .map(drop)
            .map_err(|error| error.to_string());
    }
    if let Ok(connection) = db.connect() {
        let _ = connection.execute(
            "DELETE FROM chat_side_chats WHERE parent = ?1",
            params![conversation],
        );
    }
    let folder = folder_path(db, conversation)?;
    crate::repository::worktree::forget_thread(db, account, conversation)?;
    if misty_core::files::fs::is_dir(&folder) {
        misty_core::files::fs::remove_dir_all(&folder).map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatFolder {
    path: String,
    kind: String,
}

#[tauri::command]
pub async fn chat_folder(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    conversation: String,
) -> Result<ChatFolder, String> {
    person_window(&webview)?;
    let db = state.environment.store();
    blocking(move || {
        let folder = working_folder(&db, &conversation)?;
        Ok(ChatFolder {
            path: folder.to_string_lossy().into_owned(),
            kind: CHAT.into(),
        })
    })
    .await
}

#[tauri::command]
pub async fn chat_folder_show(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    conversation: String,
    account: Option<String>,
) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    person_window(&webview)?;
    let db = state.environment.store();
    let folder = blocking(move || {
        if conversation.starts_with("worker_") {
            return crate::repository::worker_checkout::existing(
                &db,
                account.as_deref().ok_or("Select the original account.")?,
                &conversation,
            );
        }
        working_folder(&db, &conversation)
    })
    .await?;
    app.opener()
        .reveal_item_in_dir(folder)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "chat_folder_tests.rs"]
mod tests;
