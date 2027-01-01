//! The editor's HTML preview. The project crate makes the document.

use super::{linked_path, person_window};

#[tauri::command]
pub async fn project_html_preview_open(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    account: String,
    path: String,
) -> Result<String, String> {
    person_window(&webview)?;
    let file = linked_path(&app, &account, &path).await?;
    tokio::task::spawn_blocking(move || misty_core::project::html_preview::open(&file))
        .await
        .map_err(|error| error.to_string())?
}
