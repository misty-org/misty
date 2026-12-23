//! Projects on an SSH server, through one lasting connection to the `misty-agents` there.
//!
//! The connection uses the person's own `ssh`, with its config, keys and agent. Misty never reads or keeps a key.
//! Errors start with a code the Editor knows, such as `ssh_offline: `. See `F/remote_project_transport.ts`.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use project::{
    LspEvent, LspInstallResult, LspLanguage, LspServerStatus, LspState, ProjectRequest,
    ProjectResponse,
};
use protocol::remote::{connect_with_options, validate_target, Remote, RemoteHost, Remotes};
use protocol::{ClientMessage, HostError, HostEvent, Reply, SessionPaths};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use tauri::Emitter;
use tokio::sync::Mutex as AsyncMutex;

pub(super) const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const SSH_CONNECTION_EVENT: &str = "misty://project-ssh-connection";
/// A push or a clone can take many minutes. `ssh` itself notices a lost server within one.
const WORK_TIMEOUT: Duration = Duration::from_secs(30 * 60);
pub(super) const QUICK_TIMEOUT: Duration = Duration::from_secs(60);
/// Larger requests go in parts, so each fits a frame however it is spelled.
const REQUEST_PART: usize = 512 * 1024;

struct Bridge {
    host: RemoteHost,
    /// Language servers that ran over this connection, to say that they ended with it.
    code_help: Mutex<HashSet<(String, LspLanguage)>>,
}

type Slot = Arc<AsyncMutex<Option<Arc<Bridge>>>>;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Connection {
    remote: String,
    online: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One slot for each server, so two requests never open two connections.
fn slot(remote: &str) -> Slot {
    static SLOTS: OnceLock<Mutex<HashMap<String, Slot>>> = OnceLock::new();
    lock(SLOTS.get_or_init(Mutex::default))
        .entry(remote.to_owned())
        .or_default()
        .clone()
}

pub(super) fn ssh_binary() -> Result<PathBuf, String> {
    which::which("ssh")
        .map_err(|_| "Misty needs `ssh`, and this computer doesn\u{2019}t have it.".into())
}

pub(super) fn resolve_remote(paths: &SessionPaths, remote_key: &str) -> Result<Remote, String> {
    let list = Remotes::at(paths).list().unwrap_or_default();
    if let Some(found) = list
        .into_iter()
        .find(|item| item.name == remote_key || item.target == remote_key)
    {
        return Ok(found);
    }
    validate_target(remote_key)?;
    Ok(Remote {
        name: remote_key.to_owned(),
        target: remote_key.to_owned(),
        forward_agent: false,
        session: None,
    })
}

/// Says why a server can't be used, and whether waiting could help.
pub(super) fn unreachable(name: &str, error: &str) -> String {
    let lower = error.to_ascii_lowercase();
    if lower.contains("isn't set up") || lower.contains("isn't running") {
        format!("host_not_ready: Misty isn\u{2019}t running on {name} yet. Set it up first.")
    } else if lower.contains("doesn't know that device's key") || lower.contains("couldn't sign in")
    {
        format!("ssh_refused: {error}")
    } else {
        format!("ssh_offline: Misty can\u{2019}t reach {name}. {error}")
    }
}

fn plain(name: &str, error: HostError) -> String {
    match error {
        HostError::Gone => format!("ssh_offline: The connection to {name} was lost."),
        // The connection still works, so this is only a slow answer.
        HostError::Timeout => {
            format!("{name} is still busy with that. Look at the project again in a moment.")
        }
        HostError::Refused { code, message } => format!("{code}: {message}"),
        HostError::Unsupported(_) | HostError::Incompatible(_) => {
            format!("host_outdated: Update Misty on {name} to do this.")
        }
        other => other.to_string(),
    }
}

/// Ends the connection to a server, such as before its program is replaced.
pub(super) async fn disconnect(remote_key: &str) {
    let bridge = slot(remote_key).lock().await.take();
    if let Some(bridge) = bridge.and_then(Arc::into_inner) {
        bridge.host.close().await;
    }
}

async fn connected<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
) -> Result<Arc<Bridge>, String> {
    let slot = slot(remote_key);
    let mut held = slot.lock().await;
    if let Some(bridge) = held
        .as_ref()
        .filter(|bridge| !bridge.host.client().is_closed())
    {
        return Ok(bridge.clone());
    }
    *held = None;
    let paths = crate::host::current_paths()?;
    let remote = resolve_remote(&paths, remote_key)?;
    let host = connect_with_options(
        &ssh_binary()?,
        &paths,
        &remote.target,
        APP_VERSION,
        remote.forward_agent,
        remote.session.as_deref(),
    )
    .await
    .map_err(|error| match error {
        HostError::Incompatible(_) | HostError::Unsupported(_) => plain(&remote.name, error),
        other => unreachable(&remote.name, &other.to_string()),
    })?;
    let bridge = Arc::new(Bridge {
        host,
        code_help: Mutex::default(),
    });
    *held = Some(bridge.clone());
    drop(held);
    tell(app, remote_key, true);
    listen(app.clone(), remote_key.to_owned(), &bridge);
    Ok(bridge)
}

fn tell<R: tauri::Runtime>(app: &tauri::AppHandle<R>, remote: &str, online: bool) {
    let remote = remote.to_owned();
    let _ = app.emit(SSH_CONNECTION_EVENT, Connection { remote, online });
}

fn listen<R: tauri::Runtime>(app: tauri::AppHandle<R>, remote: String, bridge: &Arc<Bridge>) {
    use tokio::sync::broadcast::error::RecvError;
    let mut events = bridge.host.client().events();
    let bridge = Arc::downgrade(bridge);
    tokio::spawn(async move {
        let help = |root: &str, event| {
            crate::editor::lsp::emit_remote_lsp_event(&app, format!("ssh:{remote}:{root}"), event);
        };
        // Said when code help can't go on, so that the Editor starts it again.
        let ended = |why: &str| {
            let Some(bridge) = bridge.upgrade() else {
                return;
            };
            let running: Vec<_> = lock(&bridge.code_help).drain().collect();
            for (root, language) in running {
                let event = LspEvent::Status {
                    root: root.clone(),
                    language,
                    state: LspState::Stopped,
                    detail: Some(why.to_owned()),
                };
                help(&root, event);
            }
        };
        loop {
            let closed = async {
                match bridge.upgrade() {
                    Some(bridge) => bridge.host.client().closed().await,
                    None => {}
                }
            };
            tokio::select! {
                event = events.recv() => match event {
                    Ok(HostEvent::ProjectLsp { root, event_json, .. }) => {
                        if let Ok(event) = serde_json::from_str::<LspEvent>(&event_json) {
                            help(&root, event);
                        }
                    }
                    Ok(HostEvent::DeviceFrame { frame }) => {
                        super::ssh_requests::arrived(&app, &remote, Some(frame));
                    }
                    Ok(_) => {}
                    // Neither a language server's messages nor a run's can have gaps.
                    Err(RecvError::Lagged(_)) => {
                        ended("connection_lost");
                        super::ssh_requests::arrived(&app, &remote, None);
                    }
                    Err(RecvError::Closed) => break,
                },
                () = closed => break,
            }
        }
        ended("connection_lost");
        tell(&app, &remote, false);
    });
}

pub(super) async fn ask<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
    message: ClientMessage,
    timeout: Duration,
) -> Result<Reply, String> {
    let bridge = connected(app, remote_key).await?;
    bridge
        .host
        .client()
        .request_within(message, timeout)
        .await
        .map_err(|error| plain(remote_key, error))
}

async fn ask_json<R: tauri::Runtime, T: DeserializeOwned>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
    message: ClientMessage,
    timeout: Duration,
) -> Result<T, String> {
    match ask(app, remote_key, message, timeout).await? {
        Reply::Json(raw) => read(remote_key, &raw),
        _ => Err(format!(
            "host_outdated: Update Misty on {remote_key} to do this."
        )),
    }
}

fn read<T: DeserializeOwned>(remote_key: &str, raw: &str) -> Result<T, String> {
    serde_json::from_str(raw)
        .map_err(|_| format!("host_outdated: Update Misty on {remote_key} to do this."))
}

/// An answer that was too large for one frame.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InParts {
    in_parts: String,
    parts: usize,
}

/// Cuts text into parts that are sent one by one, never inside a character.
fn parts_of(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut end = rest.len().min(REQUEST_PART);
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        let (part, after) = rest.split_at(end);
        parts.push(part.to_owned());
        rest = after;
    }
    parts
}

pub async fn ssh_project_call<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
    root: &str,
    request: ProjectRequest,
) -> Result<ProjectResponse, String> {
    let request_json = serde_json::to_string(&request).map_err(|error| error.to_string())?;
    let root = PathBuf::from(root);
    let message = if request_json.len() <= REQUEST_PART {
        ClientMessage::ProjectCall { root, request_json }
    } else {
        let transfer = uuid::Uuid::new_v4().to_string();
        let parts = parts_of(&request_json);
        let total = parts.len();
        for (index, chunk) in parts.into_iter().enumerate() {
            let part = ClientMessage::ProjectPart {
                transfer: transfer.clone(),
                index,
                total,
                chunk,
            };
            ask(app, remote_key, part, QUICK_TIMEOUT).await?;
        }
        ClientMessage::ProjectCallParts { root, transfer }
    };
    let Reply::Json(raw) = ask(app, remote_key, message, WORK_TIMEOUT).await? else {
        return Err(format!(
            "host_outdated: Update Misty on {remote_key} to do this."
        ));
    };
    let Ok(InParts { in_parts, parts }) = serde_json::from_str(&raw) else {
        return read(remote_key, &raw);
    };
    let mut whole = String::new();
    for part in 0..parts {
        let answer = in_parts.clone();
        let next = ClientMessage::ProjectAnswerPart { answer, part };
        match ask(app, remote_key, next, QUICK_TIMEOUT).await? {
            Reply::Json(text) => whole.push_str(&text),
            _ => return Err("That answer didn\u{2019}t arrive whole.".into()),
        }
    }
    read(remote_key, &whole)
}

fn language_name(language: LspLanguage) -> String {
    match language {
        LspLanguage::Typescript => "typescript",
        LspLanguage::Python => "python",
        LspLanguage::Rust => "rust",
        LspLanguage::Go => "go",
    }
    .to_owned()
}

pub async fn ssh_lsp_status<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
    root: &str,
    language: LspLanguage,
) -> Result<LspServerStatus, String> {
    let message = ClientMessage::ProjectLspStatus {
        root: PathBuf::from(root),
        language: language_name(language),
    };
    ask_json(app, remote_key, message, QUICK_TIMEOUT).await
}

/// `allow` is the person's own answer that code help may run the project's code there.
pub async fn ssh_lsp_start<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
    root: &str,
    language: LspLanguage,
    allow: bool,
) -> Result<LspServerStatus, String> {
    let bridge = connected(app, remote_key).await?;
    lock(&bridge.code_help).insert((root.to_owned(), language));
    let message = ClientMessage::ProjectLspStart {
        root: PathBuf::from(root),
        language: language_name(language),
        allow,
    };
    ask_json(app, remote_key, message, QUICK_TIMEOUT).await
}

pub async fn ssh_lsp_send<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
    root: &str,
    language: LspLanguage,
    message: String,
) -> Result<(), String> {
    let message = ClientMessage::ProjectLspSend {
        root: PathBuf::from(root),
        language: language_name(language),
        message,
    };
    ask(app, remote_key, message, QUICK_TIMEOUT).await.map(drop)
}

pub async fn ssh_lsp_stop<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
    root: &str,
    language: LspLanguage,
) -> Result<(), String> {
    let bridge = connected(app, remote_key).await?;
    lock(&bridge.code_help).remove(&(root.to_owned(), language));
    let message = ClientMessage::ProjectLspStop {
        root: PathBuf::from(root),
        language: language_name(language),
    };
    ask(app, remote_key, message, QUICK_TIMEOUT).await.map(drop)
}

pub async fn ssh_lsp_install<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote_key: &str,
    root: &str,
    language: LspLanguage,
    allow: bool,
) -> Result<LspInstallResult, String> {
    let message = ClientMessage::ProjectLspInstall {
        root: PathBuf::from(root),
        language: language_name(language),
        allow,
    };
    ask_json(app, remote_key, message, WORK_TIMEOUT).await
}

/// Connects to a server again, or says that it already is.
#[tauri::command]
pub async fn project_ssh_connect<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    remote: String,
) -> Result<(), String> {
    super::person_window(&webview)?;
    let app = tauri::Manager::app_handle(&webview);
    ask(app, &remote, ClientMessage::Ping, QUICK_TIMEOUT)
        .await
        .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_lost_connection_counts_as_offline() {
        assert!(plain("box", HostError::Gone).starts_with("ssh_offline: "));
        assert!(!plain("box", HostError::Timeout).contains("offline"));
        let refused = HostError::Refused {
            code: "folder_not_open".into(),
            message: "No.".into(),
        };
        assert_eq!(plain("box", refused), "folder_not_open: No.");
        let said = |error: &str| {
            unreachable("box", error)
                .split(':')
                .next()
                .unwrap()
                .to_owned()
        };
        assert_eq!(said("SSH couldn't reach that device"), "ssh_offline");
        assert_eq!(
            said("Misty's agents host isn't running on that device"),
            "host_not_ready"
        );
        assert_eq!(
            said("SSH couldn't sign in to that device: add your key to ssh-agent with ssh-add, then try again"),
            "ssh_refused"
        );
    }

    #[test]
    fn a_large_request_is_cut_between_characters() {
        let text = "é".repeat(REQUEST_PART);
        let parts = parts_of(&text);
        assert!(parts.iter().all(|part| part.len() <= REQUEST_PART));
        assert_eq!(parts.concat(), text);
    }
}
