use misty_core::protocol::{ClientMessage, GitInfo, Reply, WorktreeInfo, WorktreeRequest};

use super::commands::{ask_git, linked, person_window};

#[tauri::command]
pub async fn host_worktree_list(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    account: String,
    repo: String,
) -> Result<Vec<WorktreeInfo>, String> {
    person_window(&webview)?;
    let repo = linked(&app, &account, &repo).await?;
    match ask_git(ClientMessage::Worktree(WorktreeRequest::List { repo })).await? {
        Reply::Worktrees(list) => Ok(list),
        _ => Err("Misty's agents host didn't list the worktrees.".into()),
    }
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn host_worktree_add(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    account: String,
    repo: String,
    path: String,
    branch: Option<String>,
    new_branch: bool,
    base: Option<String>,
) -> Result<WorktreeInfo, String> {
    person_window(&webview)?;
    let repo = linked(&app, &account, &repo).await?;
    let path = linked(&app, &account, &path).await?;
    match ask_git(ClientMessage::Worktree(WorktreeRequest::Add {
        repo,
        branch,
        new_branch,
        base,
        path: Some(path),
    }))
    .await?
    {
        Reply::Worktree(info) => Ok(info),
        _ => Err("Misty's agents host didn't add the worktree.".into()),
    }
}

#[tauri::command]
pub async fn host_worktree_remove(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    account: String,
    path: String,
    force: Option<bool>,
) -> Result<(), String> {
    person_window(&webview)?;
    let path = linked(&app, &account, &path).await?;
    match ask_git(ClientMessage::Worktree(WorktreeRequest::Remove {
        path,
        force: force.unwrap_or(false),
    }))
    .await?
    {
        Reply::Done => Ok(()),
        _ => Err("Misty's agents host didn't remove the worktree.".into()),
    }
}

#[tauri::command]
pub async fn host_git_info(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    account: String,
    path: String,
) -> Result<Option<GitInfo>, String> {
    person_window(&webview)?;
    let path = linked(&app, &account, &path).await?;
    match ask_git(ClientMessage::GitInfo { path }).await? {
        Reply::Git(info) => Ok(info),
        _ => Err("Misty's agents host didn't read the folder's Git.".into()),
    }
}
