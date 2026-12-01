use std::path::{Path, PathBuf};

use database::store::Store;
use tauri::{AppHandle, Manager, State};

use super::commands::{blocking, person_window};
use super::store;
use crate::agents::shared_folders::check_root;
use crate::app::runtime::MistyRuntime;

#[path = "chat_folder_retire.rs"]
mod retire;
pub(crate) use retire::retire_agent_folders;

pub(super) const PROJECT: &str = "project";
pub(crate) const SCRATCH: &str = "scratch";
const REPO: &str = "repo";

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

pub(crate) fn scratch_for(db: &Store, conversation: &str) -> Result<PathBuf, String> {
    super::thread_turns::work_folder(db, conversation)
}

pub(crate) fn is_scratch(db: &Store, folder: &Path) -> bool {
    [
        old_scratch_root(db),
        runs_root(db),
        super::thread_turns::root(db),
        super::project_clones::worktree_root(db),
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

fn usable_project(db: &Store, account: &str, folder: &Path) -> bool {
    !is_scratch(db, folder)
        && store::is_linked(db, account, folder).unwrap_or(false)
        && file_access::fs::is_dir(folder)
}

pub(crate) fn for_run(
    db: &Store,
    account: &str,
    conversation: &str,
    run_id: &str,
    named: &str,
) -> Result<PathBuf, String> {
    let named_path = Path::new(named);
    if !conversation.is_empty()
        && super::project_clones::chat_project(db, account, conversation).is_some()
    {
        return Err("This thread's Project has no worktree yet.".into());
    }
    if !named.is_empty() && super::multirun::is_worktree(db, account, named_path) {
        return Ok(named_path.to_path_buf());
    }
    if conversation.is_empty() {
        let root = runs_root(db).ok_or("Misty couldn't find its data folder.")?;
        let folder = root.join(folder_name(run_id)?);
        make(&folder)?;
        return Ok(folder);
    }
    let saved = store::chat_folder(db, account, conversation);
    if let Some((path, kind)) = &saved {
        let path = PathBuf::from(path);
        if kind == PROJECT && usable_project(db, account, &path) {
            let _ = store::add_project(db, account, &path.to_string_lossy());
            return Ok(path);
        }
    }
    let saved_project = saved.as_ref().is_some_and(|(_, kind)| kind == PROJECT);
    if !named.is_empty() && !saved_project && usable_project(db, account, named_path) {
        store::set_chat_folder(db, account, conversation, named, PROJECT)?;
        let _ = store::add_project(db, account, named);
        return Ok(named_path.to_path_buf());
    }
    let scratch = scratch_for(db, conversation)?;
    make(&scratch)?;
    if saved.is_none() {
        store::set_chat_folder(
            db,
            account,
            conversation,
            &scratch.to_string_lossy(),
            SCRATCH,
        )?;
    }
    Ok(scratch)
}

fn project_worktree(db: &Store, account: &str, conversation: &str) -> Option<PathBuf> {
    super::project_clones::thread_folder(db, account, conversation)
}

pub(crate) fn current(db: &Store, account: &str, conversation: &str) -> Option<PathBuf> {
    if super::project_clones::chat_project(db, account, conversation).is_some() {
        return project_worktree(db, account, conversation)
            .filter(|folder| file_access::fs::is_dir(folder));
    }
    if let Some(lane) = super::multirun::lane_folder(db, account, conversation) {
        return Some(lane);
    }
    if let Some((path, kind)) = store::chat_folder(db, account, conversation) {
        let path = PathBuf::from(path);
        if kind == PROJECT && usable_project(db, account, &path) {
            return Some(path);
        }
    }
    scratch_for(db, conversation)
        .ok()
        .filter(|folder| file_access::fs::is_dir(folder))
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
    if super::project_clones::chat_project(db, account, conversation).is_some() {
        let (db, account, conversation) = (db.clone(), account.to_owned(), conversation.to_owned());
        tauri::async_runtime::spawn(async move {
            super::project_clones::forget_thread(&db, &account, &conversation).await;
        });
    }
    super::thread_turns::forget(db, conversation);
    if let Some(old) = old_scratch_root(db).map(|root| root.join(conversation)) {
        if file_access::fs::is_dir(&old) {
            file_access::fs::remove_dir_all(&old).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

async fn pick_folder(webview: &tauri::Webview, title: &str) -> Result<Option<PathBuf>, String> {
    pick_folder_from(webview, title, dirs::document_dir()).await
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

pub(super) async fn adopt(
    app: &AppHandle,
    db: &Store,
    account: &str,
    path: PathBuf,
) -> Result<PathBuf, String> {
    let protected = [app.state::<MistyRuntime>().environment.misty_dir()];
    let home = dirs::home_dir();
    check_root(&path, &protected, home.as_deref())?;
    file_access::allow_linked_folder(&path);
    let real = file_access::fs::canonicalize(&path).map_err(|error| error.to_string())?;
    if real != path {
        file_access::revoke_linked_folder(&path);
        check_root(&real, &protected, home.as_deref())?;
        file_access::allow_linked_folder(&real);
    }
    let (db, account, text) = (
        db.clone(),
        account.to_string(),
        real.to_string_lossy().into_owned(),
    );
    let kept = text.clone();
    blocking(move || store::add_project(&db, &account, &kept)).await?;
    super::folder_linked(&text);
    Ok(real)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatFolder {
    path: String,
    kind: String,
    project: Option<super::project_clones::ChatProject>,
}

fn repo_folder(db: &Store, account: &str, conversation: &str) -> Option<ChatFolder> {
    let project = super::project_clones::chat_project(db, account, conversation)?;
    let path = project_worktree(db, account, conversation)
        .filter(|folder| file_access::fs::is_dir(folder))
        .map(|folder| folder.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some(ChatFolder {
        path,
        kind: REPO.into(),
        project: Some(project),
    })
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
        if let Some(repo) = repo_folder(&db, &account, &conversation) {
            return Ok(repo);
        }
        if let Some(lane) = super::multirun::lane_folder(&db, &account, &conversation) {
            return Ok(ChatFolder {
                path: lane.to_string_lossy().into_owned(),
                kind: PROJECT.into(),
                project: None,
            });
        }
        if let Some((path, kind)) = store::chat_folder(&db, &account, &conversation) {
            if kind == PROJECT && usable_project(&db, &account, Path::new(&path)) {
                return Ok(ChatFolder {
                    path,
                    kind,
                    project: None,
                });
            }
        }
        Ok(waiting_folder(&db, &conversation))
    })
    .await
}

fn waiting_folder(db: &Store, conversation: &str) -> ChatFolder {
    let path = scratch_for(db, conversation)
        .ok()
        .filter(|scratch| file_access::fs::is_dir(scratch))
        .map(|scratch| scratch.to_string_lossy().into_owned())
        .unwrap_or_default();
    ChatFolder {
        path,
        kind: SCRATCH.into(),
        project: None,
    }
}

#[tauri::command]
pub async fn chat_folder_project(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation: String,
    space_id: String,
    project_id: String,
    repo: String,
    project_key: Option<String>,
    project_name: Option<String>,
    task: Option<String>,
) -> Result<ChatFolder, String> {
    person_window(&webview)?;
    folder_name(&conversation)?;
    super::project_clones::safe_id(&project_id)?;
    if !repo.trim().is_empty() {
        super::project_clones::repo_name(&repo)?;
    }
    if space_id.trim().is_empty() || space_id.len() > 128 {
        return Err("That Project isn't in a Space Misty knows.".into());
    }
    let short = |value: Option<String>, most: usize| {
        let value = value.unwrap_or_default().trim().to_owned();
        if value.chars().count() > most || value.chars().any(char::is_control) {
            Err("That Project's details can't be kept.".to_string())
        } else {
            Ok(value)
        }
    };
    let key = short(project_key, 16)?;
    let name = short(project_name, 80)?;
    let task = short(task, 32)?;
    let db = state.environment.store();
    blocking(move || {
        store::drop_chat_folder(&db, &account, &conversation, PROJECT)?;
        super::project_clones::set_chat_project(
            &db,
            &account,
            &conversation,
            &super::project_clones::ChatProject {
                space_id,
                project_id,
                repo: repo.trim().to_owned(),
                key,
                name,
                task,
            },
        )?;
        repo_folder(&db, &account, &conversation)
            .ok_or_else(|| "Misty couldn't keep this chat's Project.".to_string())
    })
    .await
}

#[tauri::command]
pub async fn chat_folder_choose(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation: Option<String>,
) -> Result<Option<String>, String> {
    person_window(&webview)?;
    let Some(path) = pick_folder(&webview, "Choose a project folder").await? else {
        return Ok(None);
    };
    let db = state.environment.store();
    let real = adopt(&app, &db, &account, path).await?;
    let text = real.to_string_lossy().into_owned();
    if let Some(conversation) = conversation.filter(|id| !id.is_empty()) {
        folder_name(&conversation)?;
        let kept = text.clone();
        blocking(move || {
            super::project_clones::drop_chat_project(&db, &account, &conversation)?;
            store::set_chat_folder(&db, &account, &conversation, &kept, PROJECT)
        })
        .await?;
    }
    Ok(Some(text))
}

#[tauri::command]
pub async fn chat_folder_use(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation: String,
    path: String,
) -> Result<(), String> {
    person_window(&webview)?;
    folder_name(&conversation)?;
    let db = state.environment.store();
    blocking(move || {
        if !usable_project(&db, &account, Path::new(&path)) {
            return Err("That folder isn't one of your projects on this computer.".to_string());
        }
        store::add_project(&db, &account, &path)?;
        super::project_clones::drop_chat_project(&db, &account, &conversation)?;
        store::set_chat_folder(&db, &account, &conversation, &path, PROJECT)
    })
    .await
}

#[tauri::command]
pub async fn chat_folder_scratch(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    conversation: String,
) -> Result<ChatFolder, String> {
    person_window(&webview)?;
    folder_name(&conversation)?;
    let db = state.environment.store();
    blocking(move || {
        store::drop_chat_folder(&db, &account, &conversation, PROJECT)?;
        super::project_clones::drop_chat_project(&db, &account, &conversation)?;
        Ok(waiting_folder(&db, &conversation))
    })
    .await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    path: String,
    last_used_at: i64,
}

#[tauri::command]
pub async fn project_folder_list(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
) -> Result<Vec<Project>, String> {
    person_window(&webview)?;
    let db = state.environment.store();
    blocking(move || {
        Ok(store::projects(&db, &account)?
            .into_iter()
            .filter(|(path, _)| file_access::fs::is_dir(Path::new(path)))
            .map(|(path, last_used_at)| Project { path, last_used_at })
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn project_folder_forget(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    path: String,
) -> Result<(), String> {
    person_window(&webview)?;
    let db = state.environment.store();
    let gone = path.clone();
    let still = blocking(move || store::remove_project(&db, &account, &gone)).await?;
    if !still {
        file_access::revoke_linked_folder(Path::new(&path));
    }
    Ok(())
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
