//! Commands for one commit from the history. The project crate does the work.

use std::path::Path;

use misty_core::project::git_commit_actions::{
    commit_state, execute, Change, CommitState, Outcome, DIRTY, INVALID,
};
use tauri::Manager;

use crate::project::{files::workspace_save, workspace_folder};

fn authorize(
    db: &misty_core::storage::store::Store,
    label: &str,
    owner: &str,
    path: &Path,
) -> Result<(), String> {
    let connection = db.connect().map_err(|_| INVALID)?;
    if crate::agents::run_control::windows::account_of_window(label).as_deref() != Some(owner)
        || !crate::engines::store::in_linked_project(
            &connection,
            owner,
            crate::project::workspace_spelling(path),
        )?
    {
        return Err(INVALID.into());
    }
    Ok(())
}

#[tauri::command]
pub async fn repo_git_commit_state<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    folder: String,
) -> Result<CommitState, String> {
    let root = workspace_folder(&webview, &account, &folder).await?;
    let dir = root.clone();
    let owner = account.clone();
    let label = webview.label().to_owned();
    let db = webview
        .app_handle()
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    let result = tokio::task::spawn_blocking(move || {
        commit_state(&dir, |path| authorize(&db, &label, &owner, path))
    })
    .await
    .map_err(|_| INVALID)??;
    if workspace_folder(&webview, &account, &folder).await? != root {
        return Err(INVALID.into());
    }
    Ok(result)
}

#[tauri::command]
pub async fn repo_git_commit_action<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    folder: String,
    expected: CommitState,
    change: Change,
) -> Result<Outcome, String> {
    let root = workspace_folder(&webview, &account, &folder).await?;
    let owner = account.clone();
    let label = webview.label().to_owned();
    let db = webview
        .app_handle()
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    let dir = root.clone();
    let result = tokio::task::spawn_blocking(move || {
        execute(&dir, expected, change, |path| {
            authorize(&db, &label, &owner, path)?;
            if workspace_save::dirty_count(None) > 0 {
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
