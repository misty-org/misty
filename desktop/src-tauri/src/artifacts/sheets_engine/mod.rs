mod actions;
mod data_actions;
mod edit_actions;
mod objects_actions;
mod print_actions;
mod snapshot;
mod workbook_actions;

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use misty_sheets_model::{Cell, Style, Underline};
use misty_sheets_sdk::{Environment, SessionConfig, SessionFormat, WorkbookSession};
use serde_json::{json, Value};

#[derive(Clone)]
pub(super) struct CopiedCell {
    pub(super) cell: Option<Cell>,
    pub(super) style: Option<Style>,
}

#[derive(Clone)]
pub(super) struct CopiedBlock {
    pub(super) source_sheet: usize,
    pub(super) r1: u32,
    pub(super) c1: u32,
    pub(super) rows: u32,
    pub(super) cols: u32,
    pub(super) cut: bool,
    pub(super) cells: Vec<CopiedCell>,
}

pub(super) struct SheetSession {
    pub(super) session: WorkbookSession,
    pub(super) active_sheet: usize,
    pub(super) revision: u32,
    pub(super) author: Option<String>,
    pub(super) clipboard: Option<CopiedBlock>,
}

fn sessions() -> &'static Mutex<HashMap<String, SheetSession>> {
    static STORE: OnceLock<Mutex<HashMap<String, SheetSession>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_excel_serial() -> f64 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0);
    // Excel 1900 date system: Unix epoch (1970-01-01) is serial 25569.0
    25569.0 + secs / 86400.0
}

fn default_config() -> SessionConfig {
    let now = now_excel_serial();
    let seed = (now * 1_000_000.0) as u64;
    SessionConfig::new()
        .with_undo_depth(200)
        .with_environment(Environment { now, seed })
}

pub(super) fn clean_hex(hex: &str) -> Option<String> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(clean.to_ascii_uppercase())
    } else {
        None
    }
}

pub(super) fn parse_underline(v: bool) -> Option<Underline> {
    if v {
        Some(Underline::Single)
    } else {
        None
    }
}

fn open_session_from_bytes(
    bytes: Option<Vec<u8>>,
    filename: Option<&str>,
) -> Result<WorkbookSession, String> {
    let config = default_config();
    match bytes {
        Some(raw) if !raw.is_empty() => {
            let ext = filename
                .and_then(|f| f.rsplit_once('.'))
                .map(|(_, e)| e.to_ascii_lowercase());
            let detected = ext
                .as_deref()
                .and_then(SessionFormat::for_extension)
                .or_else(|| SessionFormat::for_bytes(&raw));
            match detected {
                Some(SessionFormat::Ods) => {
                    WorkbookSession::open_ods_with(raw, config).map_err(|e| e.to_string())
                }
                Some(SessionFormat::Delimited(delim)) => {
                    WorkbookSession::open_delimited_with(raw, delim, config)
                        .map_err(|e| e.to_string())
                }
                Some(fmt) => {
                    WorkbookSession::open_as_with(raw, fmt, config).map_err(|e| e.to_string())
                }
                None => WorkbookSession::open_with(raw, config).map_err(|e| e.to_string()),
            }
        }
        _ => Ok(WorkbookSession::with_sheet_from(config)),
    }
}

fn sheets_open_blocking(
    bytes: Option<Vec<u8>>,
    filename: Option<String>,
    author: Option<String>,
) -> Result<Value, String> {
    let mut session = open_session_from_bytes(bytes, filename.as_deref())?;
    if session.workbook().sheets.is_empty() {
        session = WorkbookSession::with_sheet_from(default_config());
    }
    if let Some(ref who) = author {
        if !who.trim().is_empty() {
            session.set_author(Some(misty_sheets_model::Author {
                id: who.trim().to_string(),
                name: who.trim().to_string(),
            }));
        }
    }
    session.recalculate();
    let st = SheetSession {
        session,
        active_sheet: 0,
        revision: 1,
        author,
        clipboard: None,
    };
    let snap = snapshot::snapshot_of(&st);
    let session_id = format!("sheet_{}", uuid::Uuid::new_v4().simple());
    sessions()
        .lock()
        .map_err(|_| "Sheets engine lock poisoned".to_string())?
        .insert(session_id.clone(), st);
    Ok(json!({
        "sessionId": session_id,
        "snapshot": snap,
    }))
}

fn sheets_close_blocking(session_id: String) -> Result<(), String> {
    sessions()
        .lock()
        .map_err(|_| "Sheets engine lock poisoned".to_string())?
        .remove(&session_id);
    Ok(())
}

fn sheets_snapshot_blocking(session_id: String) -> Result<Value, String> {
    let guard = sessions()
        .lock()
        .map_err(|_| "Sheets engine lock poisoned".to_string())?;
    let st = guard
        .get(&session_id)
        .ok_or_else(|| "Spreadsheet session not found.".to_string())?;
    Ok(snapshot::snapshot_of(st))
}

fn sheets_action_blocking(
    session_id: String,
    action: String,
    payload: Value,
) -> Result<Value, String> {
    let mut guard = sessions()
        .lock()
        .map_err(|_| "Sheets engine lock poisoned".to_string())?;
    let st = guard
        .get_mut(&session_id)
        .ok_or_else(|| "Spreadsheet session not found.".to_string())?;
    let extra = actions::dispatch(st, &action, &payload)?;
    st.revision = st.revision.saturating_add(1);
    let snap = snapshot::snapshot_of(st);
    Ok(json!({
        "snapshot": snap,
        "extra": extra,
    }))
}

fn sheets_undo_blocking(session_id: String) -> Result<Value, String> {
    let mut guard = sessions()
        .lock()
        .map_err(|_| "Sheets engine lock poisoned".to_string())?;
    let st = guard
        .get_mut(&session_id)
        .ok_or_else(|| "Spreadsheet session not found.".to_string())?;
    if st.session.can_undo() {
        st.session.undo().map_err(|e| e.to_string())?;
        st.revision = st.revision.saturating_add(1);
    }
    Ok(json!({ "snapshot": snapshot::snapshot_of(st) }))
}

fn sheets_redo_blocking(session_id: String) -> Result<Value, String> {
    let mut guard = sessions()
        .lock()
        .map_err(|_| "Sheets engine lock poisoned".to_string())?;
    let st = guard
        .get_mut(&session_id)
        .ok_or_else(|| "Spreadsheet session not found.".to_string())?;
    if st.session.can_redo() {
        st.session.redo().map_err(|e| e.to_string())?;
        st.revision = st.revision.saturating_add(1);
    }
    Ok(json!({ "snapshot": snapshot::snapshot_of(st) }))
}

fn sheets_export_blocking(session_id: String, format: String) -> Result<Vec<u8>, String> {
    let guard = sessions()
        .lock()
        .map_err(|_| "Sheets engine lock poisoned".to_string())?;
    let st = guard
        .get(&session_id)
        .ok_or_else(|| "Spreadsheet session not found.".to_string())?;
    match format.to_ascii_lowercase().as_str() {
        "same" | "save" => st.session.save().map_err(|e| e.to_string()),
        "xlsx" => st
            .session
            .save_as(SessionFormat::Xlsx)
            .map_err(|e| e.to_string()),
        "xlsm" => st
            .session
            .save_as(SessionFormat::Xlsm)
            .map_err(|e| e.to_string()),
        "ods" => st
            .session
            .save_as(SessionFormat::Ods)
            .map_err(|e| e.to_string()),
        "csv" => st
            .session
            .save_as(SessionFormat::Delimited(b','))
            .map_err(|e| e.to_string()),
        "tsv" => st
            .session
            .save_as(SessionFormat::Delimited(b'\t'))
            .map_err(|e| e.to_string()),
        "psv" => st
            .session
            .save_as(SessionFormat::Delimited(b'|'))
            .map_err(|e| e.to_string()),
        "pdf" => st
            .session
            .export_pdf(st.active_sheet)
            .map_err(|e| e.to_string()),
        other => Err(format!("Unsupported export format: {other}")),
    }
}

async fn off_main<F, T>(f: F) -> Result<T, String>
where
    F: FnOnce() -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

fn person_window(webview: &tauri::Webview) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only Misty's own windows can do that.".into())
    }
}

#[tauri::command]
pub(crate) async fn sheets_open(
    webview: tauri::Webview,
    bytes: Option<Vec<u8>>,
    filename: Option<String>,
    author: Option<String>,
) -> Result<Value, String> {
    person_window(&webview)?;
    off_main(move || sheets_open_blocking(bytes, filename, author)).await
}

#[tauri::command]
pub(crate) async fn sheets_close(
    webview: tauri::Webview,
    session_id: String,
) -> Result<(), String> {
    person_window(&webview)?;
    off_main(move || sheets_close_blocking(session_id)).await
}

#[tauri::command]
pub(crate) async fn sheets_snapshot(
    webview: tauri::Webview,
    session_id: String,
) -> Result<Value, String> {
    person_window(&webview)?;
    off_main(move || sheets_snapshot_blocking(session_id)).await
}

#[tauri::command]
pub(crate) async fn sheets_action(
    webview: tauri::Webview,
    session_id: String,
    action: String,
    payload: Value,
) -> Result<Value, String> {
    person_window(&webview)?;
    off_main(move || sheets_action_blocking(session_id, action, payload)).await
}

#[tauri::command]
pub(crate) async fn sheets_undo(
    webview: tauri::Webview,
    session_id: String,
) -> Result<Value, String> {
    person_window(&webview)?;
    off_main(move || sheets_undo_blocking(session_id)).await
}

#[tauri::command]
pub(crate) async fn sheets_redo(
    webview: tauri::Webview,
    session_id: String,
) -> Result<Value, String> {
    person_window(&webview)?;
    off_main(move || sheets_redo_blocking(session_id)).await
}

#[tauri::command]
pub(crate) async fn sheets_export(
    webview: tauri::Webview,
    session_id: String,
    format: String,
) -> Result<Vec<u8>, String> {
    person_window(&webview)?;
    off_main(move || sheets_export_blocking(session_id, format)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_edit_formula_undo_and_export() {
        let opened = sheets_open_blocking(None, None, Some("Tester".into())).expect("open blank");
        let sid = opened["sessionId"].as_str().unwrap().to_string();

        sheets_action_blocking(
            sid.clone(),
            "setCells".into(),
            json!({
                "edits": [
                    { "row": 0, "col": 0, "input": "10" },
                    { "row": 1, "col": 0, "input": "25" },
                    { "row": 2, "col": 0, "input": "=SUM(A1:A2)" }
                ]
            }),
        )
        .expect("set cells");

        let snap = sheets_snapshot_blocking(sid.clone()).expect("snapshot");
        assert_eq!(snap["cells"]["2:0"]["display"].as_str(), Some("35"));
        assert_eq!(snap["cells"]["2:0"]["isFormula"].as_bool(), Some(true));

        let xlsx = sheets_export_blocking(sid.clone(), "xlsx".into()).expect("export xlsx");
        assert!(xlsx.len() > 100);
        let csv = sheets_export_blocking(sid.clone(), "csv".into()).expect("export csv");
        assert!(String::from_utf8_lossy(&csv).contains("35"));
        let psv = sheets_export_blocking(sid.clone(), "psv".into()).expect("export psv");
        assert!(String::from_utf8_lossy(&psv).contains("35"));

        let undone = sheets_undo_blocking(sid.clone()).expect("undo");
        assert!(undone["snapshot"]["cells"]["2:0"].is_null());

        let redone = sheets_redo_blocking(sid.clone()).expect("redo");
        assert_eq!(
            redone["snapshot"]["cells"]["2:0"]["display"].as_str(),
            Some("35")
        );

        sheets_close_blocking(sid).expect("close");
    }

    #[test]
    fn autofilter_cf_validation_sort_and_goal_seek() {
        let opened = sheets_open_blocking(None, None, Some("Tester".into())).expect("open");
        let sid = opened["sessionId"].as_str().unwrap().to_string();

        sheets_action_blocking(
            sid.clone(),
            "setCells".into(),
            json!({
                "edits": [
                    { "row": 0, "col": 0, "input": "Category" },
                    { "row": 0, "col": 1, "input": "Amount" },
                    { "row": 1, "col": 0, "input": "Food" },
                    { "row": 1, "col": 1, "input": "50" },
                    { "row": 2, "col": 0, "input": "Travel" },
                    { "row": 2, "col": 1, "input": "200" },
                    { "row": 3, "col": 0, "input": "Food" },
                    { "row": 3, "col": 1, "input": "75" }
                ]
            }),
        )
        .expect("seed");

        // AutoFilter + filter by Food
        sheets_action_blocking(
            sid.clone(),
            "toggleAutoFilter".into(),
            json!({ "r1": 0, "c1": 0, "r2": 3, "c2": 1 }),
        )
        .expect("toggle filter");
        let col_vals = sheets_action_blocking(
            sid.clone(),
            "getFilterColumnValues".into(),
            json!({ "col": 0 }),
        )
        .expect("col values");
        assert_eq!(col_vals["extra"]["items"].as_array().unwrap().len(), 2);

        let filtered = sheets_action_blocking(
            sid.clone(),
            "setFilterColumn".into(),
            json!({ "col": 0, "values": ["Food"] }),
        )
        .expect("set filter");
        assert_eq!(
            filtered["snapshot"]["filterHiddenRows"].as_array().unwrap(),
            &vec![json!(2)]
        );

        sheets_action_blocking(sid.clone(), "clearAllFilters".into(), json!({}))
            .expect("clear filters");

        // Conditional formatting
        let cf_res = sheets_action_blocking(
            sid.clone(),
            "addCfRule".into(),
            json!({
                "r1": 1, "c1": 1, "r2": 3, "c2": 1,
                "ruleType": "greaterThan",
                "value1": 100.0,
                "fill": "#FFCCCC",
                "bold": true
            }),
        )
        .expect("add cf");
        assert_eq!(
            cf_res["snapshot"]["cells"]["2:1"]["cf"]["fill"].as_str(),
            Some("#FFCCCC")
        );
        assert!(cf_res["snapshot"]["cells"]["1:1"]["cf"].is_null());

        // Data validation
        sheets_action_blocking(
            sid.clone(),
            "setDataValidation".into(),
            json!({
                "r1": 5, "c1": 0, "r2": 5, "c2": 0,
                "kind": "list",
                "values": ["Open", "Closed"]
            }),
        )
        .expect("set dv");
        assert!(sheets_action_blocking(
            sid.clone(),
            "setCell".into(),
            json!({ "row": 5, "col": 0, "input": "Invalid" })
        )
        .is_err());
        sheets_action_blocking(
            sid.clone(),
            "setCell".into(),
            json!({ "row": 5, "col": 0, "input": "Open" }),
        )
        .expect("valid dv");

        // Goal seek: B8 = 2, B9 = =B8*B8 -> target 25 => B8 = 5
        sheets_action_blocking(
            sid.clone(),
            "setCells".into(),
            json!({
                "edits": [
                    { "row": 7, "col": 1, "input": "2" },
                    { "row": 8, "col": 1, "input": "=B8*B8" }
                ]
            }),
        )
        .expect("seed goal seek");
        let gs = sheets_action_blocking(
            sid.clone(),
            "goalSeek".into(),
            json!({ "setRow": 8, "setCol": 1, "changeRow": 7, "changeCol": 1, "target": 25.0 }),
        )
        .expect("goal seek");
        assert_eq!(gs["extra"]["converged"].as_bool(), Some(true));
        let solved = gs["extra"]["input"].as_f64().unwrap();
        assert!((solved - 5.0).abs() < 0.01);

        // Chart + Pivot
        let ch = sheets_action_blocking(
            sid.clone(),
            "createChart".into(),
            json!({ "r1": 0, "c1": 0, "r2": 3, "c2": 1, "kind": "column", "title": "Spend" }),
        )
        .expect("create chart");
        assert_eq!(ch["snapshot"]["charts"].as_array().unwrap().len(), 1);
        assert_eq!(
            ch["snapshot"]["charts"][0]["series"][0]["values"]
                .as_array()
                .unwrap()
                .len(),
            3
        );

        let pv = sheets_action_blocking(
            sid.clone(),
            "createPivot".into(),
            json!({
                "r1": 0, "c1": 0, "r2": 3, "c2": 1,
                "anchorRow": 0, "anchorCol": 4,
                "rows": [0],
                "values": [{ "field": 1, "aggregate": "sum" }]
            }),
        )
        .expect("create pivot");
        assert_eq!(pv["snapshot"]["pivots"].as_array().unwrap().len(), 1);

        // Formula shift on fillRange
        sheets_action_blocking(
            sid.clone(),
            "setCell".into(),
            json!({ "row": 1, "col": 2, "input": "=B2*2" }),
        )
        .expect("set formula");
        let filled = sheets_action_blocking(
            sid.clone(),
            "fillRange".into(),
            json!({ "srcR1": 1, "srcC1": 2, "srcR2": 1, "srcC2": 2, "dstR1": 1, "dstC1": 2, "dstR2": 3, "dstC2": 2 }),
        )
        .expect("fill formula");
        assert_eq!(
            filled["snapshot"]["cells"]["2:2"]["display"].as_str(),
            Some("400")
        );
        assert_eq!(
            filled["snapshot"]["cells"]["3:2"]["display"].as_str(),
            Some("150")
        );

        // Trace precedents & function catalog
        let tr = sheets_action_blocking(
            sid.clone(),
            "tracePrecedents".into(),
            json!({ "row": 1, "col": 2 }),
        )
        .expect("trace");
        assert!(!tr["extra"]["arrows"].as_array().unwrap().is_empty());

        let fns = sheets_action_blocking(sid.clone(), "listFunctions".into(), json!({}))
            .expect("list functions");
        assert!(fns["extra"]["functions"].as_array().unwrap().len() > 400);

        // Formula-based conditional formatting live evaluation
        let expr_cf = sheets_action_blocking(
            sid.clone(),
            "addCfRule".into(),
            json!({
                "r1": 1, "c1": 0, "r2": 3, "c2": 1,
                "ruleType": "expression",
                "text": "=$B2>=200",
                "fill": "#DDEEFF",
                "bold": true
            }),
        )
        .expect("add formula cf");
        assert_eq!(
            expr_cf["snapshot"]["cells"]["2:0"]["cf"]["fill"].as_str(),
            Some("#DDEEFF")
        );

        // Sticky Note vs Threaded Comment
        let note_res = sheets_action_blocking(
            sid.clone(),
            "setComment".into(),
            json!({ "row": 0, "col": 0, "text": "Plain sticky note", "isNote": true }),
        )
        .expect("set note");
        assert_eq!(
            note_res["snapshot"]["comments"][0]["isNote"].as_bool(),
            Some(true)
        );

        let thread_res = sheets_action_blocking(
            sid.clone(),
            "setComment".into(),
            json!({ "row": 0, "col": 1, "text": "Threaded review", "isNote": false }),
        )
        .expect("set thread");
        let thread = thread_res["snapshot"]["comments"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["col"] == 1)
            .unwrap();
        assert_eq!(thread["isNote"].as_bool(), Some(false));

        // Rich HTML paste + multi-range applyStyle
        let rich = sheets_action_blocking(
            sid.clone(),
            "pasteRichCells".into(),
            json!({
                "startRow": 10, "startCol": 0,
                "cells": [
                    { "dRow": 0, "dCol": 0, "text": "Header", "bold": true, "fillColor": "#EEEEEE" },
                    { "dRow": 0, "dCol": 1, "text": "42", "italic": true }
                ]
            }),
        )
        .expect("paste rich");
        assert_eq!(
            rich["snapshot"]["cells"]["10:0"]["style"]["bold"].as_bool(),
            Some(true)
        );
        assert_eq!(
            rich["snapshot"]["cells"]["10:1"]["display"].as_str(),
            Some("42")
        );

        let multi = sheets_action_blocking(
            sid.clone(),
            "applyStyle".into(),
            json!({
                "ranges": [
                    { "r1": 10, "c1": 0, "r2": 10, "c2": 0 },
                    { "r1": 10, "c1": 1, "r2": 10, "c2": 1 }
                ],
                "patch": { "underline": true }
            }),
        )
        .expect("multi style");
        assert_eq!(
            multi["snapshot"]["cells"]["10:0"]["style"]["underline"].as_bool(),
            Some(true)
        );
        assert_eq!(
            multi["snapshot"]["cells"]["10:1"]["style"]["underline"].as_bool(),
            Some(true)
        );

        sheets_close_blocking(sid).expect("close");
    }
}
