use std::collections::HashMap;

use crate::browser::app_windows::person_window;
use serde_json::Value;

#[tauri::command]
pub(crate) fn canvas_export_docx(
    webview: tauri::Webview,
    doc_json: Value,
    images: Option<HashMap<String, Vec<u8>>>,
) -> Result<Vec<u8>, String> {
    person_window(&webview)?;
    let images = images.unwrap_or_default();
    let (bytes, _notes) = misty_office::notes::model::docx::to_docx(&doc_json, &images)
        .map_err(|err| err.to_string())?;
    Ok(bytes)
}

#[tauri::command]
pub(crate) fn canvas_export_markdown(
    webview: tauri::Webview,
    doc_json: Value,
) -> Result<String, String> {
    person_window(&webview)?;
    Ok(misty_office::notes::model::export::to_markdown(&doc_json))
}
