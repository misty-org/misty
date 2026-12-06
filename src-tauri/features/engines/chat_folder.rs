use std::path::{Path, PathBuf};

use database::store::Store;
use rusqlite::params;
use tauri::State;

use super::commands::{blocking, person_window};
use super::store;
use crate::app::runtime::MistyRuntime;

const BRANCH: &str = "branch";
const NONE: &str = "none";
const NO_BRANCH: &str = "Pick a branch for this chat before it runs.";

fn data_dir(db: &Store) -> Option<PathBuf> {
    db.path().parent()?.parent().map(Path::to_path_buf)
}

fn old_scratch_root(db: &Store) -> Option<PathBuf> {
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
    [
        old_scratch_root(db),
        runs_root(db),
        super::thread_turns::root(db),
    ]
    .into_iter()
    .flatten()
    .any(|root| store::within(folder, &root) && !store::within(&root, folder))
}

fn make(folder: &Path) -> Result<(), String> {
    file_access::fs::create_dir_all(folder)
        .map_err(|error| format!("Misty couldn't make {}: {error}", folder.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = file_access::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

fn job_folder(db: &Store, run_id: &str) -> Result<PathBuf, String> {
    let root = runs_root(db).ok_or("Misty couldn't find its data folder.")?;
    let folder = root.join(folder_name(run_id)?);
    make(&folder)?;
    Ok(folder)
}

fn branch_folder(db: &Store, account: &str, conversation: &str) -> Option<Result<PathBuf, String>> {
    let found = crate::project_repo::branches::run_folder(db, account, conversation)?;
    if let Ok(folder) = &found {
        file_access::allow_linked_folder(folder);
    }
    Some(found)
}

fn last_branch_chat(db: &Store, account: &str, agent: &str) -> Option<String> {
    db.connect()
        .ok()?
        .query_row(
            "SELECT b.conversation FROM project_chat_branches b
             JOIN agent_chats c ON c.account = b.account AND c.kind = 'conversation' AND c.id = b.conversation
             WHERE b.account = ?1 AND json_extract(c.document, '$.agentId') = ?2
             ORDER BY c.updated_at DESC LIMIT 1",
            params![account, agent],
            |row| row.get(0),
        )
        .ok()
}

pub(crate) fn for_run(
    db: &Store,
    account: &str,
    conversation: &str,
    agent: &str,
    run_id: &str,
) -> Result<PathBuf, String> {
    if !conversation.is_empty() {
        return branch_folder(db, account, conversation).unwrap_or_else(|| Err(NO_BRANCH.into()));
    }
    if !agent.is_empty() {
        if let Some(Ok(folder)) = last_branch_chat(db, account, agent)
            .and_then(|chat| branch_folder(db, account, &chat))
        {
            return Ok(folder);
        }
    }
    job_folder(db, run_id)
}

pub(crate) fn run_branch_folder(db: &Store, account: &str, agent: &str, run_id: &str) -> Option<PathBuf> {
    if agent.is_empty() || run_id.is_empty() {
        return None;
    }
    let folder = super::runs::folder_of(run_id)?;
    let text = folder.to_string_lossy().into_owned();
    let known: bool = db
        .connect()
        .ok()?
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM project_chat_branches b
             JOIN agent_chats c ON c.account = b.account AND c.kind = 'conversation' AND c.id = b.conversation
             WHERE b.account = ?1 AND json_extract(c.document, '$.agentId') = ?2 AND b.folder = ?3)",
            params![account, agent, text],
            |row| row.get(0),
        )
        .ok()?;
    known
        .then_some(folder)
        .filter(|folder| file_access::fs::is_dir(folder))
}

pub(crate) fn current(db: &Store, account: &str, conversation: &str) -> Option<PathBuf> {
    let found = crate::project_repo::branches::chat_branch(db, account, conversation)?;
    Some(PathBuf::from(found.folder)).filter(|folder| file_access::fs::is_dir(folder))
}

pub(crate) fn share_branch(
    db: &Store,
    account: &str,
    conversation: &str,
    thread: &str,
) -> Result<bool, String> {
    folder_name(thread)?;
    let changed = db
        .connect()
        .map_err(|error| error.to_string())?
        .execute(
            "INSERT INTO project_chat_branches (account, conversation, project_id, branch, mode, folder)
             SELECT account, ?3, project_id, branch, mode, folder FROM project_chat_branches
             WHERE account = ?1 AND conversation = ?2
             ON CONFLICT(account, conversation) DO UPDATE SET project_id = excluded.project_id,
                 branch = excluded.branch, mode = excluded.mode, folder = excluded.folder",
            params![account, conversation, thread],
        )
        .map_err(|error| error.to_string())?;
    Ok(changed > 0)
}

pub(crate) fn end_run(db: &Store, run_id: &str) {
    let (Some(root), Ok(name)) = (runs_root(db), folder_name(run_id)) else {
        return;
    };
    let folder = root.join(name);
    if file_access::fs::is_dir(&folder) {
        let _ = file_access::fs::remove_dir_all(&folder);
    }
}

pub(crate) fn forget_chat(db: &Store, account: &str, conversation: &str) -> Result<(), String> {
    folder_name(conversation)?;
    store::forget_chat(db, account, conversation)?;
    super::thread_turns::forget(db, conversation);
    if let Some(old) = old_scratch_root(db).map(|root| root.join(conversation)) {
        if file_access::fs::is_dir(&old) {
            file_access::fs::remove_dir_all(&old).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

pub(super) async fn pick_folder_from(
    webview: &tauri::Webview,
    title: &str,
    start: Option<PathBuf>,
) -> Result<Option<PathBuf>, String> {
    crate::files::pick::pick_one(
        webview,
        crate::files::pick::Pick::folder(title).start(start),
    )
    .await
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
    account: String,
    conversation: String,
) -> Result<ChatFolder, String> {
    person_window(&webview)?;
    let db = state.environment.store();
    blocking(move || {
        Ok(match current(&db, &account, &conversation) {
            Some(folder) => ChatFolder {
                path: folder.to_string_lossy().into_owned(),
                kind: BRANCH.into(),
            },
            None => ChatFolder {
                path: String::new(),
                kind: NONE.into(),
            },
        })
    })
    .await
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

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScratchUsage {
    bytes: u64,
    folders: usize,
    left_behind: usize,
}

fn folder_bytes(folder: &Path) -> u64 {
    let mut total = 0;
    let mut pending = vec![folder.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = file_access::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            match file_access::fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_dir() => pending.push(path),
                Ok(meta) => total += meta.len(),
                Err(_) => {}
            }
        }
    }
    total
}

fn scratch_folders(db: &Store) -> Vec<(String, PathBuf)> {
    [old_scratch_root(db), super::thread_turns::root(db)]
        .into_iter()
        .flatten()
        .filter_map(|root| file_access::fs::read_dir(&root).ok())
        .flat_map(|entries| entries.flatten())
        .filter(|entry| file_access::fs::is_dir(entry.path()))
        .filter(|entry| folder_name(&entry.file_name().to_string_lossy()).is_ok())
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .collect()
}

#[tauri::command]
pub async fn chat_scratch_usage(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
) -> Result<ScratchUsage, String> {
    person_window(&webview)?;
    let db = state.environment.store();
    blocking(move || {
        let chats = store::all_chat_ids(&db)?;
        let folders = scratch_folders(&db);
        Ok(ScratchUsage {
            bytes: folders.iter().map(|(_, path)| folder_bytes(path)).sum(),
            left_behind: folders
                .iter()
                .filter(|(name, _)| !chats.contains(name))
                .count(),
            folders: folders.len(),
        })
    })
    .await
}

#[tauri::command]
pub async fn chat_scratch_clear(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
) -> Result<usize, String> {
    person_window(&webview)?;
    let db = state.environment.store();
    blocking(move || {
        let chats = store::all_chat_ids(&db)?;
        let mut cleared = 0;
        for (name, path) in scratch_folders(&db) {
            if !chats.contains(&name) && file_access::fs::remove_dir_all(&path).is_ok() {
                cleared += 1;
            }
        }
        Ok(cleared)
    })
    .await
}

#[cfg(test)]
#[path = "chat_folder_tests.rs"]
mod tests;
