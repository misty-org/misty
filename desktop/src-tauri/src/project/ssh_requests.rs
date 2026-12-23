//! Requests to a server's host over SSH, such as running an agent there.
//!
//! The Editor and Work ask a server the same way they ask a paired computer. Here the requests and what comes
//! back go through the SSH connection instead of Misty's server.

use protocol::ClientMessage;
use serde::Serialize;
use tauri::Emitter as _;

use super::ssh_bridge::{ask, QUICK_TIMEOUT};

const SSH_FRAME_EVENT: &str = "misty://project-ssh-frame";

#[derive(Clone, Serialize)]
struct Arrived<'a> {
    remote: &'a str,
    /// Nothing when some of what came was lost, so everything that was followed has to start again.
    frame: Option<String>,
}

pub(super) fn arrived<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    remote: &str,
    frame: Option<String>,
) {
    let _ = app.emit(SSH_FRAME_EVENT, Arrived { remote, frame });
}

/// Sends one request. Its answer comes as an event, since what it starts can go on for a long time.
#[tauri::command]
pub async fn project_ssh_send<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    remote: String,
    frame: String,
) -> Result<(), String> {
    super::person_window(&webview)?;
    let app = tauri::Manager::app_handle(&webview);
    let message = ClientMessage::DeviceFrame { frame };
    ask(app, &remote, message, QUICK_TIMEOUT).await.map(drop)
}
