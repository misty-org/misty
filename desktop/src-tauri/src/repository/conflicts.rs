//! Commands for unmerged files. The project crate does the work, for the owner's other computers too.

use misty_core::project::git_conflicts::{inspect, resolve, Conflict, Resolution, DIRTY, INVALID};

use crate::project::{files::workspace_save, workspace_folder};

#[tauri::command]
pub async fn repo_git_conflict<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    folder: String,
    path: String,
) -> Result<Conflict, String> {
    let root = workspace_folder(&webview, &account, &folder).await?;
    let target = root.clone();
    let read = tokio::task::spawn_blocking(move || inspect(&target, &path))
        .await
        .map_err(|_| INVALID)?;
    if workspace_folder(&webview, &account, &folder).await? != root {
        return Err(INVALID.into());
    }
    read
}

#[tauri::command]
pub async fn repo_git_resolve_conflict<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    folder: String,
    path: String,
    expected: String,
    resolution: Resolution,
) -> Result<Option<Conflict>, String> {
    use tauri::Manager;
    let root = workspace_folder(&webview, &account, &folder).await?;
    let label = webview.label().to_owned();
    let db = webview
        .app_handle()
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    let target = root.clone();
    let owner = account.clone();
    let result = tokio::task::spawn_blocking(move || {
        resolve(&target, &path, &expected, resolution, || {
            if crate::agents::run_control::windows::account_of_window(&label).as_deref()
                != Some(owner.as_str())
                || target.canonicalize().ok().as_ref() != Some(&target)
                || !crate::engines::store::in_linked_project(
                    &db.connect().map_err(|_| INVALID)?,
                    &owner,
                    &target,
                )?
            {
                return Err(INVALID.into());
            }
            if workspace_save::dirty_count(None) > workspace_save::dirty_count(Some(&label)) {
                return Err(DIRTY.into());
            }
            Ok(())
        })
    })
    .await
    .map_err(|_| INVALID)?;
    if workspace_folder(&webview, &account, &folder).await? != root {
        return Err(INVALID.into());
    }
    result
}
