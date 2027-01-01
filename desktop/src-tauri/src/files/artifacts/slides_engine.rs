use crate::browser::app_windows::person_window;
use misty_office::slides;
use serde_json::Value;

async fn off_main<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|e| format!("The Slides engine stopped: {e}"))?
}

#[tauri::command]
pub(crate) async fn slides_open(
    webview: tauri::Webview,
    bytes: Option<Vec<u8>>,
    author: Option<String>,
    theme: Option<u32>,
) -> Result<Value, String> {
    person_window(&webview)?;
    off_main(move || slides::open(bytes, author, theme)).await
}

#[tauri::command]
pub(crate) async fn slides_close(
    webview: tauri::Webview,
    session_id: String,
) -> Result<(), String> {
    person_window(&webview)?;
    off_main(move || slides::close(session_id)).await
}

#[tauri::command]
pub(crate) async fn slides_export(
    webview: tauri::Webview,
    session_id: String,
    format: String,
    slide: Option<u32>,
    width: Option<u32>,
) -> Result<Vec<u8>, String> {
    person_window(&webview)?;
    off_main(move || slides::export(session_id, format, slide, width)).await
}
