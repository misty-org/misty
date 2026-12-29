//! The person letting Files open this computer: asking once, turning it off again, and the way to
//! macOS's own Full Disk Access.
use super::{blocking, person_window};

/// Starts search again after a restart, when the person already let Files in.
pub(crate) fn resume(app: &tauri::AppHandle) {
    if misty_core::files::disk::files_allowed() {
        super::search::start_indexing(app);
    }
}

fn access_changed() {
    super::progress::stop_all();
    if let Ok(jobs) = crate::background::jobs() {
        super::jobs::stop_all(jobs);
    }
    crate::sources_app::stop_following_local();
    super::search::grant_changed();
    super::watch::access_changed();
}

/// `off`, `system` (allowed here, but macOS still keeps some folders closed) or `on`.
#[tauri::command]
pub async fn files_grant_status(
    app: tauri::AppHandle,
    webview: tauri::Webview,
) -> Result<&'static str, String> {
    person_window(&webview)?;
    blocking(move || Ok(crate::permissions::disk_access(&app).name())).await
}

#[tauri::command]
pub async fn files_grant(
    app: tauri::AppHandle,
    webview: tauri::Webview,
) -> Result<&'static str, String> {
    person_window(&webview)?;
    blocking(move || {
        if crate::permissions::allow_disk(&app) {
            super::search::start_indexing(&app);
            super::watch::access_changed();
            crate::sources_app::follow_local();
        }
        Ok(crate::permissions::disk_access(&app).name())
    })
    .await
}

#[tauri::command]
pub async fn files_grant_revoke(
    app: tauri::AppHandle,
    webview: tauri::Webview,
) -> Result<(), String> {
    person_window(&webview)?;
    blocking(move || {
        let remembered = crate::permissions::revoke_disk(&app);
        access_changed();
        remembered
    })
    .await
}

#[tauri::command]
pub async fn files_full_disk_settings(webview: tauri::Webview) -> Result<(), String> {
    person_window(&webview)?;
    blocking(crate::permissions::open_full_disk_settings).await
}
