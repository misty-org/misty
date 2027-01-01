//! Strict A1 cell/range parsing, sheet/tab resolution (never defaulting unknown
//! tab names to tab 0), and range-scoped reading for Misty Sheets.

use crate::sheets::formula::column_to_letters;
use crate::sheets::model::CellRef;
use serde_json::{Value, json};

use super::SheetSession;

pub const MAX_EXCEL_ROW: u32 = 1_048_576;
pub const MAX_EXCEL_COL: u32 = 16_384; // XFD = 16383

/// Strictly parses a single A1 cell address (e.g. `A1`, `$B$12`, `AA5`).
/// Rejects empty strings, row 0, out-of-range coordinates, or range strings.
pub fn parse_cell_address(raw: &str) -> Result<CellRef, String> {
    let s = raw.trim();
    if s.is_empty() || s.contains(':') || s.contains('!') {
        return Err(format!("Invalid cell address `{raw}`."));
    }
    let bytes = s.as_bytes();
    let mut i = 0;
    if bytes.get(i) == Some(&b'$') {
        i += 1;
    }
    let col_start = i;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    if i == col_start || i - col_start > 3 {
        return Err(format!("Invalid column in cell address `{raw}`."));
    }
    let mut col: u32 = 0;
    for &b in &bytes[col_start..i] {
        let letter = b.to_ascii_uppercase();
        if !letter.is_ascii_uppercase() {
            return Err(format!("Invalid column in cell address `{raw}`."));
        }
        col = col
            .checked_mul(26)
            .and_then(|v| v.checked_add((letter - b'A') as u32 + 1))
            .ok_or_else(|| format!("Column out of range in cell address `{raw}`."))?;
    }
    let col_zero = col - 1;
    if col_zero >= MAX_EXCEL_COL {
        return Err(format!("Column out of range in cell address `{raw}`."));
    }

    if bytes.get(i) == Some(&b'$') {
        i += 1;
    }
    let row_start = i;
    if row_start >= bytes.len() {
        return Err(format!("Missing row number in cell address `{raw}`."));
    }
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i != bytes.len() {
        return Err(format!(
            "Invalid trailing characters in cell address `{raw}`."
        ));
    }
    let row_one: u32 = s[row_start..]
        .parse()
        .map_err(|_| format!("Invalid row number in cell address `{raw}`."))?;
    if row_one == 0 || row_one > MAX_EXCEL_ROW {
        return Err(format!("Row out of range in cell address `{raw}`."));
    }
    Ok(CellRef::new(row_one - 1, col_zero))
}

/// Strictly parses an A1 range (`B2` or `B2:D10`, optionally prefixed by `SheetName!`).
/// Returns `(optional_sheet_name, r1, c1, r2, c2)`.
pub fn parse_range_with_sheet(raw: &str) -> Result<(Option<String>, u32, u32, u32, u32), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Range address cannot be empty.".to_owned());
    }
    let (sheet_name, range_part) = if let Some((sh, rest)) = trimmed.split_once('!') {
        let cleaned = sh
            .trim()
            .strip_prefix('\'')
            .and_then(|s| s.strip_suffix('\''))
            .map(|s| s.replace("''", "'"))
            .unwrap_or_else(|| sh.trim().to_owned());
        if cleaned.is_empty() {
            return Err(format!("Empty sheet name in range `{raw}`."));
        }
        (Some(cleaned), rest.trim())
    } else {
        (None, trimmed)
    };

    let parts: Vec<&str> = range_part.split(':').collect();
    match parts.as_slice() {
        [single] => {
            let cell = parse_cell_address(single)?;
            Ok((sheet_name, cell.row, cell.col, cell.row, cell.col))
        }
        [start, end] => {
            let a = parse_cell_address(start)?;
            let b = parse_cell_address(end)?;
            Ok((
                sheet_name,
                a.row.min(b.row),
                a.col.min(b.col),
                a.row.max(b.row),
                a.col.max(b.col),
            ))
        }
        _ => Err(format!("Invalid range address `{raw}`.")),
    }
}

/// Parses a column specifier: either 0-based u32 integer or A1 column letters (`"A"`, `"BC"`).
pub fn parse_col_spec(val: &Value) -> Result<u32, String> {
    if let Some(n) = val.as_u64() {
        let col = u32::try_from(n).map_err(|_| format!("Column index {n} out of range."))?;
        if col >= MAX_EXCEL_COL {
            return Err(format!("Column index {col} out of range."));
        }
        return Ok(col);
    }
    if let Some(s) = val.as_str() {
        let trimmed = s.trim();
        if trimmed.is_empty()
            || trimmed.len() > 3
            || !trimmed.bytes().all(|b| b.is_ascii_alphabetic())
        {
            return Err(format!("Invalid column specifier `{s}`."));
        }
        let mut col = 0u32;
        for b in trimmed.bytes() {
            col = col * 26 + (b.to_ascii_uppercase() - b'A') as u32 + 1;
        }
        let zero = col - 1;
        if zero >= MAX_EXCEL_COL {
            return Err(format!("Column `{s}` out of range."));
        }
        return Ok(zero);
    }
    Err(format!("Invalid column specifier `{val}`."))
}

/// Resolves a sheet selector (`sheet`, `sheetName`, or `tab` — integer index or tab name).
/// Refuses unknown sheet/tab names and out-of-range indices instead of defaulting to tab 0.
pub(super) fn resolve_sheet_idx(st: &SheetSession, p: &Value) -> Result<usize, String> {
    let sheets = &st.session.workbook().sheets;
    if sheets.is_empty() {
        return Err("Workbook has no sheets.".to_owned());
    }

    // Check if an embedded `range` carries an explicit `SheetName!A1:B2` prefix.
    let explicit_selector = p
        .get("sheet")
        .or_else(|| p.get("sheetName"))
        .or_else(|| p.get("tab"))
        .filter(|v| !v.is_null());

    if let Some(sel) = explicit_selector {
        return resolve_sheet_value(st, sel);
    }

    if let Some(range_str) = p.get("range").and_then(Value::as_str) {
        if let Ok((Some(ref sheet_name), ..)) = parse_range_with_sheet(range_str) {
            return resolve_sheet_by_name(st, sheet_name);
        }
    }

    if st.active_sheet < sheets.len() {
        Ok(st.active_sheet)
    } else {
        Err("Active sheet index out of range.".to_owned())
    }
}

pub(super) fn resolve_sheet_value(st: &SheetSession, sel: &Value) -> Result<usize, String> {
    let sheets = &st.session.workbook().sheets;
    if let Some(name) = sel.as_str() {
        return resolve_sheet_by_name(st, name);
    }
    if let Some(idx) = sel.as_u64() {
        let idx = idx as usize;
        if idx < sheets.len() {
            return Ok(idx);
        }
        return Err(format!(
            "Sheet index {idx} out of range (workbook has {} sheet(s)).",
            sheets.len()
        ));
    }
    Err(format!("Invalid sheet selector `{sel}`."))
}

pub(super) fn resolve_sheet_by_name(st: &SheetSession, raw_name: &str) -> Result<usize, String> {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() {
        return Err("Sheet name cannot be empty.".to_owned());
    }
    let sheets = &st.session.workbook().sheets;
    if let Some(pos) = sheets.iter().position(|s| s.name == trimmed) {
        return Ok(pos);
    }
    if let Some(pos) = sheets
        .iter()
        .position(|s| s.name.eq_ignore_ascii_case(trimmed))
    {
        return Ok(pos);
    }
    let available: Vec<&str> = sheets.iter().map(|s| s.name.as_str()).collect();
    Err(format!(
        "Unknown sheet `{trimmed}`. Available sheets: {}",
        available.join(", ")
    ))
}

fn checked_coord(p: &Value, key: &str, max: u32, default: Option<u32>) -> Result<u32, String> {
    match p.get(key) {
        None | Some(Value::Null) => default.ok_or_else(|| format!("Missing required `{key}`.")),
        Some(v) => {
            let n = v.as_u64().ok_or_else(|| {
                format!("Invalid `{key}` value `{v}` (expected non-negative integer).")
            })?;
            let val = u32::try_from(n).map_err(|_| format!("`{key}` value {n} out of range."))?;
            if val >= max {
                return Err(format!(
                    "`{key}` value {val} out of range (max {}).",
                    max - 1
                ));
            }
            Ok(val)
        }
    }
}

/// Strictly parses a cell coordinate from either `cell`/`address` (A1) or `row`/`col`.
pub(super) fn checked_cell_args(p: &Value) -> Result<(u32, u32), String> {
    if let Some(addr_val) = p
        .get("cell")
        .or_else(|| p.get("address"))
        .filter(|v| !v.is_null())
    {
        let addr = addr_val
            .as_str()
            .ok_or_else(|| format!("Invalid cell address `{addr_val}`."))?;
        let cell = parse_cell_address(addr)?;
        return Ok((cell.row, cell.col));
    }
    let row = checked_coord(p, "row", MAX_EXCEL_ROW, Some(0))?;
    let col = checked_coord(p, "col", MAX_EXCEL_COL, Some(0))?;
    Ok((row, col))
}

/// Strictly parses a range from either `range` (A1 string) or `r1`/`c1`/`r2`/`c2`.
/// Rejects malformed A1 addresses or negative/non-numeric coordinates.
pub(super) fn checked_range_args(p: &Value) -> Result<(u32, u32, u32, u32), String> {
    if let Some(range_val) = p.get("range").filter(|v| !v.is_null()) {
        if let Some(raw) = range_val.as_str() {
            let (_, r1, c1, r2, c2) = parse_range_with_sheet(raw)?;
            return Ok((r1, c1, r2, c2));
        }
        if range_val.is_object() {
            return checked_range_args(range_val);
        }
        return Err(format!("Invalid range value `{range_val}`."));
    }
    let r1 = checked_coord(p, "r1", MAX_EXCEL_ROW, Some(0))?;
    let c1 = checked_coord(p, "c1", MAX_EXCEL_COL, Some(0))?;
    let r2 = checked_coord(p, "r2", MAX_EXCEL_ROW, Some(r1))?;
    let c2 = checked_coord(p, "c2", MAX_EXCEL_COL, Some(c1))?;
    Ok((r1.min(r2), c1.min(c2), r1.max(r2), c1.max(c2)))
}

/// Formats `(r1, c1, r2, c2)` back into canonical A1 notation (`A1` or `A1:C5`).
pub fn format_range_a1(r1: u32, c1: u32, r2: u32, c2: u32) -> String {
    let a = format!("{}{}", column_to_letters(c1), r1 + 1);
    if r1 == r2 && c1 == c2 {
        a
    } else {
        format!("{a}:{}{}", column_to_letters(c2), r2 + 1)
    }
}

/// Reads a sheet honoring an optional A1 `range` (or full used range when omitted).
pub(super) fn read_sheet_range(st: &SheetSession, sidx: usize, p: &Value) -> Result<Value, String> {
    let wb = st.session.workbook();
    let sheet = wb
        .sheets
        .get(sidx)
        .ok_or_else(|| format!("Sheet index {sidx} not found."))?;

    let has_explicit_range = p.get("range").is_some_and(|v| !v.is_null())
        || p.get("r1").is_some()
        || p.get("c1").is_some();

    let (r1, c1, r2, c2) = if has_explicit_range {
        checked_range_args(p)?
    } else {
        let Some(last_row) = sheet.cells.last_row() else {
            return Ok(json!({
                "sheetIndex": sidx,
                "sheetName": sheet.name,
                "range": Value::Null,
                "rows": [],
                "cells": {},
                "rowCount": 0,
                "colCount": 0,
            }));
        };
        let last_col = sheet.cells.last_col_in_rows(0, last_row).unwrap_or(0);
        (0, 0, last_row, last_col)
    };

    // Guard against unbounded huge range reads.
    let cell_count = (r2 - r1 + 1) as u64 * (c2 - c1 + 1) as u64;
    if cell_count > 100_000 {
        return Err(format!(
            "Requested range {} contains {cell_count} cells (limit is 100,000).",
            format_range_a1(r1, c1, r2, c2)
        ));
    }

    let mut rows = Vec::with_capacity((r2 - r1 + 1) as usize);
    let mut cells = serde_json::Map::new();
    for r in r1..=r2 {
        let mut row_vals = Vec::with_capacity((c2 - c1 + 1) as usize);
        for c in c1..=c2 {
            let at = CellRef::new(r, c);
            let display = st.session.cell_display(sidx, at);
            let input = st.session.cell_input(sidx, at);
            let is_formula = sheet
                .cells
                .get(at)
                .is_some_and(|cell| cell.formula.is_some());
            if !display.is_empty() || !input.is_empty() {
                let addr = format!("{}{}", column_to_letters(c), r + 1);
                cells.insert(
                    addr,
                    json!({
                        "row": r,
                        "col": c,
                        "display": display,
                        "input": input,
                        "isFormula": is_formula,
                    }),
                );
            }
            row_vals.push(Value::String(display));
        }
        rows.push(Value::Array(row_vals));
    }

    Ok(json!({
        "sheetIndex": sidx,
        "sheetName": sheet.name,
        "range": format_range_a1(r1, c1, r2, c2),
        "r1": r1,
        "c1": c1,
        "r2": r2,
        "c2": c2,
        "rows": rows,
        "cells": Value::Object(cells),
        "rowCount": r2 - r1 + 1,
        "colCount": c2 - c1 + 1,
    }))
}
