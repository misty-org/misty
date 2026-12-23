//! Tauri commands bridging Misty Editor's `@codemirror/lsp-client` to the shared `project::LspManager`.

use std::sync::{Arc, OnceLock};

use project::{LspEvent, LspInstallResult, LspLanguage, LspManager, LspServerStatus};
use serde::Serialize;
use tauri::{Emitter, Manager};

use crate::project::access::ProjectTarget;
use crate::project::{ssh_bridge, workspace_folder};

pub const EDITOR_LSP_EVENT: &str = "misty://editor-lsp";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorLspPayload {
    pub target_key: String,
    pub event: LspEvent,
}

static LOCAL_LSP_MANAGER: OnceLock<Arc<LspManager>> = OnceLock::new();

fn local_manager<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Arc<LspManager> {
    LOCAL_LSP_MANAGER
        .get_or_init(|| {
            let handle = app.clone();
            LspManager::new(Arc::new(move |event| {
                let root = match &event {
                    LspEvent::Message { root, .. } | LspEvent::Status { root, .. } => root.clone(),
                };
                let _ = handle.emit(
                    EDITOR_LSP_EVENT,
                    EditorLspPayload {
                        target_key: format!("local:{root}"),
                        event,
                    },
                );
            }))
        })
        .clone()
}

/// Emits an LSP event received from a remote Misty computer or SSH host to Editor windows.
pub fn emit_remote_lsp_event<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    target_key: String,
    event: LspEvent,
) {
    let _ = app.emit(EDITOR_LSP_EVENT, EditorLspPayload { target_key, event });
}

#[tauri::command]
pub async fn editor_lsp_status<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: ProjectTarget,
    language: LspLanguage,
) -> Result<LspServerStatus, String> {
    match target {
        ProjectTarget::Local { account, root } => {
            let verified = workspace_folder(&webview, &account, &root).await?;
            let manager = local_manager(webview.app_handle());
            tokio::task::spawn_blocking(move || manager.status(&verified, language))
                .await
                .map_err(|err| err.to_string())
        }
        ProjectTarget::Device { .. } => {
            crate::project::person_window(&webview)?;
            Err("Device LSP requests route over Misty's signed realtime channel.".into())
        }
        ProjectTarget::Ssh { remote, root, .. } => {
            crate::project::person_window(&webview)?;
            ssh_bridge::ssh_lsp_status(webview.app_handle(), &remote, &root, language).await
        }
    }
}

#[tauri::command]
pub async fn editor_lsp_start<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: ProjectTarget,
    language: LspLanguage,
    allow: Option<bool>,
) -> Result<LspServerStatus, String> {
    match target {
        ProjectTarget::Local { account, root } => {
            let verified = workspace_folder(&webview, &account, &root).await?;
            let manager = local_manager(webview.app_handle());
            tokio::task::spawn_blocking(move || manager.start(&verified, language))
                .await
                .map_err(|err| err.to_string())?
        }
        ProjectTarget::Device { .. } => {
            crate::project::person_window(&webview)?;
            Err("Device LSP requests route over Misty's signed realtime channel.".into())
        }
        ProjectTarget::Ssh { remote, root, .. } => {
            crate::project::person_window(&webview)?;
            let allow = allow.unwrap_or_default();
            ssh_bridge::ssh_lsp_start(webview.app_handle(), &remote, &root, language, allow).await
        }
    }
}

#[tauri::command]
pub async fn editor_lsp_send<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: ProjectTarget,
    language: LspLanguage,
    message: String,
) -> Result<(), String> {
    match target {
        ProjectTarget::Local { account, root } => {
            let verified = workspace_folder(&webview, &account, &root).await?;
            let manager = local_manager(webview.app_handle());
            tokio::task::spawn_blocking(move || manager.send(&verified, language, message))
                .await
                .map_err(|err| err.to_string())?
        }
        ProjectTarget::Device { .. } => {
            crate::project::person_window(&webview)?;
            Err("Device LSP requests route over Misty's signed realtime channel.".into())
        }
        ProjectTarget::Ssh { remote, root, .. } => {
            crate::project::person_window(&webview)?;
            ssh_bridge::ssh_lsp_send(webview.app_handle(), &remote, &root, language, message).await
        }
    }
}

#[tauri::command]
pub async fn editor_lsp_stop<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: ProjectTarget,
    language: LspLanguage,
) -> Result<(), String> {
    match target {
        ProjectTarget::Local { account, root } => {
            let verified = workspace_folder(&webview, &account, &root).await?;
            let manager = local_manager(webview.app_handle());
            tokio::task::spawn_blocking(move || manager.stop(&verified, language))
                .await
                .map_err(|err| err.to_string())?;
            Ok(())
        }
        ProjectTarget::Device { .. } => {
            crate::project::person_window(&webview)?;
            Ok(())
        }
        ProjectTarget::Ssh { remote, root, .. } => {
            crate::project::person_window(&webview)?;
            ssh_bridge::ssh_lsp_stop(webview.app_handle(), &remote, &root, language).await
        }
    }
}

#[tauri::command]
pub async fn editor_lsp_install<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: ProjectTarget,
    language: LspLanguage,
    allow: Option<bool>,
) -> Result<LspInstallResult, String> {
    match target {
        ProjectTarget::Local { account, root } => {
            let verified = workspace_folder(&webview, &account, &root).await?;
            let manager = local_manager(webview.app_handle());
            tokio::task::spawn_blocking(move || manager.install(&verified, language))
                .await
                .map_err(|err| err.to_string())?
        }
        ProjectTarget::Device { .. } => {
            crate::project::person_window(&webview)?;
            Err("Device LSP requests route over Misty's signed realtime channel.".into())
        }
        ProjectTarget::Ssh { remote, root, .. } => {
            crate::project::person_window(&webview)?;
            let allow = allow.unwrap_or_default();
            ssh_bridge::ssh_lsp_install(webview.app_handle(), &remote, &root, language, allow).await
        }
    }
}
