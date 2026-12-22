use std::collections::HashMap;

use serde_json::Value;

fn person_window(webview: &tauri::Webview) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only Misty's own windows can do that.".into())
    }
}

#[tauri::command]
pub(crate) fn canvas_export_docx(
    webview: tauri::Webview,
    doc_json: Value,
    images: Option<HashMap<String, Vec<u8>>>,
) -> Result<Vec<u8>, String> {
    person_window(&webview)?;
    let images = images.unwrap_or_default();
    let (bytes, _notes) = misty_canvas_model::docx::to_docx(&doc_json, &images).map_err(|err| err.to_string())?;
    Ok(bytes)
}

#[tauri::command]
pub(crate) fn canvas_export_ocanvas(
    webview: tauri::Webview,
    state: Vec<u8>,
) -> Result<Vec<u8>, String> {
    person_window(&webview)?;
    let doc = super::canvas_server::doc::from_state(&state)?;
    misty_canvas_model::canvas_file::write_canvas_file(&doc, &misty_canvas_model::canvas_file::CommitInfo::default())
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub(crate) fn canvas_export_markdown(
    webview: tauri::Webview,
    doc_json: Value,
) -> Result<String, String> {
    person_window(&webview)?;
    Ok(misty_canvas_model::export::to_markdown(&doc_json))
}
