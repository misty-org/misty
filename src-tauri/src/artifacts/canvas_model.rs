use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

const MAX_IMPORT_BYTES: usize = 5 * 1024 * 1024;

fn person_window(webview: &tauri::Webview) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only Misty's own windows can do that.".into())
    }
}

#[tauri::command]
pub(crate) fn canvas_import_diagram(
    webview: tauri::Webview,
    format: String,
    bytes: Vec<u8>,
    page: usize,
) -> Result<Value, String> {
    person_window(&webview)?;
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err("That file is over 5 MB.".into());
    }
    let fmt = oc_model::diagram_import::Format::parse(&format)
        .ok_or_else(|| format!("Unsupported diagram format: {format}"))?;
    let converted = oc_model::diagram_import::convert(fmt, &bytes, page).map_err(|err| err.message)?;
    Ok(json!({
        "shapes": converted.shapes,
        "pages": converted.pages,
        "page": converted.page,
        "report": converted.report,
    }))
}

#[tauri::command]
pub(crate) fn canvas_export_diagram(
    webview: tauri::Webview,
    format: String,
    doc_json: Value,
    board_id: String,
    only: Option<Vec<String>>,
) -> Result<Value, String> {
    person_window(&webview)?;
    let fmt = oc_model::diagram_export::Format::parse(&format)
        .ok_or_else(|| format!("Unsupported diagram format: {format}"))?;
    let filter: Option<HashSet<String>> = only.map(|ids| ids.into_iter().collect());
    let exported = oc_model::diagram_export::export(fmt, &doc_json, &board_id, filter.as_ref())
        .ok_or_else(|| "That board couldn't be found.".to_string())?;
    Ok(json!({
        "text": exported.text,
        "report": exported.report,
    }))
}

#[tauri::command]
pub(crate) fn canvas_export_docx(
    webview: tauri::Webview,
    doc_json: Value,
    images: Option<HashMap<String, Vec<u8>>>,
) -> Result<Vec<u8>, String> {
    person_window(&webview)?;
    let images = images.unwrap_or_default();
    let (bytes, _notes) = oc_model::docx::to_docx(&doc_json, &images).map_err(|err| err.to_string())?;
    Ok(bytes)
}

#[tauri::command]
pub(crate) fn canvas_export_ocanvas(
    webview: tauri::Webview,
    state: Vec<u8>,
) -> Result<Vec<u8>, String> {
    person_window(&webview)?;
    let doc = super::canvas_server::doc::from_state(&state)?;
    oc_model::ocanvas::write_ocanvas(&doc, &oc_model::ocanvas::CommitInfo::default())
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub(crate) fn canvas_export_markdown(
    webview: tauri::Webview,
    doc_json: Value,
) -> Result<String, String> {
    person_window(&webview)?;
    Ok(oc_model::export::to_markdown(&doc_json))
}
