use std::path::{Path, PathBuf};

use storage::store::Store;
use rusqlite::params;
use tauri::State;

use super::commands::{blocking, person_window};
use super::store;
use crate::app::runtime::MistyRuntime;

const CHAT: &str = "chat";
pub(crate) const OUTPUTS: &str = "outputs";

fn data_dir(db: &Store) -> Option<PathBuf> {
    db.path().parent()?.parent().map(Path::to_path_buf)
}

fn chats_root(db: &Store) -> Option<PathBuf> {
    data_dir(db).map(|data| data.join("chats"))
}

fn runs_root(db: &Store) -> Option<PathBuf> {
    data_dir(db).map(|data| data.join("runs"))
}

pub(super) fn folder_name(id: &str) -> Result<&str, String> {
    let fine = !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    fine.then_some(id)
        .ok_or_else(|| "That chat can't have a folder.".to_string())
}

pub(crate) fn is_scratch(db: &Store, folder: &Path) -> bool {
    [chats_root(db), runs_root(db), super::thread_turns::root(db)]
        .into_iter()
        .flatten()
        .any(|root| store::within(folder, &root) && !store::within(&root, folder))
}

fn make(folder: &Path) -> Result<(), String> {
    ::files::fs::create_dir_all(folder)
        .map_err(|error| format!("Misty couldn't make {}: {error}", folder.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = ::files::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

fn make_working(folder: &Path) -> Result<(), String> {
    make(folder)?;
    ::files::fs::create_dir_all(folder.join(OUTPUTS)).map_err(|error| {
        format!(
            "Misty couldn't make {}: {error}",
            folder.join(OUTPUTS).display()
        )
    })
}

pub(crate) fn side_parent(db: &Store, conversation: &str) -> Option<String> {
    db.connect()
        .ok()?
        .query_row(
            "SELECT parent FROM chat_side_chats WHERE thread = ?1",
            params![conversation],
            |row| row.get::<_, String>(0),
        )
        .ok()
        .filter(|parent| folder_name(parent).is_ok())
}

fn folder_path(db: &Store, conversation: &str) -> Result<PathBuf, String> {
    let root = chats_root(db).ok_or("Misty couldn't find its data folder.")?;
    let name = folder_name(conversation)?;
    Ok(match side_parent(db, name) {
        Some(parent) => root.join(parent),
        None => root.join(name),
    })
}

pub(crate) fn thread_folder(db: &Store, conversation: &str) -> Result<PathBuf, String> {
    folder_path(db, conversation)
}

pub(crate) fn outputs_of(folder: &Path) -> PathBuf {
    folder.join(OUTPUTS)
}

pub(crate) fn working_folder(db: &Store, conversation: &str) -> Result<PathBuf, String> {
    let folder = folder_path(db, conversation)?;
    make_working(&folder)?;
    Ok(folder)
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
        .filter(|folder| ::files::fs::is_dir(folder))
}

pub(crate) fn current(db: &Store, conversation: &str) -> Option<PathBuf> {
    folder_path(db, conversation)
        .ok()
        .filter(|folder| ::files::fs::is_dir(folder))
}

pub(crate) fn project_of(db: &Store, account: &str, conversation: &str) -> Option<String> {
    db.connect()
        .ok()?
        .query_row(
            "SELECT json_extract(a.document, '$.project_id') FROM agent_chats c
             JOIN agent_chats a ON a.account = c.account AND a.kind = 'agent'
                 AND a.id = json_extract(c.document, '$.agentId')
             WHERE c.account = ?1 AND c.kind = 'conversation' AND c.id = ?2",
            params![account, conversation],
            |row| row.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten()
        .filter(|project| !project.is_empty())
}

pub(crate) fn start_thread(
    db: &Store,
    account: &str,
    conversation: &str,
    thread: &str,
) -> Result<PathBuf, String> {
    let into = folder_path(db, thread)?;
    if ::files::fs::is_dir(&into) {
        return Ok(into);
    }
    if let Some(from) = current(db, conversation) {
        let staged = into.with_file_name(format!(
            "{}.copying",
            into.file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(thread)
        ));
        if ::files::fs::is_dir(&staged) {
            ::files::fs::remove_dir_all(&staged).map_err(|error| error.to_string())?;
        }
        let copied = ::files::fs::copy_tree(&from, &staged)
            .and_then(|()| ::files::fs::rename(&staged, &into));
        if let Err(error) = copied {
            let _ = ::files::fs::remove_dir_all(&staged);
            return Err(format!(
                "Misty couldn't copy the chat's folder for its thread ({error})."
            ));
        }
        crate::artifacts::outputs::copy_links(db, account, conversation, thread)?;
    }
    make_working(&into)?;
    Ok(into)
}

pub(crate) fn end_run(db: &Store, run_id: &str) {
    let (Some(root), Ok(name)) = (runs_root(db), folder_name(run_id)) else {
        return;
    };
    let folder = root.join(name);
    if ::files::fs::is_dir(&folder) {
        let _ = ::files::fs::remove_dir_all(&folder);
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
    #[cfg(desktop)]
    crate::repository::worktree::forget_thread(db, account, conversation)?;
    if ::files::fs::is_dir(&folder) {
        ::files::fs::remove_dir_all(&folder).map_err(|error| error.to_string())?;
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
) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    person_window(&webview)?;
    let db = state.environment.store();
    let folder = blocking(move || working_folder(&db, &conversation)).await?;
    app.opener()
        .reveal_item_in_dir(folder)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn chat_folder_forget(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation: String,
) -> Result<(), String> {
    person_window(&webview)?;
    let db = state.environment.store();
    blocking(move || forget_chat(&db, &account, &conversation)).await
}

#[cfg(test)]
#[path = "chat_folder_tests.rs"]
mod tests;
