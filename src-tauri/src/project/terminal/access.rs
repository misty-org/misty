//! Authorize both the original owner and current project before a terminal
//! consumes any input. Only the private scratch sentinel needs no folder grant.
use super::{tracked, ModeOwner, ELSEWHERE, GONE};
use crate::app::runtime::MistyRuntime;
use std::path::Path;
use tauri::Manager;

// A startup capability describes a fresh desktop viewport only. It cannot
// be used to select a terminal, reopen it, or expand its project access.
pub(super) fn check_open(
    id: &str,
    scratch: bool,
    attach_only: Option<bool>,
    replay: Option<bool>,
    mode_scope: Option<&str>,
    tui_keyboard: Option<&str>,
) -> Result<(), String> {
    let private = protocol::private_terminal_id(id);
    if let Some(keyboard) = tui_keyboard {
        if keyboard != protocol::TUI_KEYBOARD_V1
            || !protocol::valid_tui_id(id)
            || mode_scope.is_none()
            || attach_only != Some(false)
            || replay != Some(false)
        {
            return Err(ELSEWHERE.into());
        }
    }
    if scratch && !private {
        return Err(ELSEWHERE.into());
    }
    if private
        && (!(protocol::valid_tui_id(id)
            || (scratch && protocol::valid_scratch_shell_id(id))
            || (protocol::valid_agent_terminal_id(id) && !scratch && attach_only == Some(true)))
            || !matches!(
                (attach_only, replay),
                (Some(true), _) | (Some(false), Some(false))
            ))
    {
        return Err("Open the terminal interface explicitly.".into());
    }
    Ok(())
}

pub(super) fn owned<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    id: &str,
) -> Result<bool, String> {
    match tracked().get(id) {
        None => Ok(false),
        Some(terminal)
            if terminal.window == webview.label()
                && terminal
                    .mode
                    .as_ref()
                    .is_none_or(|owner| owner.matches(webview.label())) =>
        {
            Ok(true)
        }
        Some(_) => Err(ELSEWHERE.into()),
    }
}

// Private terminals run many shells under the client's original sandbox. A scratch folder, an
// unrelated file grant and a descendant of another project cannot become its root.
pub(super) async fn require_tui_project<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    owner: &ModeOwner,
    folder: &Path,
) -> Result<(), String> {
    // The host owns the scratch directory. An empty marker never resolves
    // against the app's cwd and never becomes a project or file grant.
    if folder.as_os_str().is_empty() {
        if !owner.matches(webview.label()) {
            return Err(ELSEWHERE.into());
        }
        return Ok(());
    }
    let db = webview
        .app_handle()
        .state::<MistyRuntime>()
        .environment
        .store();
    let project = folder.to_str().ok_or(ELSEWHERE)?.to_owned();
    let account = owner.0.clone();
    let granted = tokio::task::spawn_blocking(move || {
        db.connect()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM project_folders WHERE account = ?1 AND path = ?2)",
            [account, project],
            |row| row.get::<_, bool>(0),
        )
    })
    .await
    .map_err(|_| ELSEWHERE)?
    .map_err(|_| ELSEWHERE)?;
    if !granted {
        return Err("That path isn't in a linked folder.".into());
    }
    if !owner.matches(webview.label()) {
        return Err(ELSEWHERE.into());
    }
    Ok(())
}

pub(super) async fn check_tui_owner<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    id: &str,
) -> Result<(), String> {
    if !protocol::private_terminal_id(id) {
        return Ok(());
    }
    let (owner, folder) = tracked()
        .get(id)
        .and_then(|t| Some((t.mode.clone()?, t.folder.clone())))
        .ok_or(ELSEWHERE)?;
    if protocol::valid_agent_terminal_id(id) {
        return super::workspace_agent::verify_folder(webview, &owner, &folder).await;
    }
    require_tui_project(webview, &owner, &folder).await
}

pub(super) async fn check_tui_input<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    id: &str,
) -> Result<(), String> {
    if !protocol::private_terminal_id(id) {
        return Ok(());
    }
    check_tui_owner(webview, id).await?;
    // The client may have detached while we were checking its project grant.
    // A hidden PTY stays in the inventory but must not accept stale input.
    if tracked().get(id).ok_or(GONE)?.tui_detached {
        return Err("Reattach the terminal before sending input.".into());
    }
    Ok(())
}
