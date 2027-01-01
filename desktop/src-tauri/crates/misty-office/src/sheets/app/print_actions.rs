//! How a sheet prints: page setup, print area, repeated titles and page breaks.

use std::collections::BTreeMap;

use crate::sheets::model::DefinedName;
use crate::sheets::transaction::Operation;
use serde_json::Value;

use super::SheetSession;
use super::actions::{capture_meta, range_args, u32_arg};
use super::objects_actions::{abs_range_ref, quote_sheet};

pub(super) fn set_print_setup(
    st: &mut SheetSession,
    sidx: usize,
    p: &Value,
) -> Result<Value, String> {
    let mut meta = capture_meta(st, sidx)?;
    if let Some(orient) = p.get("orientation").and_then(Value::as_str) {
        meta.print
            .page
            .insert("orientation".to_string(), orient.to_string());
    }
    if let Some(size) = p.get("paperSize").and_then(Value::as_str) {
        let code = match size.to_ascii_lowercase().as_str() {
            "legal" => "5",
            "a3" => "8",
            "a4" => "9",
            "a5" => "11",
            _ => "1",
        };
        meta.print
            .page
            .insert("paperSize".to_string(), code.to_string());
    }
    if let Some(margins) = p.get("margins").and_then(Value::as_object) {
        for key in ["top", "bottom", "left", "right", "header", "footer"] {
            if let Some(v) = margins.get(key).and_then(Value::as_f64) {
                meta.print
                    .margins
                    .insert(key.to_string(), format!("{v:.2}"));
            }
        }
    }
    if let Some(fw) = p.get("fitToWidth").and_then(Value::as_u64) {
        meta.print
            .page
            .insert("fitToWidth".to_string(), fw.to_string());
        if fw > 0 {
            meta.print
                .setup_pr
                .insert("fitToPage".to_string(), "1".to_string());
        }
    }
    if let Some(fh) = p.get("fitToHeight").and_then(Value::as_u64) {
        meta.print
            .page
            .insert("fitToHeight".to_string(), fh.to_string());
        if fh > 0 {
            meta.print
                .setup_pr
                .insert("fitToPage".to_string(), "1".to_string());
        }
    }
    if let Some(scale) = p.get("scale").and_then(Value::as_u64) {
        let clamped = scale.clamp(10, 400);
        meta.print
            .page
            .insert("scale".to_string(), clamped.to_string());
        if meta.print.page.get("fitToWidth").map(String::as_str) == Some("0")
            && meta.print.page.get("fitToHeight").map(String::as_str) == Some("0")
        {
            meta.print.setup_pr.remove("fitToPage");
        }
    }
    if let Some(pg) = p.get("printGridlines").and_then(Value::as_bool) {
        meta.print.options.insert(
            "gridLines".to_string(),
            if pg { "1" } else { "0" }.to_string(),
        );
    }
    if let Some(ph) = p.get("printHeadings").and_then(Value::as_bool) {
        meta.print.options.insert(
            "headings".to_string(),
            if ph { "1" } else { "0" }.to_string(),
        );
    }
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

pub(super) fn set_print_area(
    st: &mut SheetSession,
    sidx: usize,
    p: &Value,
) -> Result<Value, String> {
    let (r1, c1, r2, c2) = range_args(p);
    let (sheet_id, sheet_name) = st
        .session
        .workbook()
        .sheets
        .get(sidx)
        .map(|s| (s.id, s.name.clone()))
        .ok_or_else(|| "Sheet not found.".to_string())?;
    let ref_str = abs_range_ref(&sheet_name, r1, c1, r2, c2);
    let expr = crate::sheets::formula::parse(&ref_str).map_err(|e| e.to_string())?;
    let mut list = st.session.workbook().defined_names.clone();
    list.retain(|dn| !(dn.name == "_xlnm.Print_Area" && dn.sheet == Some(sheet_id)));
    list.push(DefinedName {
        name: "_xlnm.Print_Area".to_string(),
        sheet: Some(sheet_id),
        formula: expr,
        comment: None,
        attributes: Default::default(),
    });
    st.session
        .edit(Operation::SetDefinedNames(list))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

pub(super) fn clear_print_area(st: &mut SheetSession, sidx: usize) -> Result<Value, String> {
    let sheet_id = st
        .session
        .workbook()
        .sheets
        .get(sidx)
        .map(|s| s.id)
        .ok_or_else(|| "Sheet not found.".to_string())?;
    let mut list = st.session.workbook().defined_names.clone();
    list.retain(|dn| !(dn.name == "_xlnm.Print_Area" && dn.sheet == Some(sheet_id)));
    st.session
        .edit(Operation::SetDefinedNames(list))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

pub(super) fn set_print_titles(
    st: &mut SheetSession,
    sidx: usize,
    p: &Value,
) -> Result<Value, String> {
    let rows = p
        .get("rows")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let cols = p
        .get("cols")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let (sheet_id, sheet_name) = st
        .session
        .workbook()
        .sheets
        .get(sidx)
        .map(|s| (s.id, s.name.clone()))
        .ok_or_else(|| "Sheet not found.".to_string())?;
    let sh = quote_sheet(&sheet_name);
    let mut parts = Vec::new();
    if !rows.is_empty() {
        parts.push(if rows.contains('!') {
            rows.to_string()
        } else {
            format!("{sh}!{rows}")
        });
    }
    if !cols.is_empty() {
        parts.push(if cols.contains('!') {
            cols.to_string()
        } else {
            format!("{sh}!{cols}")
        });
    }
    let mut list = st.session.workbook().defined_names.clone();
    list.retain(|dn| !(dn.name == "_xlnm.Print_Titles" && dn.sheet == Some(sheet_id)));
    if !parts.is_empty() {
        let joined = parts.join(",");
        let expr = crate::sheets::formula::parse(&joined).map_err(|e| e.to_string())?;
        list.push(DefinedName {
            name: "_xlnm.Print_Titles".to_string(),
            sheet: Some(sheet_id),
            formula: expr,
            comment: None,
            attributes: Default::default(),
        });
    }
    st.session
        .edit(Operation::SetDefinedNames(list))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

pub(super) fn insert_page_break(
    st: &mut SheetSession,
    sidx: usize,
    p: &Value,
) -> Result<Value, String> {
    let row = u32_arg(p, "row", 0);
    let col = u32_arg(p, "col", 0);
    let mut meta = capture_meta(st, sidx)?;
    if row > 0 {
        let id = row.to_string();
        if !meta
            .print
            .row_breaks
            .iter()
            .any(|b| b.get("id") == Some(&id))
        {
            let mut m = BTreeMap::new();
            m.insert("id".to_string(), id);
            m.insert("man".to_string(), "1".to_string());
            meta.print.row_breaks.push(m);
        }
    }
    if col > 0 {
        let id = col.to_string();
        if !meta
            .print
            .col_breaks
            .iter()
            .any(|b| b.get("id") == Some(&id))
        {
            let mut m = BTreeMap::new();
            m.insert("id".to_string(), id);
            m.insert("man".to_string(), "1".to_string());
            meta.print.col_breaks.push(m);
        }
    }
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

pub(super) fn remove_page_break(
    st: &mut SheetSession,
    sidx: usize,
    p: &Value,
) -> Result<Value, String> {
    let row = u32_arg(p, "row", 0);
    let col = u32_arg(p, "col", 0);
    let mut meta = capture_meta(st, sidx)?;
    let rid = row.to_string();
    let cid = col.to_string();
    meta.print.row_breaks.retain(|b| b.get("id") != Some(&rid));
    meta.print.col_breaks.retain(|b| b.get("id") != Some(&cid));
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}

pub(super) fn reset_page_breaks(st: &mut SheetSession, sidx: usize) -> Result<Value, String> {
    let mut meta = capture_meta(st, sidx)?;
    meta.print.row_breaks.clear();
    meta.print.col_breaks.clear();
    st.session
        .edit(Operation::set_sheet_metadata(sidx, meta))
        .map_err(|e| e.to_string())?;
    Ok(Value::Null)
}
