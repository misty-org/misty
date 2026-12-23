//! Unified project access command for Misty desktop.
//!
//! Local projects validate the profile window and canonical linked workspace folder before
//! delegating to the shared `project` crate. Remote Misty computers and SSH hosts route through
//! this same entrypoint (wired in Slice 5).

use project::{LocalProjectAccess, ProjectAccess, ProjectRequest, ProjectResponse};
use serde::Deserialize;

use super::workspace_folder;

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProjectTarget {
    Local {
        account: String,
        root: String,
    },
    Device {
        account: String,
        device_id: String,
        root: String,
    },
    Ssh {
        account: String,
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
            Err("Remote Misty computer project access is not enabled for this request yet.".into())
        }
        ProjectTarget::Ssh { .. } => {
            super::person_window(&webview)?;
            Err("SSH server project access is not enabled for this request yet.".into())
        }
    }
}
