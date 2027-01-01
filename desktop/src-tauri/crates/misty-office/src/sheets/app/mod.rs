mod actions;
pub mod address;
mod data_actions;
mod edit_actions;
mod objects_actions;
#[cfg(feature = "phone")]
pub(crate) mod phone;
mod print_actions;
mod snapshot;
mod workbook_actions;

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::sheets::model::{Cell, Style, Underline};
use crate::sheets::sdk::{Environment, SessionConfig, SessionFormat, WorkbookSession};
use serde_json::{Value, json};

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
    /// For a cut, how many edits the workbook had had by then.
    pub(super) cut_at: Option<u64>,
    pub(super) cells: Vec<CopiedCell>,
}

pub(super) struct SheetSession {
    pub(super) session: WorkbookSession,
    pub(super) active_sheet: usize,
    pub(super) revision: u32,
    pub(super) author: Option<String>,
    pub(super) clipboard: Option<CopiedBlock>,
    /// Sizes for the lines a file gives none, by sheet.
    #[cfg(feature = "phone")]
    pub(super) fitted: Vec<phone::Fitted>,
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
    if v { Some(Underline::Single) } else { None }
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

pub fn open(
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
            session.set_author(Some(crate::sheets::model::Author {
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
        #[cfg(feature = "phone")]
        fitted: Vec::new(),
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

pub fn close(session_id: String) -> Result<(), String> {
    sessions()
        .lock()
        .map_err(|_| "Sheets engine lock poisoned".to_string())?
        .remove(&session_id);
    Ok(())
}

pub fn snapshot(session_id: String) -> Result<Value, String> {
    let guard = sessions()
        .lock()
        .map_err(|_| "Sheets engine lock poisoned".to_string())?;
    let st = guard
        .get(&session_id)
        .ok_or_else(|| "Spreadsheet session not found.".to_string())?;
    Ok(snapshot::snapshot_of(st))
}

/// Reads cells from a specific sheet (by name or index; unknown names are refused)
/// and optional A1 `range`.
pub fn read(
    session_id: String,
    sheet: Option<Value>,
    range: Option<String>,
) -> Result<Value, String> {
    let guard = sessions()
        .lock()
        .map_err(|_| "Sheets engine lock poisoned".to_string())?;
    let st = guard
        .get(&session_id)
        .ok_or_else(|| "Spreadsheet session not found.".to_string())?;
    let mut payload = serde_json::Map::new();
    if let Some(sh) = sheet {
        payload.insert("sheet".into(), sh);
    }
    if let Some(rng) = range {
        payload.insert("range".into(), Value::String(rng));
    }
    let val = Value::Object(payload);
    let sidx = address::resolve_sheet_idx(st, &val)?;
    address::read_sheet_range(st, sidx, &val)
}

pub fn action(session_id: String, action: String, payload: Value) -> Result<Value, String> {
    let trimmed = action.trim();
    if trimmed.is_empty() {
        return Err("Missing sheets action name.".to_string());
    }
    let mut guard = sessions()
        .lock()
        .map_err(|_| "Sheets engine lock poisoned".to_string())?;
    let st = guard
        .get_mut(&session_id)
        .ok_or_else(|| "Spreadsheet session not found.".to_string())?;
    let edits_before = st.session.edits_applied();
    let active_before = st.active_sheet;
    let extra = actions::dispatch(st, trimmed, &payload)?;
    let mutated = st.session.edits_applied() != edits_before
        || st.active_sheet != active_before
        || extra
            .get("changed")
            .and_then(Value::as_bool)
            .unwrap_or(false);
    if mutated {
        st.revision = st.revision.saturating_add(1);
    }
    let count = extra
        .get("count")
        .or_else(|| extra.get("replaced"))
        .and_then(Value::as_u64)
        .unwrap_or(u64::from(mutated)) as usize;
    let ids = extra
        .get("id")
        .and_then(Value::as_u64)
        .map(|id| vec![json!(id)])
        .unwrap_or_default();
    let snap = snapshot::snapshot_of(st);
    Ok(json!({
        "snapshot": snap,
        "extra": extra,
        "changed": mutated,
        "count": count,
        "ids": ids,
    }))
}

pub fn undo(session_id: String) -> Result<Value, String> {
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

pub fn redo(session_id: String) -> Result<Value, String> {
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

pub fn export(session_id: String, format: String) -> Result<Vec<u8>, String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_edit_formula_undo_and_export() {
        let opened = open(None, None, Some("Tester".into())).expect("open blank");
        let sid = opened["sessionId"].as_str().unwrap().to_string();

        action(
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

        let snap = snapshot(sid.clone()).expect("snapshot");
        assert_eq!(snap["cells"]["2:0"]["display"].as_str(), Some("35"));
        assert_eq!(snap["cells"]["2:0"]["isFormula"].as_bool(), Some(true));

        let xlsx = export(sid.clone(), "xlsx".into()).expect("export xlsx");
        assert!(xlsx.len() > 100);
        let csv = export(sid.clone(), "csv".into()).expect("export csv");
        assert!(String::from_utf8_lossy(&csv).contains("35"));
        let psv = export(sid.clone(), "psv".into()).expect("export psv");
        assert!(String::from_utf8_lossy(&psv).contains("35"));

        let undone = undo(sid.clone()).expect("undo");
        assert!(undone["snapshot"]["cells"]["2:0"].is_null());

        let redone = redo(sid.clone()).expect("redo");
        assert_eq!(
            redone["snapshot"]["cells"]["2:0"]["display"].as_str(),
            Some("35")
        );

        close(sid).expect("close");
    }

    #[test]
    fn a_protected_sheet_keeps_its_locked_cells() {
        let opened = open(None, None, None).expect("open");
        let sid = opened["sessionId"].as_str().unwrap().to_string();
        let act = |name: &str, payload: Value| action(sid.clone(), name.into(), payload);
        act("setCell", json!({ "row": 5, "col": 0, "input": "5" })).unwrap();
        let open_cell = json!({ "r1": 8, "c1": 0, "patch": { "locked": false } });
        act("applyStyle", open_cell).unwrap();
        act("copyRange", json!({ "r1": 5, "c1": 0, "cut": true })).unwrap();
        {
            let mut guard = sessions().lock().unwrap();
            let book = guard.get_mut(&sid).unwrap().session.workbook_mut();
            let mut protection = crate::sheets::model::SheetProtection::default();
            protection.attrs.insert("sheet".into(), "1".into());
            book.sheets[0].protection = Some(protection);
        }
        for (name, payload) in [
            ("setCell", json!({ "row": 5, "col": 0, "input": "6" })),
            ("clearRange", json!({ "r1": 5, "c1": 0 })),
            ("pasteSpecial", json!({ "startRow": 5, "startCol": 0 })),
            // The cell it goes to is open, but the one it is cut from is not.
            ("pasteSpecial", json!({ "startRow": 8, "startCol": 0 })),
            (
                "pasteGrid",
                json!({ "startRow": 5, "startCol": 0, "rows": [["6"]] }),
            ),
            (
                "fillRange",
                json!({ "srcR1": 5, "srcC1": 0, "dstR1": 5, "dstC1": 0, "dstR2": 7 }),
            ),
            (
                "sortRangeMulti",
                json!({ "r1": 4, "c1": 0, "r2": 5, "c2": 0 }),
            ),
        ] {
            assert!(act(name, payload).is_err(), "{name}");
        }
        let pasted = json!({ "startRow": 8, "startCol": 0, "rows": [["8"]] });
        let snap = act("pasteGrid", pasted).unwrap()["snapshot"].take();
        assert_eq!(snap["cells"]["5:0"]["display"], "5");
        assert_eq!(snap["cells"]["8:0"]["display"], "8");
        close(sid).unwrap();
    }

    #[test]
    fn autofilter_cf_validation_sort_and_goal_seek() {
        let opened = open(None, None, Some("Tester".into())).expect("open");
        let sid = opened["sessionId"].as_str().unwrap().to_string();

        action(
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
        action(
            sid.clone(),
            "toggleAutoFilter".into(),
            json!({ "r1": 0, "c1": 0, "r2": 3, "c2": 1 }),
        )
        .expect("toggle filter");
        let col_vals = action(
            sid.clone(),
            "getFilterColumnValues".into(),
            json!({ "col": 0 }),
        )
        .expect("col values");
        assert_eq!(col_vals["extra"]["items"].as_array().unwrap().len(), 2);

        let filtered = action(
            sid.clone(),
            "setFilterColumn".into(),
            json!({ "col": 0, "values": ["Food"] }),
        )
        .expect("set filter");
        assert_eq!(
            filtered["snapshot"]["filterHiddenRows"].as_array().unwrap(),
            &vec![json!(2)]
        );

        action(sid.clone(), "clearAllFilters".into(), json!({})).expect("clear filters");

        // Conditional formatting
        let cf_res = action(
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

        action(
            sid.clone(),
            "setDataValidation".into(),
            json!({
                "r1": 5, "c1": 0, "r2": 5, "c2": 0,
                "kind": "list",
                "values": ["Open", "Closed"]
            }),
        )
        .expect("set dv");
        assert!(
            action(
                sid.clone(),
                "setCell".into(),
                json!({ "row": 5, "col": 0, "input": "Invalid" })
            )
            .is_err()
        );
        action(
            sid.clone(),
            "setCell".into(),
            json!({ "row": 5, "col": 0, "input": "Open" }),
        )
        .expect("valid dv");

        // Goal seek: B8 = 2, B9 = =B8*B8 -> target 25 => B8 = 5
        action(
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
        let gs = action(
            sid.clone(),
            "goalSeek".into(),
            json!({ "setRow": 8, "setCol": 1, "changeRow": 7, "changeCol": 1, "target": 25.0 }),
        )
        .expect("goal seek");
        assert_eq!(gs["extra"]["converged"].as_bool(), Some(true));
        let solved = gs["extra"]["input"].as_f64().unwrap();
        assert!((solved - 5.0).abs() < 0.01);

        // Chart + Pivot
        let ch = action(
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

        let pv = action(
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
        action(
            sid.clone(),
            "setCell".into(),
            json!({ "row": 1, "col": 2, "input": "=B2*2" }),
        )
        .expect("set formula");
        let filled = action(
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
        let tr = action(
            sid.clone(),
            "tracePrecedents".into(),
            json!({ "row": 1, "col": 2 }),
        )
        .expect("trace");
        assert!(!tr["extra"]["arrows"].as_array().unwrap().is_empty());

        let fns = action(sid.clone(), "listFunctions".into(), json!({})).expect("list functions");
        assert!(fns["extra"]["functions"].as_array().unwrap().len() > 400);

        // Formula-based conditional formatting live evaluation
        let expr_cf = action(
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
        let note_res = action(
            sid.clone(),
            "setComment".into(),
            json!({ "row": 0, "col": 0, "text": "Plain sticky note", "isNote": true }),
        )
        .expect("set note");
        assert_eq!(
            note_res["snapshot"]["comments"][0]["isNote"].as_bool(),
            Some(true)
        );

        let thread_res = action(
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
        let rich = action(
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

        let multi = action(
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

        close(sid).expect("close");
    }

    #[test]
    fn sheets_refuses_unknown_tab_invalid_ranges_preserves_sort_headers_and_uses_stable_chart_ids()
    {
        let opened = open(None, None, Some("Tester".into())).unwrap();
        let sid = opened["sessionId"].as_str().unwrap().to_string();

        // Unknown tab name MUST error instead of silently defaulting to tab 0!
        assert!(
            action(
                sid.clone(),
                "setCell".into(),
                json!({ "sheet": "DoesNotExist", "cell": "A1", "input": "oops" })
            )
            .is_err()
        );
        assert!(read(sid.clone(), Some(json!("GhostTab")), None).is_err());

        // Invalid cell/range addresses MUST error!
        assert!(
            action(
                sid.clone(),
                "setCell".into(),
                json!({ "cell": "A0", "input": "bad" })
            )
            .is_err()
        );
        assert!(
            action(
                sid.clone(),
                "clearRange".into(),
                json!({ "range": "A1:B2:C3" })
            )
            .is_err()
        );
        assert!(read(sid.clone(), None, Some("INVALID_RANGE".into())).is_err());

        // Seed header + unsorted rows via A1 cell addresses.
        action(
            sid.clone(),
            "setCells".into(),
            json!({
                "edits": [
                    { "cell": "A1", "input": "Name" },
                    { "cell": "B1", "input": "Score" },
                    { "cell": "A2", "input": "Zoe" },
                    { "cell": "B2", "input": "10" },
                    { "cell": "A3", "input": "Amy" },
                    { "cell": "B3", "input": "30" },
                    { "cell": "A4", "input": "Bob" },
                    { "cell": "B4", "input": "20" }
                ]
            }),
        )
        .unwrap();

        // `read` honors `range` strictly (only B1:B3 returned, not A1 or row 4).
        let sub = read(sid.clone(), None, Some("B1:B3".into())).unwrap();
        assert_eq!(sub["range"], "B1:B3");
        assert_eq!(sub["rows"], json!([["Score"], ["10"], ["30"]]));
        assert!(sub["cells"].get("A1").is_none());

        // `sortRange` / `sort` passes `hasHeaders` via `sortRangeMulti` — header stays at A1!
        action(
            sid.clone(),
            "sortRange".into(),
            json!({ "range": "A1:B4", "col": "A", "ascending": true, "hasHeaders": true }),
        )
        .unwrap();
        let after_sort = read(sid.clone(), None, Some("A1:B4".into())).unwrap();
        assert_eq!(
            after_sort["rows"],
            json!([
                ["Name", "Score"],
                ["Amy", "30"],
                ["Bob", "20"],
                ["Zoe", "10"]
            ])
        );

        // Chart lookup by stable ID (and missing ID errors instead of no-op).
        let c1 = action(
            sid.clone(),
            "createChart".into(),
            json!({ "range": "A1:B4", "kind": "column", "title": "First" }),
        )
        .unwrap();
        let id1 = c1["extra"]["id"].as_u64().unwrap();
        let c2 = action(
            sid.clone(),
            "createChart".into(),
            json!({ "range": "A1:B4", "kind": "line", "title": "Second" }),
        )
        .unwrap();
        let id2 = c2["extra"]["id"].as_u64().unwrap();

        // Deleting chart 1 shifts array indices, yet chart 2 is still updated/deleted by stable ID!
        action(sid.clone(), "deleteChart".into(), json!({ "id": id1 })).unwrap();
        assert!(action(sid.clone(), "deleteChart".into(), json!({ "id": id1 })).is_err());
        assert!(
            action(
                sid.clone(),
                "updateChart".into(),
                json!({ "id": 9999, "title": "X" })
            )
            .is_err()
        );
        let upd = action(
            sid.clone(),
            "updateChart".into(),
            json!({ "id": id2, "title": "Updated Second" }),
        )
        .unwrap();
        assert_eq!(upd["snapshot"]["charts"][0]["title"], "Updated Second");

        // `replace` honors `all: false` vs `all: true`.
        action(
            sid.clone(),
            "setCells".into(),
            json!({
                "edits": [
                    { "cell": "D1", "input": "foo one" },
                    { "cell": "D2", "input": "foo two" },
                    { "cell": "D3", "input": "foo three" }
                ]
            }),
        )
        .unwrap();
        let one = action(
            sid.clone(),
            "replace".into(),
            json!({ "query": "foo", "replacement": "bar", "all": false }),
        )
        .unwrap();
        assert_eq!(one["extra"]["replaced"], 1);
        let rest = action(
            sid.clone(),
            "replace".into(),
            json!({ "query": "foo", "replacement": "bar", "all": true }),
        )
        .unwrap();
        assert_eq!(rest["extra"]["replaced"], 2);

        close(sid).unwrap();
    }
}
