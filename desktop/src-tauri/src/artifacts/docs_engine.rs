use misty_office::docs;
use serde_json::Value;

async fn off_main<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|_| "Docs engine stopped.".to_string())?
}

#[tauri::command]
pub(crate) async fn docs_open(
    bytes: Option<Vec<u8>>,
    author: Option<String>,
) -> Result<Value, String> {
    off_main(move || docs::open(bytes, author)).await
}

#[tauri::command]
pub(crate) async fn docs_close(session_id: String) -> Result<(), String> {
    off_main(move || docs::close(session_id)).await
}

#[tauri::command]
pub(crate) async fn docs_snapshot(session_id: String) -> Result<Value, String> {
    off_main(move || docs::snapshot(session_id)).await
}

#[tauri::command]
pub(crate) async fn docs_action(
    session_id: String,
    action: String,
    payload: Option<Value>,
) -> Result<Value, String> {
    off_main(move || docs::action(session_id, action, payload)).await
}

#[tauri::command]
pub(crate) async fn docs_undo(session_id: String) -> Result<Value, String> {
    off_main(move || docs::undo(session_id)).await
}

#[tauri::command]
pub(crate) async fn docs_redo(session_id: String) -> Result<Value, String> {
    off_main(move || docs::redo(session_id)).await
}

#[tauri::command]
pub(crate) async fn docs_export(
    session_id: String,
    format: String,
) -> Result<tauri::ipc::Response, String> {
    let bytes = off_main(move || docs::export(session_id, format)).await?;
    Ok(tauri::ipc::Response::new(bytes))
}
