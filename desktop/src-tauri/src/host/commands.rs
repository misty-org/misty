use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use protocol::{
    remote::{Remote, RemoteHost, Remotes},
    AgentState, AppSide, ClientMessage, GitInfo, HostError, HostEvent, HostSettingsPatch, Refusal,
    RemoteAuditEntry, Reply, WorktreeInfo, WorktreeRequest,
};
use tauri::Emitter as _;

use super::{current, failed};

pub(super) fn person_window(webview: &tauri::Webview) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only Misty's own window can reach its agents host.".into())
    }
}

async fn ask(body: ClientMessage) -> Result<Reply, String> {
    current()?.request(body).await.map_err(failed)
}

#[derive(serde::Serialize)]
pub struct HostGoing {
    runs: u32,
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
        terminals: going.terminals,
        unsure: going.unsure,
    })
}

#[tauri::command]
pub async fn host_alerts(
    webview: tauri::Webview,
    sounds: bool,
    notices: bool,
    agent_finished: bool,
    agent_needs_input: bool,
) -> Result<(), String> {
    person_window(&webview)?;
    ask(ClientMessage::Settings(HostSettingsPatch {
        sounds: Some(sounds),
        notices: Some(notices),
        agent_finished: Some(agent_finished),
        agent_needs_input: Some(agent_needs_input),
        ..HostSettingsPatch::default()
    }))
    .await
    .map(|_| ())
}

#[tauri::command]
pub async fn host_remote_control_get(webview: tauri::Webview) -> Result<bool, String> {
    person_window(&webview)?;
    match ask(ClientMessage::RemoteControlGet).await? {
        Reply::RemoteControl(enabled) => Ok(enabled),
        _ => Err("This device couldn't report its remote control setting.".into()),
    }
}

#[tauri::command]
pub async fn host_providers_probe(
    webview: tauri::Webview,
    refresh: Option<bool>,
) -> Result<Vec<protocol::HostProviderStatus>, String> {
    person_window(&webview)?;
    match ask(ClientMessage::ProvidersProbe {
        refresh: refresh.unwrap_or(false),
    })
    .await?
    {
        Reply::Providers(statuses) => Ok(statuses),
        _ => Err("This device couldn't report its installed agent CLIs.".into()),
    }
}

#[tauri::command]
pub async fn host_environment_get(
    webview: tauri::Webview,
) -> Result<protocol::HostEnvironmentSummary, String> {
    person_window(&webview)?;
    match ask(ClientMessage::EnvironmentGet).await? {
        Reply::Environment(summary) => Ok(summary),
        _ => Err("This device couldn't read its environment.toml.".into()),
    }
}

#[tauri::command]
pub async fn host_environment_apply(
    webview: tauri::Webview,
    toml: String,
) -> Result<protocol::HostEnvironmentApplyResult, String> {
    person_window(&webview)?;
    match ask(ClientMessage::EnvironmentApply { toml }).await? {
        Reply::EnvironmentApplied(result) => Ok(result),
        _ => Err("This device couldn't apply environment.toml.".into()),
    }
}

#[tauri::command]
pub async fn host_remote_control_set(webview: tauri::Webview, enabled: bool) -> Result<(), String> {
    person_window(&webview)?;
    ask(ClientMessage::Settings(HostSettingsPatch {
        remote_control: Some(enabled),
        ..HostSettingsPatch::default()
    }))
    .await
    .map(|_| ())
}

#[tauri::command]
pub async fn host_trusted_devices(
    webview: tauri::Webview,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    person_window(&webview)?;
    match ask(ClientMessage::RemoteControlTrusted).await? {
        Reply::RemoteControlTrusted(keys) => Ok(keys),
        _ => Err("This computer couldn't say which devices it trusts.".into()),
    }
}

#[tauri::command]
pub async fn host_trust_device(
    webview: tauri::Webview,
    id: String,
    user_present_jkt: String,
    background_jkt: String,
) -> Result<(), String> {
    person_window(&webview)?;
    ask(ClientMessage::RemoteControlTrust {
        device_id: id,
        user_present_jkt,
        background_jkt,
    })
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

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAttachResult {
    pub id: String,
    pub name: String,
    pub target: String,
    pub command: String,
    pub folder: String,
    pub bridged: bool,
    pub session: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteMachineStatus {
    pub name: String,
    pub target: String,
    pub local: bool,
    pub online: bool,
    pub session: String,
    pub forward_agent: bool,
    pub host_version: Option<String>,
    pub terminals: u32,
    pub running: u32,
    pub waiting: u32,
    pub error: Option<String>,
    pub bootstrap_command: String,
}

pub(super) struct ActiveRemoteBridge {
    pub(super) host: Arc<tokio::sync::Mutex<Option<RemoteHost>>>,
    pub(super) remote_id: String,
}

pub(super) fn remote_bridges() -> &'static Mutex<HashMap<String, Arc<ActiveRemoteBridge>>> {
    static BRIDGES: std::sync::LazyLock<Mutex<HashMap<String, Arc<ActiveRemoteBridge>>>> =
        std::sync::LazyLock::new(Mutex::default);
    &BRIDGES
}

pub(super) fn agent_state_str(state: AgentState) -> &'static str {
    match state {
        AgentState::Idle => "idle",
        AgentState::Working => "working",
        AgentState::Blocked => "blocked",
        AgentState::Unknown => "unknown",
    }
}

#[tauri::command]
pub async fn host_remotes_save(
    webview: tauri::Webview,
    name: String,
    target: String,
    forward_agent: Option<bool>,
    session: Option<String>,
) -> Result<Vec<Remote>, String> {
    person_window(&webview)?;
    let paths = super::current_paths()?;
    Remotes::at(&paths)
        .add(Remote {
            name,
            target,
            forward_agent: forward_agent.unwrap_or(false),
            session,
        })
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn host_remotes_remove(webview: tauri::Webview, name: String) -> Result<bool, String> {
    person_window(&webview)?;
    let paths = super::current_paths()?;
    Remotes::at(&paths)
        .remove(&name)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn host_remotes_status(
    webview: tauri::Webview,
) -> Result<Vec<RemoteMachineStatus>, String> {
    person_window(&webview)?;
    let paths = super::current_paths()?;
    let remotes = Remotes::at(&paths)
        .list()
        .map_err(|error| error.to_string())?;
    let mut results = Vec::with_capacity(remotes.len() + 1);

    // Always include local machine status first.
    let local_bootstrap =
        protocol::remote::bootstrap_command(&paths.channel, &paths.session).unwrap_or_default();
    match ask(ClientMessage::Info).await {
        Ok(Reply::Info(info)) => results.push(RemoteMachineStatus {
            name: "This machine".into(),
            target: "local".into(),
            local: true,
            online: true,
            session: info.session,
            forward_agent: false,
            host_version: Some(info.host_version),
            terminals: info.terminals,
            running: info.running,
            waiting: info.waiting,
            error: None,
            bootstrap_command: local_bootstrap,
        }),
        Err(err) => results.push(RemoteMachineStatus {
            name: "This machine".into(),
            target: "local".into(),
            local: true,
            online: false,
            session: paths.session.clone(),
            forward_agent: false,
            host_version: None,
            terminals: 0,
            running: 0,
            waiting: 0,
            error: Some(err),
            bootstrap_command: local_bootstrap,
        }),
        _ => {}
    }

    // Probe all saved remotes concurrently with a 5s per-machine timeout.
    let mut handles = Vec::with_capacity(remotes.len());
    for remote in remotes {
        let paths = paths.clone();
        handles.push(tauri::async_runtime::spawn(async move {
            let session = remote
                .session
                .clone()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| paths.session.clone());
            let bootstrap_command =
                protocol::remote::bootstrap_command(&paths.channel, &session).unwrap_or_default();
            let probed = tokio::time::timeout(Duration::from_secs(5), async {
                let connected = protocol::remote::connect_with_options(
                    Path::new("ssh"),
                    &paths,
                    &remote.target,
                    env!("CARGO_PKG_VERSION"),
                    remote.forward_agent,
                    Some(&session),
                )
                .await?;
                let info = connected.client().request(ClientMessage::Info).await;
                connected.close().await;
                info
            })
            .await;
            match probed {
                Ok(Ok(Reply::Info(info))) => RemoteMachineStatus {
                    name: remote.name,
                    target: remote.target,
                    local: false,
                    online: true,
                    session: info.session,
                    forward_agent: remote.forward_agent,
                    host_version: Some(info.host_version),
                    terminals: info.terminals,
                    running: info.running,
                    waiting: info.waiting,
                    error: None,
                    bootstrap_command,
                },
                Ok(Ok(_)) => RemoteMachineStatus {
                    name: remote.name,
                    target: remote.target,
                    local: false,
                    online: false,
                    session,
                    forward_agent: remote.forward_agent,
                    host_version: None,
                    terminals: 0,
                    running: 0,
                    waiting: 0,
                    error: Some("unexpected host reply".into()),
                    bootstrap_command,
                },
                Ok(Err(err)) => RemoteMachineStatus {
                    name: remote.name,
                    target: remote.target,
                    local: false,
                    online: false,
                    session,
                    forward_agent: remote.forward_agent,
                    host_version: None,
                    terminals: 0,
                    running: 0,
                    waiting: 0,
                    error: Some(host_said(err)),
                    bootstrap_command,
                },
                Err(_) => RemoteMachineStatus {
                    name: remote.name,
                    target: remote.target,
                    local: false,
                    online: false,
                    session,
                    forward_agent: remote.forward_agent,
                    host_version: None,
                    terminals: 0,
                    running: 0,
                    waiting: 0,
                    error: Some("SSH connection timed out".into()),
                    bootstrap_command,
                },
            }
        }));
    }
    for handle in handles {
        if let Ok(status) = handle.await {
            results.push(status);
        }
    }
    Ok(results)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn host_remote_attach(
    webview: tauri::Webview,
    name: String,
    target: Option<String>,
    folder: Option<String>,
    cols: Option<u16>,
    rows: Option<u16>,
    use_bridge: Option<bool>,
    forward_agent: Option<bool>,
    session: Option<String>,
) -> Result<RemoteAttachResult, String> {
    person_window(&webview)?;
    let paths = super::current_paths()?;
    let saved_remote = Remotes::at(&paths)
        .list()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|remote| remote.name == name);
    let resolved_target = match target.filter(|t| !t.trim().is_empty()) {
        Some(target) => target.trim().to_owned(),
        None => saved_remote
            .as_ref()
            .map(|remote| remote.target.clone())
            .ok_or_else(|| format!("No saved SSH machine named {name:?}."))?,
    };
    let effective_forward_agent =
        forward_agent.unwrap_or_else(|| saved_remote.as_ref().is_some_and(|r| r.forward_agent));
    let effective_session = session
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .or_else(|| saved_remote.as_ref().and_then(|r| r.session.clone()))
        .unwrap_or_else(|| paths.session.clone());
    let folder_path = folder
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("/"));
    let safe_name: String = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(24)
        .collect();
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let window = webview.label().to_owned();

    if use_bridge.unwrap_or(false) {
        // Connect over framed SSH stdio to the remote Misty host bridge instead of typing
        // binary bridge frames into a local xterm PTY.
        let id = format!("bridge-{safe_name}-{stamp}-{seq}");
        let remote = protocol::remote::connect_with_options(
            Path::new("ssh"),
            &paths,
            &resolved_target,
            env!("CARGO_PKG_VERSION"),
            effective_forward_agent,
            Some(&effective_session),
        )
        .await
        .map_err(host_said)?;
        let events = remote.client().events();
        let opened = remote
            .client()
            .request(ClientMessage::TerminalOpen {
                id: id.clone(),
                account: super::signed_account().unwrap_or_default(),
                window: window.clone(),
                folder: folder_path.clone(),
                lent: Vec::new(),
                engine_folders: Vec::new(),
                env: Vec::new(),
                cols: cols.unwrap_or(100),
                rows: rows.unwrap_or(30),
            })
            .await
            .map_err(host_said)?;
        let opened_folder = match opened {
            Reply::Terminal(info) => info.folder.display().to_string(),
            _ => folder_path.display().to_string(),
        };
        let command = protocol::remote::bridge_command(&paths.channel, &effective_session)?;
        return Ok(register_remote_bridge(
            webview,
            remote,
            events,
            id,
            name,
            resolved_target,
            command,
            opened_folder,
            effective_session,
        ));
    }

    let command = protocol::remote::ssh_command_with_options(
        &resolved_target,
        None,
        effective_forward_agent,
    )?;
    let id = format!("ssh-{safe_name}-{stamp}-{seq}");
    let _ = ask(ClientMessage::TerminalOpen {
        id: id.clone(),
        account: super::signed_account().unwrap_or_default(),
        window,
        folder: folder_path.clone(),
        lent: Vec::new(),
        engine_folders: Vec::new(),
        env: Vec::new(),
        cols: cols.unwrap_or(100),
        rows: rows.unwrap_or(30),
    })
    .await?;
    let _ = ask(ClientMessage::TerminalWrite {
        id: id.clone(),
        bytes: format!("{command}\n").into_bytes(),
    })
    .await?;
    Ok(RemoteAttachResult {
        id,
        name,
        target: resolved_target,
        command,
        folder: folder_path.display().to_string(),
        bridged: false,
        session: effective_session,
    })
}

#[tauri::command]
pub async fn host_remote_terminal_write(
    webview: tauri::Webview,
    id: String,
    data: String,
) -> Result<(), String> {
    person_window(&webview)?;
    let bridge = remote_bridges()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&id)
        .cloned()
        .ok_or_else(|| "That remote terminal has closed.".to_owned())?;
    let guard = bridge.host.lock().await;
    let host = guard
        .as_ref()
        .ok_or_else(|| "That remote terminal has closed.".to_owned())?;
    host.client()
        .request(ClientMessage::TerminalWrite {
            id: bridge.remote_id.clone(),
            bytes: data.into_bytes(),
        })
        .await
        .map_err(host_said)?;
    Ok(())
}

#[tauri::command]
pub async fn host_remote_terminal_resize(
    webview: tauri::Webview,
    id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    person_window(&webview)?;
    let bridge = remote_bridges()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&id)
        .cloned()
        .ok_or_else(|| "That remote terminal has closed.".to_owned())?;
    let guard = bridge.host.lock().await;
    let host = guard
        .as_ref()
        .ok_or_else(|| "That remote terminal has closed.".to_owned())?;
    host.client()
        .request(ClientMessage::TerminalResize {
            id: bridge.remote_id.clone(),
            cols,
            rows,
        })
        .await
        .map_err(host_said)?;
    Ok(())
}

#[tauri::command]
pub async fn host_remote_terminal_close(webview: tauri::Webview, id: String) -> Result<(), String> {
    person_window(&webview)?;
    let bridge = remote_bridges()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&id);
    if let Some(bridge) = bridge {
        if let Some(host) = bridge.host.lock().await.take() {
            let _ = host
                .client()
                .request(ClientMessage::TerminalClose {
                    id: bridge.remote_id.clone(),
                })
                .await;
            host.close().await;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn host_terminal_read(
    webview: tauri::Webview,
    id: String,
    lines: Option<usize>,
) -> Result<String, String> {
    person_window(&webview)?;
    if protocol::private_terminal_id(&id) {
        return Err("Use Terminal mode for this client.".into());
    }
    let lines = lines.unwrap_or(2000).clamp(1, 10_000);
    if id.starts_with("bridge-") {
        let bridge = remote_bridges()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&id)
            .cloned()
            .ok_or_else(|| {
                "That SSH host bridge is offline or disconnected; local fallback is disabled."
                    .to_owned()
            })?;
        let guard = bridge.host.lock().await;
        let host = guard.as_ref().ok_or_else(|| {
            "That SSH host bridge is offline or disconnected; local fallback is disabled."
                .to_owned()
        })?;
        return match host
            .client()
            .request(ClientMessage::TerminalRead {
                id: bridge.remote_id.clone(),
                lines,
            })
            .await
            .map_err(host_said)?
        {
            Reply::TerminalText { text, .. } => Ok(text),
            _ => Ok(String::new()),
        };
    }
    let bridge = remote_bridges()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&id)
        .cloned();
    if let Some(bridge) = bridge {
        let guard = bridge.host.lock().await;
        let host = guard
            .as_ref()
            .ok_or_else(|| "That remote terminal has closed.".to_owned())?;
        return match host
            .client()
            .request(ClientMessage::TerminalRead {
                id: bridge.remote_id.clone(),
                lines,
            })
            .await
            .map_err(host_said)?
        {
            Reply::TerminalText { text, .. } => Ok(text),
            _ => Ok(String::new()),
        };
    }
    match ask_git(ClientMessage::TerminalRead { id, lines }).await? {
        Reply::TerminalText { text, .. } => Ok(text),
        _ => Ok(String::new()),
    }
}

#[allow(clippy::too_many_arguments)]
fn register_remote_bridge(
    webview: tauri::Webview,
    remote: RemoteHost,
    mut events: tokio::sync::broadcast::Receiver<HostEvent>,
    id: String,
    name: String,
    target: String,
    command: String,
    folder: String,
    session: String,
) -> RemoteAttachResult {
    let bridge = Arc::new(ActiveRemoteBridge {
        host: Arc::new(tokio::sync::Mutex::new(Some(remote))),
        remote_id: id.clone(),
    });
    remote_bridges()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(id.clone(), bridge);

    let stream_id = id.clone();
    let target_webview = webview.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(HostEvent::TerminalOutput { id, bytes, .. }) if id == stream_id => {
                    let data = String::from_utf8_lossy(&bytes).into_owned();
                    let _ = target_webview.emit(
                        "misty://terminal-output",
                        serde_json::json!([{ "id": stream_id, "data": data }]),
                    );
                }
                Ok(HostEvent::TerminalSnapshot { id, ansi, .. }) if id == stream_id => {
                    let data = String::from_utf8_lossy(&ansi).into_owned();
                    let _ = target_webview.emit(
                        "misty://terminal-output",
                        serde_json::json!([{ "id": stream_id, "data": data, "reset": true }]),
                    );
                }
                Ok(HostEvent::TerminalState {
                    id,
                    agent,
                    state,
                    title,
                    custom_label,
                    resume_command,
                    ..
                }) if id == stream_id => {
                    let _ = target_webview.emit(
                        "misty://terminal-state",
                        serde_json::json!({
                            "id": stream_id,
                            "agent": agent,
                            "state": agent_state_str(state),
                            "title": title,
                            "customLabel": custom_label,
                            "resumeCommand": resume_command,
                        }),
                    );
                }
                Ok(HostEvent::TerminalClosed { id, .. }) if id == stream_id => {
                    let _ = target_webview.emit(
                        "misty://terminal-closed",
                        serde_json::json!({ "id": stream_id }),
                    );
                    break;
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                _ => {}
            }
        }
        let removed = remote_bridges()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&stream_id);
        if let Some(entry) = removed {
            let host = entry.host.lock().await.take();
            if let Some(host) = host {
                host.close().await;
            }
        }
    });

    RemoteAttachResult {
        id,
        name,
        target,
        command,
        folder,
        bridged: true,
        session,
    }
}

/// A file that came with a message from another device, as the composer hands files to a run.
#[derive(serde::Serialize)]
struct QueuedFile {
    name: String,
    mime_type: String,
    data_url: String,
}

/// What a message from another device asks this computer's agent to do.
#[derive(serde::Serialize)]
pub struct QueuedMessage {
    turn: String,
    mode: Option<String>,
    args: serde_json::Value,
    files: Vec<QueuedFile>,
}

#[derive(serde::Deserialize)]
struct TakenFile {
    name: String,
    mime: String,
    path: PathBuf,
}

#[derive(serde::Deserialize)]
struct TakenMessage {
    turn: String,
    mode: Option<String>,
    args: serde_json::Value,
    files: Vec<TakenFile>,
}

fn queued_file(file: TakenFile) -> Result<QueuedFile, String> {
    use base64::Engine as _;
    let bytes = std::fs::read(&file.path)
        .map_err(|error| format!("Couldn't read {}: {error}", file.name))?;
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(QueuedFile {
        data_url: format!("data:{};base64,{data}", file.mime),
        name: file.name,
        mime_type: file.mime,
    })
}

/// Takes a message another device sent to a conversation here, or `None` when there is nothing left to run.
#[tauri::command]
pub async fn host_queued_take(
    webview: tauri::Webview,
    id: String,
) -> Result<Option<QueuedMessage>, String> {
    person_window(&webview)?;
    let Reply::Json(answer) = ask(ClientMessage::QueuedTake { id }).await? else {
        return Err("This device couldn't read that message.".into());
    };
    let taken: Option<TakenMessage> =
        serde_json::from_str(&answer).map_err(|error| error.to_string())?;
    let Some(taken) = taken else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || {
        Ok(Some(QueuedMessage {
            turn: taken.turn,
            mode: taken.mode,
            args: taken.args,
            files: taken
                .files
                .into_iter()
                .map(queued_file)
                .collect::<Result<_, String>>()?,
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Says that a taken message started, or why it never will.
#[tauri::command]
pub async fn host_queued_finish(
    webview: tauri::Webview,
    id: String,
    refusal: Option<String>,
) -> Result<(), String> {
    person_window(&webview)?;
    ask(ClientMessage::QueuedFinish { id, refusal })
        .await
        .map(|_| ())
}

/// What another device asks of the app.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct AppRequest {
    pub(super) op: String,
    pub(super) args: serde_json::Value,
    /// The device that asks, and the thumbprint of the key it proved it holds.
    pub(super) from: String,
    pub(super) key: String,
}

/// Takes a request another device made, or `None` when another window has it. The host refuses one that Files answers.
#[tauri::command]
pub async fn host_request_take(
    webview: tauri::Webview,
    id: String,
) -> Result<Option<AppRequest>, String> {
    person_window(&webview)?;
    let by = AppSide::Window;
    let Reply::Json(asked) = ask(ClientMessage::AppRequestTake { id, by }).await? else {
        return Err("This device couldn't read that request.".into());
    };
    serde_json::from_str(&asked).map_err(|error| error.to_string())
}

/// The host takes at most 2 MB at once, and an answer is written as text inside its message.
pub(super) const LARGEST_ANSWER: usize = 1_500_000;

pub(super) fn too_large() -> Refusal {
    Refusal {
        code: "too_large".into(),
        why: "That is too large to send to another device.".into(),
    }
}

/// Answers a request this window took, or says why it can't.
#[tauri::command]
pub async fn host_request_answer(
    webview: tauri::Webview,
    id: String,
    answer: serde_json::Value,
    problem: Option<String>,
    code: Option<String>,
) -> Result<(), String> {
    person_window(&webview)?;
    let answer = answer.to_string();
    let result = match problem {
        Some(why) => Err(Refusal {
            code: code.unwrap_or_else(|| "failed".into()),
            why,
        }),
        None if answer.len() > LARGEST_ANSWER => Err(too_large()),
        None => Ok(answer),
    };
    let by = AppSide::Window;
    ask(ClientMessage::AppRequestAnswer { id, by, result })
        .await
        .map(|_| ())
}
