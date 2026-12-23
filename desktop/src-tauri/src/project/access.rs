//! Unified project access command for Misty desktop.
//!
//! Local projects validate the profile window and canonical linked workspace folder before
//! delegating to the shared `project` crate. SSH servers go through the same command. The owner's
//! other computers are asked by the page.

use project::{LocalProjectAccess, ProjectAccess, ProjectRequest, ProjectResponse};
use serde::Deserialize;
use tauri::Manager;

use super::{ssh_bridge, workspace_folder};

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProjectTarget {
    Local {
        account: String,
        root: String,
    },
    /// The page asks the computer itself, so this only says no.
    Device {},
    Ssh {
        remote: String,
        root: String,
    },
}

#[tauri::command]
pub async fn project_access_call<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: ProjectTarget,
    request: ProjectRequest,
) -> Result<ProjectResponse, String> {
    match target {
        ProjectTarget::Local { account, root } => {
            if matches!(request, ProjectRequest::GitAvailability) {
                super::person_window(&webview)?;
                return tokio::task::spawn_blocking(move || {
                    LocalProjectAccess::new(std::path::PathBuf::from(".")).execute(request)
                })
                .await
                .map_err(|err| err.to_string())?;
            }
            let verified_root = workspace_folder(&webview, &account, &root).await?;
            tokio::task::spawn_blocking(move || {
                LocalProjectAccess::new(verified_root).execute(request)
            })
            .await
            .map_err(|err| err.to_string())?
        }
        ProjectTarget::Device { .. } => {
            super::person_window(&webview)?;
            Err("Device project calls route directly over Misty's signed realtime channel.".into())
        }
        ProjectTarget::Ssh { remote, root, .. } => {
            super::person_window(&webview)?;
            ssh_bridge::ssh_project_call(webview.app_handle(), &remote, &root, request).await
        }
    }
}
