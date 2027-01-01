use std::collections::BTreeSet;

use crate::sheets::formula::stored::Origin;
use crate::sheets::model::{
    AutoFilter, CellComment, CellRange, CellRef, CellValue, CommentReply, DefinedName, Hyperlink,
    Id, Sheet, SheetId, SheetProtection, SheetVisibility,
};
use crate::sheets::sdk::CalculationMode;
use crate::sheets::transaction::Operation;
use serde_json::{Value, json};

use super::actions::{capture_meta, range_args, u32_arg, usize_arg};
use super::address::{checked_range_args, parse_col_spec};
use super::data_actions::dispatch_data;
use super::{SheetSession, clean_hex};

pub(super) fn dispatch_workbook(
    st: &mut SheetSession,
    sidx: usize,
    action: &str,
    p: &Value,
) -> Result<Value, String> {
    match action {
        "addSheet" => {
            let wb = st.session.workbook();
            let existing: BTreeSet<String> = wb
                .sheets
                .iter()
                .map(|s| s.name.to_ascii_lowercase())
                .collect();
            let name = p
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    let mut n = wb.sheets.len() + 1;
                    while existing.contains(&format!("sheet{n}")) {
                        n += 1;
                    }
                    format!("Sheet{n}")
                });
            let next_id = Id::new(uuid::Uuid::new_v4().as_u128().max(1)).expect("non-zero id");
            let idx = wb.sheets.len();
            let sheet = Sheet::new(SheetId(next_id), name);
            st.session
                .edit(Operation::InsertSheet {
                    index: idx,
                    sheet: Box::new(sheet),
                })
                .map_err(|e| e.to_string())?;
            st.active_sheet = idx;
            st.session.set_active_sheet(idx);
            Ok(Value::Null)
        }
        "renameSheet" => {
            let idx = usize_arg(p, "index", sidx);
            let name = p
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Sheet name cannot be empty.".to_string())?
                .to_string();
            st.session
                .edit(Operation::RenameSheet { index: idx, name })
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "deleteSheet" => {
            let idx = usize_arg(p, "index", sidx);
            if st.session.workbook().sheets.len() <= 1 {
                return Err("A workbook must have at least one sheet.".to_string());
            }
            st.session
                .edit(Operation::RemoveSheet { index: idx })
                .map_err(|e| e.to_string())?;
            let new_len = st.session.workbook().sheets.len();
            st.active_sheet = st.active_sheet.min(new_len.saturating_sub(1));
            st.session.set_active_sheet(st.active_sheet);
            Ok(Value::Null)
        }
        "duplicateSheet" => {
            let idx = usize_arg(p, "index", sidx);
            let wb = st.session.workbook();
            let mut copy = wb
                .sheets
                .get(idx)
                .cloned()
                .ok_or_else(|| "Sheet not found.".to_string())?;
            let next_id = Id::new(uuid::Uuid::new_v4().as_u128().max(1)).expect("non-zero id");
            copy.id = SheetId(next_id);
            let base = copy.name.clone();
            let existing: BTreeSet<String> = wb
                .sheets
                .iter()
                .map(|s| s.name.to_ascii_lowercase())
                .collect();
            let mut n = 2usize;
            let mut candidate = format!("{base} ({n})");
            while existing.contains(&candidate.to_ascii_lowercase()) {
                n += 1;
                candidate = format!("{base} ({n})");
            }
            copy.name = candidate;
            let insert_at = idx + 1;
            st.session
                .edit(Operation::InsertSheet {
                    index: insert_at,
                    sheet: Box::new(copy),
                })
                .map_err(|e| e.to_string())?;
            st.active_sheet = insert_at;
            st.session.set_active_sheet(insert_at);
            Ok(Value::Null)
        }
        "moveSheet" => {
            let from = usize_arg(p, "from", sidx);
            let to = usize_arg(p, "to", sidx);
            st.session
                .edit(Operation::MoveSheet { from, to })
                .map_err(|e| e.to_string())?;
            st.active_sheet = to;
            st.session.set_active_sheet(to);
            Ok(Value::Null)
        }
        "setTabColor" => {
            let idx = usize_arg(p, "index", sidx);
            let color = p.get("color").and_then(Value::as_str).and_then(clean_hex);
            st.session
                .edit(Operation::SetTabColor { sheet: idx, color })
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "setSheetVisibility" => {
            let idx = usize_arg(p, "index", sidx);
            let hidden = p.get("hidden").and_then(Value::as_bool).unwrap_or(false);
            let visible_count = st
                .session
                .workbook()
                .sheets
                .iter()
                .filter(|s| s.visibility == SheetVisibility::Visible)
                .count();
            if hidden && visible_count <= 1 {
                return Err("At least one sheet must remain visible.".to_string());
            }
            let mut meta = capture_meta(st, idx)?;
            meta.visibility = if hidden {
                SheetVisibility::Hidden
            } else {
                SheetVisibility::Visible
            };
            st.session
                .edit(Operation::set_sheet_metadata(idx, meta))
                .map_err(|e| e.to_string())?;
            if hidden && idx == st.active_sheet {
                if let Some(next_vis) = st
                    .session
                    .workbook()
                    .sheets
                    .iter()
                    .position(|s| s.visibility == SheetVisibility::Visible)
                {
                    st.active_sheet = next_vis;
                    st.session.set_active_sheet(next_vis);
                }
            }
            Ok(Value::Null)
        }
        "setFreeze" => {
            let rows = u32_arg(p, "rows", 0);
            let cols = u32_arg(p, "cols", 0);
            let mut meta = capture_meta(st, sidx)?;
            meta.view.frozen_rows = rows;
            meta.view.frozen_cols = cols;
            st.session
                .edit(Operation::set_sheet_metadata(sidx, meta))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "setView" => {
            let mut meta = capture_meta(st, sidx)?;
            if let Some(v) = p.get("hideGridlines").and_then(Value::as_bool) {
                meta.view.hide_gridlines = v;
            }
            if let Some(v) = p.get("hideHeaders").and_then(Value::as_bool) {
                meta.view.hide_headers = v;
            }
            if let Some(v) = p.get("showFormulas").and_then(Value::as_bool) {
                meta.view.show_formulas = v;
            }
            st.session
                .edit(Operation::set_sheet_metadata(sidx, meta))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "sortRange" | "sort" => {
            let (r1, c1, r2, c2) = checked_range_args(p)?;
            // Preserve header row by default unless caller explicitly sets `hasHeaders: false`.
            let has_headers = p.get("hasHeaders").and_then(Value::as_bool).unwrap_or(true);
            let keys = if let Some(arr) = p.get("keys").and_then(Value::as_array) {
                Value::Array(arr.clone())
            } else {
                let col = match p.get("col").filter(|v| !v.is_null()) {
                    Some(v) => parse_col_spec(v)?,
                    None => c1,
                };
                let asc = p.get("ascending").and_then(Value::as_bool).unwrap_or(true);
                json!([{ "col": col, "ascending": asc }])
            };
            let multi = json!({
                "r1": r1, "c1": c1, "r2": r2, "c2": c2,
                "hasHeaders": has_headers,
                "keys": keys,
            });
            dispatch_data(st, sidx, "sortRangeMulti", &multi)
                .unwrap_or_else(|| Err("sortRangeMulti unavailable.".to_string()))
        }
        "toggleAutoFilter" => {
            let (r1, c1, r2, c2) = range_args(p);
            let mut meta = capture_meta(st, sidx)?;
            if meta.auto_filter.is_some() {
                meta.auto_filter = None;
                meta.filter_hidden.clear();
            } else {
                // If single cell selected, expand to contiguous used block
                let (fr1, fc1, fr2, fc2) = if r1 == r2 && c1 == c2 {
                    let sh = &st.session.workbook().sheets[sidx];
                    let max_r = sh.cells.last_row().unwrap_or(r1);
                    let max_c = sh.cells.last_col_in_rows(0, max_r).unwrap_or(c1);
                    (r1, c1, max_r.max(r1), max_c.max(c1))
                } else {
                    (r1, c1, r2, c2)
                };
                meta.auto_filter = Some(AutoFilter {
                    range: CellRange::new(CellRef::new(fr1, fc1), CellRef::new(fr2, fc2)),
                    rules: Default::default(),
                });
            }
            st.session
                .edit(Operation::set_sheet_metadata(sidx, meta))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "setComment" => {
            let row = u32_arg(p, "row", 0);
            let col = u32_arg(p, "col", 0);
            let is_note = p.get("isNote").and_then(Value::as_bool).unwrap_or(false);
            let text = p
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let mut meta = capture_meta(st, sidx)?;
            let at = CellRef::new(row, col);
            meta.comments.retain(|c| c.at != at);
            if !text.is_empty() {
                if is_note {
                    meta.comments
                        .push(CellComment::note(at, text, st.author.clone()));
                } else {
                    let created = p
                        .get("created")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| chrono::Utc::now().to_rfc3339());
                    meta.comments.push(CellComment {
                        at,
                        text,
                        author: st.author.clone(),
                        created: Some(created),
                        resolved: false,
                        replies: Vec::new(),
                    });
                }
            }
            st.session
                .edit(Operation::set_sheet_metadata(sidx, meta))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "replyComment" => {
            let row = u32_arg(p, "row", 0);
            let col = u32_arg(p, "col", 0);
            let text = p
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if text.is_empty() {
                return Ok(Value::Null);
            }
            let mut meta = capture_meta(st, sidx)?;
            let at = CellRef::new(row, col);
            if let Some(c) = meta.comments.iter_mut().find(|c| c.at == at) {
                c.replies.push(CommentReply {
                    author: st.author.clone(),
                    text,
                    created: None,
                });
                st.session
                    .edit(Operation::set_sheet_metadata(sidx, meta))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Value::Null)
        }
        "resolveComment" => {
            let row = u32_arg(p, "row", 0);
            let col = u32_arg(p, "col", 0);
            let resolved = p.get("resolved").and_then(Value::as_bool).unwrap_or(true);
            let mut meta = capture_meta(st, sidx)?;
            let at = CellRef::new(row, col);
            if let Some(c) = meta.comments.iter_mut().find(|c| c.at == at) {
                c.resolved = resolved;
                st.session
                    .edit(Operation::set_sheet_metadata(sidx, meta))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Value::Null)
        }
        "deleteComment" => {
            let row = u32_arg(p, "row", 0);
            let col = u32_arg(p, "col", 0);
            let mut meta = capture_meta(st, sidx)?;
            let at = CellRef::new(row, col);
            meta.comments.retain(|c| c.at != at);
            st.session
                .edit(Operation::set_sheet_metadata(sidx, meta))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "setHyperlink" => {
            let (r1, c1, r2, c2) = range_args(p);
            let target = p
                .get("target")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let location = p
                .get("location")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let tooltip = p
                .get("tooltip")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let mut meta = capture_meta(st, sidx)?;
            let range = CellRange::new(CellRef::new(r1, c1), CellRef::new(r2, c2));
            meta.hyperlinks.retain(|h| h.range != range);
            if target.is_some() || location.is_some() {
                meta.hyperlinks.push(Hyperlink {
                    range,
                    target,
                    location,
                    tooltip,
                    display: None,
                });
            }
            st.session
                .edit(Operation::set_sheet_metadata(sidx, meta))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "deleteHyperlink" => {
            let row = u32_arg(p, "row", 0);
            let col = u32_arg(p, "col", 0);
            let mut meta = capture_meta(st, sidx)?;
            meta.hyperlinks.retain(|h| {
                !(row >= h.range.start.row
                    && row <= h.range.end.row
                    && col >= h.range.start.col
                    && col <= h.range.end.col)
            });
            st.session
                .edit(Operation::set_sheet_metadata(sidx, meta))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "setDefinedName" => {
            let name = p
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Name cannot be empty.".to_string())?
                .to_string();
            let scope_sheet = p
                .get("scopeSheet")
                .and_then(Value::as_u64)
                .and_then(|v| st.session.workbook().sheets.get(v as usize).map(|s| s.id));
            let raw_formula = p
                .get("formula")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let stripped = raw_formula.strip_prefix('=').unwrap_or(raw_formula);
            let expr = crate::sheets::formula::parse(stripped).map_err(|e| e.to_string())?;
            let mut list = st.session.workbook().defined_names.clone();
            list.retain(|dn| !(dn.name.eq_ignore_ascii_case(&name) && dn.sheet == scope_sheet));
            list.push(DefinedName {
                name,
                sheet: scope_sheet,
                formula: expr,
                comment: p
                    .get("comment")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                attributes: Default::default(),
            });
            st.session
                .edit(Operation::SetDefinedNames(list))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "deleteDefinedName" => {
            let name = p.get("name").and_then(Value::as_str).unwrap_or("");
            let mut list = st.session.workbook().defined_names.clone();
            list.retain(|dn| !dn.name.eq_ignore_ascii_case(name));
            st.session
                .edit(Operation::SetDefinedNames(list))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "resolveName" => {
            let query = p.get("name").and_then(Value::as_str).unwrap_or("").trim();
            let wb = st.session.workbook();
            if let Some(dn) = wb
                .defined_names
                .iter()
                .find(|d| d.name.eq_ignore_ascii_case(query))
            {
                let formula_txt =
                    crate::sheets::formula::print_at(&dn.formula, Origin { row: 0, col: 0 });
                let default_sh = dn
                    .sheet
                    .and_then(|sid| wb.sheets.iter().position(|s| s.id == sid))
                    .unwrap_or(sidx);
                let cells =
                    crate::sheets::layout::chart_data::ref_cells(wb, default_sh, &formula_txt);
                if let (Some(&(sh, first)), Some(&(_, last))) = (cells.first(), cells.last()) {
                    return Ok(json!({
                        "found": true,
                        "sheet": sh,
                        "r1": first.row.min(last.row),
                        "c1": first.col.min(last.col),
                        "r2": first.row.max(last.row),
                        "c2": first.col.max(last.col),
                    }));
                }
            }
            Ok(json!({ "found": false }))
        }
        "setCalcMode" => {
            let mode = p.get("mode").and_then(Value::as_str).unwrap_or("automatic");
            let calc_mode = if mode == "manual" {
                CalculationMode::Manual
            } else {
                CalculationMode::Automatic
            };
            st.session.set_calculation_mode(calc_mode);
            if calc_mode == CalculationMode::Automatic {
                st.session.recalculate();
            }
            Ok(Value::Null)
        }
        "recalculate" => {
            st.session.recalculate();
            Ok(Value::Null)
        }
        "protectSheet" => {
            let password = p.get("password").and_then(Value::as_str).unwrap_or("");
            let allowed_owned: Vec<String> = p
                .get("allowed")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_else(|| {
                    vec![
                        "selectLockedCells".to_string(),
                        "selectUnlockedCells".to_string(),
                    ]
                });
            let allowed_refs: Vec<&str> = allowed_owned.iter().map(String::as_str).collect();
            let mut meta = capture_meta(st, sidx)?;
            meta.protection = Some(SheetProtection::protect(password, &allowed_refs));
            st.session
                .edit(Operation::set_sheet_metadata(sidx, meta))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "unprotectSheet" => {
            let password = p.get("password").and_then(Value::as_str).unwrap_or("");
            let mut meta = capture_meta(st, sidx)?;
            if let Some(prot) = &meta.protection {
                if let Some(stored_hash) = prot.attrs.get("password") {
                    let supplied =
                        crate::sheets::model::protection_hash::legacy_password_hash(password)
                            .unwrap_or_default();
                    if !stored_hash.eq_ignore_ascii_case(&supplied) {
                        return Err("The password you supplied is not correct.".to_string());
                    }
                }
            }
            meta.protection = None;
            st.session
                .edit(Operation::set_sheet_metadata(sidx, meta))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "toggleProtection" => {
            let mut meta = capture_meta(st, sidx)?;
            meta.protection = if meta.protection.as_ref().is_some_and(|p| p.is_enabled()) {
                None
            } else {
                Some(SheetProtection::enabled())
            };
            st.session
                .edit(Operation::set_sheet_metadata(sidx, meta))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "tracePrecedents" | "traceDependents" => {
            let row = u32_arg(p, "row", 0);
            let col = u32_arg(p, "col", 0);
            let deps = action == "traceDependents";
            let wb = st.session.workbook();
            let at = CellRef::new(row, col);
            let arrows: Vec<Value> = if deps {
                crate::sheets::eval::dependents_of(wb, sidx, at)
                    .into_iter()
                    .filter(|&(si, _, _)| si == sidx)
                    .map(|(_, r, c)| {
                        json!({
                            "fromRow": row, "fromCol": col,
                            "toRow": r, "toCol": c,
                            "kind": "dependent",
                        })
                    })
                    .collect()
            } else {
                crate::sheets::eval::precedents_of(wb, sidx, at)
                    .into_iter()
                    .filter(|&(si, _, _, _, _)| si == sidx)
                    .map(|(_, r0, c0, r1, c1)| {
                        json!({
                            "fromRow": r0, "fromCol": c0,
                            "fromR2": r1, "fromC2": c1,
                            "toRow": row, "toCol": col,
                            "kind": "precedent",
                        })
                    })
                    .collect()
            };
            Ok(json!({ "arrows": arrows }))
        }
        "listFunctions" => {
            let funcs: Vec<Value> = crate::sheets::eval::FUNCTIONS
                .iter()
                .map(|(name, sig)| json!({ "name": name, "sig": sig }))
                .collect();
            Ok(json!({ "functions": funcs }))
        }
        "goToSpecial" => {
            let kind = p.get("kind").and_then(Value::as_str).unwrap_or("formulas");
            let wb = st.session.workbook();
            let sh = wb
                .sheets
                .get(sidx)
                .ok_or_else(|| "Sheet not found.".to_string())?;
            let mut cells: Vec<Value> = Vec::new();
            match kind {
                "comments" => {
                    for c in &sh.comments {
                        cells.push(json!({ "row": c.at.row, "col": c.at.col }));
                    }
                }
                "conditionalFormats" => {
                    for cf in &sh.conditional_formats {
                        cells.push(json!({ "row": cf.range.start.row, "col": cf.range.start.col }));
                    }
                }
                "dataValidation" => {
                    for dv in &sh.validations {
                        cells.push(json!({ "row": dv.range.start.row, "col": dv.range.start.col }));
                    }
                }
                "blanks" => {
                    let (r1, c1, r2, c2) = range_args(p);
                    let max_r = if r1 == r2 && c1 == c2 {
                        sh.cells.last_row().unwrap_or(0)
                    } else {
                        r2
                    };
                    let max_c = if r1 == r2 && c1 == c2 {
                        sh.cells.last_col_in_rows(0, max_r).unwrap_or(0)
                    } else {
                        c2
                    };
                    let sr = if r1 == r2 && c1 == c2 { 0 } else { r1 };
                    let sc = if r1 == r2 && c1 == c2 { 0 } else { c1 };
                    for r in sr..=max_r {
                        for c in sc..=max_c {
                            let empty = sh
                                .cells
                                .get(CellRef::new(r, c))
                                .is_none_or(|ce| matches!(ce.value, CellValue::Empty));
                            if empty {
                                cells.push(json!({ "row": r, "col": c }));
                            }
                        }
                    }
                }
                _ => {
                    for (at, cell) in sh.cells.iter() {
                        let keep = match kind {
                            "formulas" => cell.formula.is_some(),
                            "constants" => {
                                cell.formula.is_none() && !matches!(cell.value, CellValue::Empty)
                            }
                            "errors" => matches!(cell.value, CellValue::Error(_)),
                            _ => false,
                        };
                        if keep {
                            cells.push(json!({ "row": at.row, "col": at.col }));
                        }
                    }
                }
            }
            Ok(json!({ "cells": cells }))
        }
        "setProperties" => {
            let wb = st.session.workbook_mut();
            if let Some(v) = p.get("title").and_then(Value::as_str) {
                wb.properties.title = v.to_string();
            }
            if let Some(v) = p.get("author").and_then(Value::as_str) {
                wb.properties.creator = v.to_string();
            }
            if let Some(v) = p.get("subject").and_then(Value::as_str) {
                wb.properties.subject = v.to_string();
            }
            if let Some(v) = p.get("keywords").and_then(Value::as_str) {
                wb.properties.keywords = v
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            if let Some(v) = p.get("description").and_then(Value::as_str) {
                wb.properties.description = v.to_string();
            }
            Ok(Value::Null)
        }
        other => super::edit_actions::dispatch_edit(st, sidx, other, p),
    }
}
