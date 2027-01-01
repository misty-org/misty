use serde::Serialize;
use tauri::{AppHandle, Webview};

use crate::browser::app_windows;
use crate::permissions::Permission;
use misty_agents::engine::guard::rules as guard;

const DOWNLOADS_ID: &str = "grant-downloads";

pub(super) fn require_person_window(webview: &Webview) -> Result<(), String> {
    if app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only a person's own Misty window can change this.".to_owned())
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SandboxPermissionRow {
    pub id: &'static str,
    pub label: &'static str,
    pub on: bool,
}

#[tauri::command]
pub fn sandbox_permissions_list(
    webview: Webview,
    app: AppHandle,
) -> Result<Vec<SandboxPermissionRow>, String> {
    require_person_window(&webview)?;
    let mut rows: Vec<SandboxPermissionRow> = Permission::ALL
        .into_iter()
        .map(|permission| SandboxPermissionRow {
            id: permission.id(),
            label: permission.label(),
            on: crate::permissions::is_on(&app, permission),
        })
        .collect();
    rows.push(SandboxPermissionRow {
        id: DOWNLOADS_ID,
        label: "Downloads folder",
        on: crate::permissions::downloads_granted(&app),
    });
    Ok(rows)
}

#[tauri::command]
pub fn sandbox_permission_set(
    webview: Webview,
    app: AppHandle,
    id: String,
    on: bool,
) -> Result<(), String> {
    require_person_window(&webview)?;
    if id == DOWNLOADS_ID {
        if on {
            return Err("Misty asks about the Downloads folder on your next download.".to_owned());
        }
        crate::permissions::revoke_downloads_folder(&app);
        return Ok(());
    }
    let permission = Permission::from_id(&id).ok_or("Unknown permission.")?;
    crate::permissions::set(&app, permission, on);
    Ok(())
}

/// What the guard asks the person about, on this computer.
#[tauri::command]
pub async fn guard_rules_list(webview: Webview) -> Result<Vec<guard::Switch>, String> {
    require_person_window(&webview)?;
    guard::Rules::default()
        .list()
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn guard_rule_set(
    app: tauri::AppHandle,
    webview: Webview,
    id: String,
    on: bool,
) -> Result<(), String> {
    require_person_window(&webview)?;
    if !on {
        person_agrees(&app).await?;
    }
    guard::Rules::default()
        .set(&id, on)
        .map_err(|error| error.to_string())
}

/// An agent that works on the screen could press the switch, so the computer itself asks the person.
#[cfg(target_os = "macos")]
pub(super) async fn person_agrees(_: &tauri::AppHandle) -> Result<(), String> {
    crate::devices::biometrics::authenticate("let agents do this without asking").await
}

#[cfg(not(target_os = "macos"))]
pub(super) async fn person_agrees(app: &tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    let (send, receive) = tokio::sync::oneshot::channel();
    app.dialog()
        .message("Agents on this computer will do this without asking you first.")
        .title("Stop asking")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Stop asking".to_owned(),
            "Cancel".to_owned(),
        ))
        .show(move |answer| {
            let _ = send.send(answer);
        });
    match receive.await {
        Ok(true) => Ok(()),
        _ => Err("Nothing was changed.".to_owned()),
    }
}
