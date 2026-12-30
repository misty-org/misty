use crate::browser::app_windows::person_window;
use misty_office::sheets;
use serde_json::Value;

async fn off_main<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn sheets_open(
    webview: tauri::Webview,
    bytes: Option<Vec<u8>>,
    filename: Option<String>,
    author: Option<String>,
) -> Result<Value, String> {
    person_window(&webview)?;
    off_main(move || sheets::open(bytes, filename, author)).await
}

#[tauri::command]
pub(crate) async fn sheets_close(
    webview: tauri::Webview,
    session_id: String,
) -> Result<(), String> {
    person_window(&webview)?;
    off_main(move || sheets::close(session_id)).await
}

#[tauri::command]
pub(crate) async fn sheets_action(
    webview: tauri::Webview,
    session_id: String,
    action: String,
    payload: Value,
) -> Result<Value, String> {
    person_window(&webview)?;
    off_main(move || sheets::action(session_id, action, payload)).await
}

#[tauri::command]
pub(crate) async fn sheets_export(
    webview: tauri::Webview,
    session_id: String,
    format: String,
) -> Result<Vec<u8>, String> {
    person_window(&webview)?;
    off_main(move || sheets::export(session_id, format)).await
}
