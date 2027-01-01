//! Authorize both the original owner and current project before a terminal
//! consumes any input. Only the private scratch sentinel needs no folder grant.
use super::{tracked, ModeOwner, ELSEWHERE};
use crate::app::runtime::MistyRuntime;
use std::path::Path;
use tauri::Manager;

pub(super) fn check_open(
    id: &str,
    scratch: bool,
    attach_only: Option<bool>,
    replay: Option<bool>,
) -> Result<(), String> {
    let private = misty_core::protocol::private_terminal_id(id);
    if scratch && !private {
        return Err(ELSEWHERE.into());
    }
    if private
        && (!((scratch && misty_core::protocol::valid_scratch_shell_id(id))
            || (misty_core::protocol::valid_agent_terminal_id(id)
                && !scratch
                && attach_only == Some(true)))
            || !matches!(
                (attach_only, replay),
                (Some(true), _) | (Some(false), Some(false))
            ))
    {
        return Err("That terminal can't be opened this way.".into());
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

// An unrelated file grant or a descendant of another project cannot become a private
// terminal's root.
pub(super) async fn require_project<R: tauri::Runtime>(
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

pub(super) async fn check_private_owner<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    id: &str,
) -> Result<(), String> {
    if !misty_core::protocol::private_terminal_id(id) {
        return Ok(());
    }
    let (owner, folder) = tracked()
        .get(id)
        .and_then(|t| Some((t.mode.clone()?, t.folder.clone())))
        .ok_or(ELSEWHERE)?;
    if misty_core::protocol::valid_agent_terminal_id(id) {
        return super::workspace_agent::verify_folder(webview, &owner, &folder).await;
    }
    require_project(webview, &owner, &folder).await
}
