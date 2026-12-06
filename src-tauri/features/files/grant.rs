use super::{blocking, person_window};

#[tauri::command]
pub async fn files_grant_status(
    app: tauri::AppHandle,
    webview: tauri::Webview,
) -> Result<&'static str, String> {
    person_window(&webview)?;
    blocking(move || Ok(permissions::disk_access(&app).name())).await
}

#[tauri::command]
pub async fn files_grant(
    app: tauri::AppHandle,
    webview: tauri::Webview,
) -> Result<&'static str, String> {
    person_window(&webview)?;
    if permissions::ensure_disk_grant_async(&app).await {
        super::search::start_indexing(&app);
    }
    let access = app.clone();
    blocking(move || Ok(permissions::disk_access(&access).name())).await
}
