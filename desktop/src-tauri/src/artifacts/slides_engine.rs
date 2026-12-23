use misty_office::slides;
use serde_json::Value;

async fn off_main<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(job)
        .await
        .map_err(|e| format!("The Slides engine stopped: {e}"))?
}

fn person_window(webview: &tauri::Webview) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only Misty's own windows can do that.".into())
    }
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
pub(crate) async fn slides_snapshot(
    webview: tauri::Webview,
    session_id: String,
    slide: Option<u32>,
) -> Result<Value, String> {
    person_window(&webview)?;
    off_main(move || slides::snapshot(session_id, slide)).await
}

#[tauri::command]
pub(crate) async fn slides_action(
    webview: tauri::Webview,
    session_id: String,
    action: Value,
) -> Result<Value, String> {
    person_window(&webview)?;
    off_main(move || slides::action(session_id, action)).await
}

#[tauri::command]
pub(crate) async fn slides_undo(
    webview: tauri::Webview,
    session_id: String,
) -> Result<Value, String> {
    person_window(&webview)?;
    off_main(move || slides::undo(session_id)).await
}

#[tauri::command]
pub(crate) async fn slides_redo(
    webview: tauri::Webview,
    session_id: String,
) -> Result<Value, String> {
    person_window(&webview)?;
    off_main(move || slides::redo(session_id)).await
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
