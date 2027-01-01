//! Dev-server port forwarding from an SSH or paired project host to local `127.0.0.1:<local_port>`.
//! Delegates to the shared manager in `misty_core::project::port_forward` so the desktop shell,
//! native agent domains, and `misty-agents` share one tracked implementation.

use tauri::Webview;

pub use misty_core::project::port_forward::{
    list_port_forwards, start_port_forward, stop_all_port_forwards, stop_port_forward,
    ForwardedPortEntry,
};

#[tauri::command]
pub async fn project_port_forward_start(
    webview: Webview,
    host: String,
    remote_port: u16,
    local_port: Option<u16>,
    label: Option<String>,
) -> Result<ForwardedPortEntry, String> {
    crate::project::person_window(&webview)?;
    tokio::task::spawn_blocking(move || {
        start_port_forward(&host, remote_port, local_port, label.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn project_port_forward_list(webview: Webview) -> Result<Vec<ForwardedPortEntry>, String> {
    crate::project::person_window(&webview)?;
    Ok(list_port_forwards())
}

#[tauri::command]
pub fn project_port_forward_stop(webview: Webview, id: String) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    stop_port_forward(&id)
}
