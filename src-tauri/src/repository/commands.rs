use std::path::PathBuf;

use serde::Serialize;
use tauri::State;

use super::clones::{self, RepositoryClone};
use super::discover::{self, DiscoveredRepo};
use super::lock::{self, Requirements};
use super::{remote, worktree};
use crate::app::runtime::MistyRuntime;
use crate::files::pick::{pick_one, Pick};
use crate::project::person_window;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadWorktreeInfo {
    pub folder: String,
    pub base: String,
}

fn checked_account(account: &str) -> Result<&str, String> {
    let fine =
        !account.is_empty() && account.len() <= 256 && !account.chars().any(char::is_control);
    fine.then_some(account)
        .ok_or_else(|| "That account isn't signed in here.".to_string())
}

fn checked_thread(thread: &str) -> Result<&str, String> {
    let fine = !thread.is_empty()
        && thread.len() <= 128
        && thread
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    fine.then_some(thread)
        .ok_or_else(|| "That thread can't have a folder.".to_string())
}

pub(crate) fn protected(state: &MistyRuntime) -> Vec<PathBuf> {
    let db = state.environment.store();
    let mut folders = vec![state.environment.misty_dir()];
    if let Some(data) = db.path().parent().and_then(|parent| parent.parent()) {
        folders.push(data.to_path_buf());
    }
    folders
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn repository_requirements(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    url: String,
    check_remote: bool,
) -> Result<Requirements, String> {
    person_window(&webview)?;
    let account = checked_account(&account)?.to_owned();
    let (db, protected) = (state.environment.store(), protected(&state));
    blocking(move || {
        Ok(lock::requirements(
            &db,
            &account,
            &url,
            check_remote,
            &protected,
        ))
    })
    .await
}

#[tauri::command]
pub async fn repository_clones(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
) -> Result<Vec<RepositoryClone>, String> {
    person_window(&webview)?;
    let account = checked_account(&account)?.to_owned();
    let db = state.environment.store();
    blocking(move || clones::list(&db, &account)).await
}

#[tauri::command]
pub async fn repository_pick_clone(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    url: String,
) -> Result<Option<RepositoryClone>, String> {
    person_window(&webview)?;
    let account = checked_account(&account)?.to_owned();
    let url = remote::checked_url(&url)?;
    let name = remote::repository_name(&url).unwrap_or_else(|| "the repository".into());
    let Some(path) = pick_one(
        &webview,
        Pick::folder(&format!("Choose your copy of {name}")),
    )
    .await?
    else {
        return Ok(None);
    };
    let (db, protected) = (state.environment.store(), protected(&state));
    blocking(move || {
        let git = clones::require_git()?;
        clones::link(&db, &git, &account, &url, &path, &protected).map(Some)
    })
    .await
}

#[tauri::command]
pub async fn repository_clone(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    url: Option<String>,
    workbench: Option<super::project_checkout::Request>,
) -> Result<Option<RepositoryClone>, String> {
    person_window(&webview)?;
    let account = checked_account(&account)?.to_owned();
    if let Some(project) = workbench {
        if url.is_some() {
            return Err("Choose one repository.".into());
        }
        return super::project_checkout::pick(&webview, &state, account, project).await;
    }
    let url = url.ok_or("Choose a repository.")?;
    let url = remote::checked_url(&url)?;
    let name =
        remote::repository_name(&url).ok_or("Misty can't name a folder after that repository.")?;
    let Some(parent) = pick_one(
        &webview,
        Pick::folder(&format!("Choose where to put {name}")),
    )
    .await?
    else {
        return Ok(None);
    };
    let (db, protected) = (state.environment.store(), protected(&state));
    blocking(move || {
        let git = clones::require_git()?;
        clones::clone_into(&db, &git, &account, &url, &parent, &protected).map(Some)
    })
    .await
}

#[tauri::command]
pub async fn repository_forget_clone(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    url: String,
) -> Result<(), String> {
    person_window(&webview)?;
    let account = checked_account(&account)?.to_owned();
    let key = remote::remote_key(&remote::checked_url(&url)?)
        .ok_or("That isn't a repository address Misty can use.")?;
    let db = state.environment.store();
    blocking(move || clones::forget(&db, &account, &key)).await
}

#[tauri::command]
pub async fn repository_discover_repos(
    webview: tauri::Webview,
    root: String,
) -> Result<Vec<DiscoveredRepo>, String> {
    person_window(&webview)?;
    blocking(move || discover::discover_repos(std::path::Path::new(&root))).await
}

#[tauri::command]
pub async fn repository_thread_worktree(
    webview: tauri::Webview,
    state: State<'_, MistyRuntime>,
    account: String,
    thread: String,
    url: String,
    base: String,
) -> Result<ThreadWorktreeInfo, String> {
    person_window(&webview)?;
    let account = checked_account(&account)?.to_owned();
    let thread = checked_thread(&thread)?.to_owned();
    let (db, protected) = (state.environment.store(), protected(&state));
    blocking(move || {
        let git = clones::require_git()?;
        let made = worktree::ensure(&db, &git, &account, &thread, &url, &base, &protected)?;
        Ok(ThreadWorktreeInfo {
            folder: made.folder.to_string_lossy().into_owned(),
            base: made.base,
        })
    })
    .await
}
