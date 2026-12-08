use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use protocol::{
    ClientMessage, GitInfo, HostError, HostSettingsPatch, RemoteAuditEntry, Reply, ThreadRef,
    WorktreeInfo, WorktreeRequest,
};

use super::{current, failed};

fn person_window(webview: &tauri::Webview) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only Misty's own window can reach its agents host.".into())
    }
}

fn place(space_id: String, channel_id: String, thread_id: String) -> Result<ThreadRef, String> {
    let fine = |id: &str| !id.is_empty() && id.len() <= 128;
    if !(fine(&space_id) && fine(&channel_id) && fine(&thread_id)) {
        return Err("That isn't a thread.".into());
    }
    Ok(ThreadRef {
        space: space_id,
        channel: channel_id,
        thread: thread_id,
    })
}

fn held() -> std::sync::MutexGuard<'static, HashSet<String>> {
    static HELD: std::sync::LazyLock<Mutex<HashSet<String>>> =
        std::sync::LazyLock::new(Mutex::default);
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn held_threads() -> Vec<String> {
    held().iter().cloned().collect()
}

async fn ask(body: ClientMessage) -> Result<Reply, String> {
    current()?.request(body).await.map_err(failed)
}

#[tauri::command]
pub async fn host_realtime_connection(webview: tauri::Webview) -> Result<Option<String>, String> {
    person_window(&webview)?;
    match ask(ClientMessage::RealtimeConnectionId).await? {
        Reply::ConnectionId(id) => Ok(id),
        _ => Ok(None),
    }
}

#[tauri::command]
pub async fn host_lease_hold(
    webview: tauri::Webview,
    space_id: String,
    channel_id: String,
    thread_id: String,
    run_id: String,
) -> Result<(), String> {
    person_window(&webview)?;
    let thread = place(space_id, channel_id, thread_id)?;
    held().insert(thread.thread.clone());
    let asked = ask(ClientMessage::LeaseHold {
        thread: thread.clone(),
        run_id,
    })
    .await
    .map(|_| ());
    if asked.is_err() {
        held().remove(&thread.thread);
    }
    asked
}

#[tauri::command]
pub async fn host_lease_release(
    webview: tauri::Webview,
    space_id: String,
    channel_id: String,
    thread_id: String,
) -> Result<(), String> {
    person_window(&webview)?;
    let thread = place(space_id, channel_id, thread_id)?;
    held().remove(&thread.thread);
    let released = ask(ClientMessage::LeaseRelease { thread })
        .await
        .map(|_| ());
    if held().is_empty() {
        super::try_hand_off_later();
    }
    released
}

#[derive(serde::Serialize)]
pub struct HostGoing {
    runs: u32,
    turns: u32,
    terminals: u32,
    unsure: bool,
}

#[tauri::command]
pub async fn host_going(webview: tauri::Webview) -> Result<HostGoing, String> {
    person_window(&webview)?;
    let going = tauri::async_runtime::spawn_blocking(super::going)
        .await
        .map_err(|error| error.to_string())?;
    Ok(HostGoing {
        runs: going.runs,
        turns: going.turns,
        terminals: going.terminals,
        unsure: going.unsure,
    })
}

#[tauri::command]
pub async fn host_realtime_send(webview: tauri::Webview, text: String) -> Result<(), String> {
    person_window(&webview)?;
    ask(ClientMessage::RealtimeSend { text }).await.map(|_| ())
}

#[tauri::command]
pub async fn host_turn_store(
    webview: tauri::Webview,
    space_id: String,
    channel_id: String,
    thread_id: String,
    turn_id: Option<String>,
    body_json: String,
) -> Result<String, String> {
    person_window(&webview)?;
    let thread = place(space_id, channel_id, thread_id)?;
    match ask(ClientMessage::TurnStore {
        thread,
        turn_id,
        body_json,
    })
    .await?
    {
        Reply::Json(json) => Ok(json),
        _ => Err("Host did not return stored turn JSON.".into()),
    }
}

#[tauri::command]
pub async fn host_alerts(
    webview: tauri::Webview,
    sounds: bool,
    notices: bool,
) -> Result<(), String> {
    person_window(&webview)?;
    ask(ClientMessage::Settings(HostSettingsPatch {
        sounds: Some(sounds),
        notices: Some(notices),
        ..HostSettingsPatch::default()
    }))
    .await
    .map(|_| ())
}

#[tauri::command]
pub async fn host_remote_control_set(
    webview: tauri::Webview,
    enabled: bool,
) -> Result<(), String> {
    person_window(&webview)?;
    ask(ClientMessage::Settings(HostSettingsPatch {
        remote_control: Some(enabled),
        ..HostSettingsPatch::default()
    }))
    .await
    .map(|_| ())
}

#[tauri::command]
pub async fn host_remote_control_audit(
    webview: tauri::Webview,
    limit: Option<u32>,
) -> Result<Vec<RemoteAuditEntry>, String> {
    person_window(&webview)?;
    match ask(ClientMessage::RemoteControlAudit {
        limit: limit.unwrap_or(100),
    })
    .await?
    {
        Reply::RemoteControlAudit(entries) => Ok(entries),
        _ => Ok(Vec::new()),
    }
}

#[tauri::command]
pub async fn host_remote_control_trust(
    webview: tauri::Webview,
    device_id: String,
    jkt: String,
) -> Result<(), String> {
    person_window(&webview)?;
    ask(ClientMessage::RemoteControlTrust { device_id, jkt })
        .await
        .map(|_| ())
}

async fn linked(app: &tauri::AppHandle, account: &str, path: &str) -> Result<PathBuf, String> {
    crate::project::linked_path(app, account, path).await
}

fn host_said(error: HostError) -> String {
    match error {
        HostError::NotFound(why) | HostError::Denied(why) | HostError::Failed(why) => why,
        other => failed(other),
    }
}

async fn ask_git(body: ClientMessage) -> Result<Reply, String> {
    current()?.request(body).await.map_err(host_said)
}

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
    force: bool,
) -> Result<(), String> {
    person_window(&webview)?;
    let path = linked(&app, &account, &path).await?;
    ask_git(ClientMessage::Worktree(WorktreeRequest::Remove {
        path,
        force,
    }))
    .await
    .map(|_| ())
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
