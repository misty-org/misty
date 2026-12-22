//! Reading and clearing cells: values, inputs, extents, find and replace.
//!
//! Split out of the single `lib.rs` under `MNT-004`.

use super::*;

/// The data-edge cell reached by Ctrl+Arrow from `(row,col)` moving by
/// `(dr,dc)` ∈ {-1,0,1}, using Excel's block-jump rule. Returns JSON `{row,col}`.
#[wasm_bindgen]
pub fn session_edge(sheet: usize, row: u32, col: u32, dr: i32, dc: i32) -> String {
    with_session(|s| {
        let wb = s.workbook();
        let Some(sh) = wb.sheets.get(sheet) else {
            return format!("{{\"row\":{row},\"col\":{col}}}");
        };
        let (mut max_r, mut max_c) = (0u32, 0u32);
        for (at, _) in sh.cells.iter() {
            max_r = max_r.max(at.row);
            max_c = max_c.max(at.col);
        }
        let occ = |r: i64, c: i64| -> bool {
            r >= 0
                && c >= 0
                && r <= max_r as i64
                && c <= max_c as i64
                && sh
                    .cells
                    .get(CellRef::new(r as u32, c as u32))
                    .is_some_and(|cell| !cell.value.is_empty() || cell.formula.is_some())
        };
        let in_range = |r: i64, c: i64| r >= 0 && c >= 0 && r <= max_r as i64 && c <= max_c as i64;
        let (dr, dc) = (dr as i64, dc as i64);
        let (mut r, mut c) = (row as i64, col as i64);
        if in_range(r + dr, c + dc) {
            if occ(r, c) && occ(r + dr, c + dc) {
                // In a filled run: stop at the last filled cell before a gap.
                while in_range(r + dr, c + dc) && occ(r + dr, c + dc) {
                    r += dr;
                    c += dc;
                }
            } else {
                // Skip blanks to the next filled cell (or the used edge).
                r += dr;
                c += dc;
                while in_range(r + dr, c + dc) && !occ(r, c) {
                    r += dr;
                    c += dc;
                }
            }
        }
        format!("{{\"row\":{},\"col\":{}}}", r.max(0), c.max(0))
    })
    .unwrap_or_else(|| format!("{{\"row\":{row},\"col\":{col}}}"))
}

/// The frozen-pane counts of a sheet as JSON `{ rows, cols }`.
#[wasm_bindgen]
pub fn session_frozen(sheet: usize) -> String {
    with_session(|s| {
        let v = s.workbook().sheets.get(sheet).map(|sh| sh.view);
        let (r, c) = v.map_or((0, 0), |v| (v.frozen_rows, v.frozen_cols));
        format!("{{\"rows\":{r},\"cols\":{c}}}")
    })
    .unwrap_or_else(|| "{\"rows\":0,\"cols\":0}".to_owned())
}

/// The range a filter should actually cover for a selection, as JSON
/// `{r0,c0,r1,c1}`, or `null` when there is nothing to filter.
///
/// A selection that is genuinely two-dimensional is taken as given. Anything
/// thinner — one cell, one row, one column, the whole sheet — is grown to the
/// contiguous block around the first populated cell inside it, which is what
/// Excel does and what the user means.
///
/// Without this, the ordinary way to reach the feature broke it: clicking the
/// row 1 header and pressing Filter asks, literally, for one row spanning all
/// 16384 columns. That is a filter with no rows beneath its header — every
/// checklist empty — and a button on every column of the sheet, blank ones
/// included.
#[wasm_bindgen]
pub fn session_filter_range_for(sheet: usize, r0: u32, c0: u32, r1: u32, c1: u32) -> String {
    let (r0, c0, r1, c1) = (r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1));
    with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return "null".to_owned();
        };
        let filled = |r: u32, c: u32| {
            sh.cells
                .get(CellRef::new(r, c))
                .is_some_and(|cell| !cell.value.is_empty() || cell.formula.is_some())
        };
        if r1 > r0 && c1 > c0 {
            return format!("{{\"r0\":{r0},\"c0\":{c0},\"r1\":{r1},\"c1\":{c1}}}");
        }
        // Scanning the populated cells rather than the box: a whole-row
        // selection is 16384 columns wide and all but a handful are empty.
        let seed = sh
            .cells
            .iter()
            .map(|(at, _)| at)
            .filter(|at| at.row >= r0 && at.row <= r1 && at.col >= c0 && at.col <= c1)
            .filter(|at| filled(at.row, at.col))
            .min_by_key(|at| (at.row, at.col));
        match seed {
            Some(at) => session_block_bounds(sheet, at.row, at.col),
            None => "null".to_owned(),
        }
    })
    .unwrap_or_else(|| "null".to_owned())
}

pub(crate) fn commit_edit(op: EditOperation) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        session.edit(op).map_err(js)
    })
}

/// A `SetSheetMetadata` op carrying the sheet's *current* metadata bundle
/// (merges, axis sizing, hidden sets, view, autofilter). Callers tweak one field
/// and submit it so freeze / merge / resize-all / filter become single undoable
/// edits that dirty the document. `None` if the sheet index is out of range.
pub(crate) fn current_sheet_metadata(
    session: &WorkbookSession,
    sheet: usize,
) -> Option<EditOperation> {
    let sh = session.workbook().sheets.get(sheet)?;
    Some(EditOperation::set_sheet_metadata(
        sheet,
        SheetMetadata::capture(sh),
    ))
}

/// Insert `count` blank rows before `at` (undoable; rewrites formula refs).
#[wasm_bindgen]
pub fn session_insert_rows(sheet: usize, at: u32, count: u32) -> Result<(), JsError> {
    guard_protected(sheet, at, 0, at.saturating_add(count.max(1) - 1), 0)?;
    commit_edit(EditOperation::InsertRows { sheet, at, count })
}

/// Validate a formula string (with or without the leading `=`). Returns `""`
/// when it parses, otherwise a human-readable parse error. Non-formula input
/// (no leading `=`) is always valid.
#[wasm_bindgen]
pub fn validate_formula(text: &str) -> String {
    let trimmed = text.trim();
    match trimmed.strip_prefix('=') {
        Some(body) => match parse(body) {
            Ok(_) => String::new(),
            Err(e) => e.to_string(),
        },
        None => String::new(),
    }
}

/// Insert or delete a *block* of cells, shifting the rest along one axis —
/// Excel's Insert ▸ Shift cells down / right and Delete ▸ Shift cells up / left.
///
/// One [`EditOperation::ShiftCells`] (`XL-UX-173`): references to the moved
/// cells follow them, a reference to a deleted cell reads `#REF!`, and the
/// operation travels to collaborators as itself, so every replica rewrites the
/// same references. A shift that would cut a merged cell, a table or a pivot,
/// or push content off the grid, is refused by the engine with its own code.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn session_shift_cells(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    insert: bool,
    vertical: bool,
) -> Result<(), JsError> {
    let (rr0, cc0, rr1, cc1) = (r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1));
    guard_protected(sheet, rr0, cc0, rr1, cc1)?;
    let shift = match (insert, vertical) {
        (true, true) => misty_sheets_transaction::CellShift::Down,
        (true, false) => misty_sheets_transaction::CellShift::Right,
        (false, true) => misty_sheets_transaction::CellShift::Up,
        (false, false) => misty_sheets_transaction::CellShift::Left,
    };
    commit_edit(EditOperation::ShiftCells {
        sheet,
        range: CellRange::new(CellRef::new(rr0, cc0), CellRef::new(rr1, cc1)),
        shift,
    })
}

/// Set a cell from user input (a formula `=…`, a number, or text), then recalc.
#[wasm_bindgen]
pub fn session_set_cell(sheet: usize, row: u32, col: u32, input: &str) -> Result<(), JsError> {
    guard_protected(sheet, row, col, row, col)?;
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let op = session.input_edit(sheet, CellRef::new(row, col), input);
        session.edit(op).map_err(js)
    })
}

/// Clear the *contents* of a range (value + formula) while keeping each cell's
/// style — what the Delete key does in every spreadsheet. A cell with no style
/// is removed entirely; a styled cell is reset to an empty value so its fill,
/// borders and number format survive.
#[wasm_bindgen]
pub fn session_clear_contents(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<(), JsError> {
    guard_protected(sheet, r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1))?;
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let mut ops = Vec::new();
        for r in r0..=r1 {
            for c in c0..=c1 {
                let at = CellRef::new(r, c);
                let style = session
                    .workbook()
                    .sheets
                    .get(sheet)
                    .and_then(|s| s.cells.get(at))
                    .and_then(|cl| cl.style);
                match style {
                    Some(sid) => {
                        let mut cleared = Cell::value(CellValue::Empty);
                        cleared.style = Some(sid);
                        ops.push(EditOperation::SetCell {
                            sheet,
                            at,
                            cell: Some(cleared),
                        });
                    }
                    None => ops.push(EditOperation::ClearCell { sheet, at }),
                }
            }
        }
        session.edit(EditOperation::Batch(ops)).map_err(js)
    })
}

/// Clear the *formats* of a range (fill, borders, number format, font) while
/// keeping each cell's value and formula — the complement of Clear Contents.
/// Cells that carry no style are left untouched, so the op is a no-op when the
/// range has nothing to strip.
#[wasm_bindgen]
pub fn session_clear_formats(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<(), JsError> {
    guard_protected(sheet, r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1))?;
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let mut ops = Vec::new();
        for r in r0..=r1 {
            for c in c0..=c1 {
                let at = CellRef::new(r, c);
                let has_style = session
                    .workbook()
                    .sheets
                    .get(sheet)
                    .and_then(|s| s.cells.get(at))
                    .is_some_and(|cl| cl.style.is_some());
                if has_style {
                    // SetStyle preserves the cell's value and formula.
                    ops.push(EditOperation::SetStyle {
                        sheet,
                        at,
                        style: None,
                    });
                }
            }
        }
        if ops.is_empty() {
            return Ok(());
        }
        session.edit(EditOperation::Batch(ops)).map_err(js)
    })
}

/// Copy a range as tab-separated text (for the clipboard).
///
/// Which rows and columns go is `copied_axes`'s answer: everything in the
/// range except rows a filter has filtered out — a row or column hidden by
/// hand is copied, as in Excel (XL-UX-176).
#[wasm_bindgen]
pub fn session_copy_tsv(sheet: usize, r0: u32, c0: u32, r1: u32, c1: u32) -> String {
    with_session(|s| {
        let (rows, cols) = copied_axes(s, sheet, r0, c0, r1, c1);
        tsv_of(s.workbook(), sheet, &rows, &cols)
    })
    .unwrap_or_default()
}

/// [`session_copy_tsv`] over exactly the rows and columns given — the copy of
/// a multi-area selection whose areas form one grid, such as Go To Special ▸
/// Visible cells only leaves. Nothing is skipped: the caller chose the cells.
#[wasm_bindgen]
#[must_use]
pub fn session_copy_tsv_grid(sheet: usize, rows: Vec<u32>, cols: Vec<u32>) -> String {
    with_session(|s| tsv_of(s.workbook(), sheet, &sorted(rows), &sorted(cols))).unwrap_or_default()
}

pub(crate) fn tsv_of(wb: &Workbook, sheet: usize, rows: &[u32], cols: &[u32]) -> String {
    let Some(sh) = wb.sheets.get(sheet) else {
        return String::new();
    };
    let mut out = String::new();
    for &r in rows {
        for (i, &c) in cols.iter().enumerate() {
            if i > 0 {
                out.push('\t');
            }
            if let Some(cell) = sh.cells.get(CellRef::new(r, c)) {
                out.push_str(&display_text(wb, cell));
            }
        }
        out.push('\n');
    }
    out
}

/// The rows and columns a copy of `r0..=r1 × c0..=c1` takes, in order.
///
/// Excel copies a row or column hidden **by hand** with the rest — "By
/// default, Excel copies hidden or filtered cells in addition to visible
/// cells" (Microsoft, "Copy visible cells only") — and leaves out the rows an
/// AutoFilter has filtered out, which is what Excel for Microsoft 365 does on
/// a plain Ctrl+C of a filtered list (the "or filtered" in that sentence is
/// disputed on Microsoft's own Tech Community and does not match the
/// desktop application). A participant's personal view is a filter too, so
/// its rows are left out the same way. To copy only what is on screen in any
/// other case, Go To Special ▸ Visible cells only first.
///
/// This used to skip every hidden row and column (`M3-5`), so A1:A4 with row
/// 2 hidden by hand pasted three rows.
pub(crate) fn copied_axes(
    s: &WorkbookSession,
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> (Vec<u32>, Vec<u32>) {
    let (r0, r1, c0, c1) = (r0.min(r1), r0.max(r1), c0.min(c1), c0.max(c1));
    let Some(sh) = s.workbook().sheets.get(sheet) else {
        return (Vec::new(), Vec::new());
    };
    let rows = (r0..=r1)
        .filter(|r| !sh.filter_hidden.contains(r) && !s.views().hides(sheet, *r))
        .collect();
    (rows, (c0..=c1).collect())
}

/// Sorted and without repeats, so a grid handed in from the host is read in
/// sheet order whatever order the host built it in.
pub(crate) fn sorted(mut v: Vec<u32>) -> Vec<u32> {
    v.sort_unstable();
    v.dedup();
    v
}

/// Who last changed a cell, or empty (`HIST-02`).
///
/// Returns the display name. The host's opaque id is what the model *compares*
/// — two people called Alex are two authors — but it is not something to show
/// somebody, and a binding that returned it would invite a host to draw it.
///
/// Empty in every local session, where there is one author and it is you, and
/// empty for every cell of a file just opened: attribution does not survive a
/// round-trip through `.xlsx`, because OOXML revision tracking is a different
/// and larger format. The editor says "since this file was opened" where it
/// shows the name, rather than letting an absence read as "nobody".
#[wasm_bindgen]
#[must_use]
pub fn session_cell_author(sheet: usize, row: u32, col: u32) -> String {
    with_session(|s| {
        let wb = s.workbook();
        let Some(sh) = wb.sheets.get(sheet) else {
            return String::new();
        };
        sh.attribution
            .get(&CellRef::new(row, col))
            .and_then(|id| wb.authors.get(*id))
            .map(|a| a.name.clone())
            .unwrap_or_default()
    })
    .unwrap_or_default()
}

#[cfg(test)]
mod copy_hidden_tests {
    use super::{session_copy_tsv, session_copy_tsv_grid};
    use crate::{
        session_clip_copy, session_clip_paste, session_hide_cols, session_hide_rows, session_new,
        session_set_cell, session_set_filter_range, session_set_filter_values,
    };

    /// XL-UX-176: a row or column hidden by hand is copied, as in Excel.
    #[test]
    fn rows_and_columns_hidden_by_hand_are_copied() {
        session_new();
        for (r, v) in ["one", "two", "three"].iter().enumerate() {
            session_set_cell(0, r as u32, 0, v).unwrap();
            session_set_cell(0, r as u32, 1, &(r + 1).to_string()).unwrap();
        }
        session_hide_rows(0, 1, 1).unwrap();
        session_hide_cols(0, 0, 0).unwrap();
        assert_eq!(
            session_copy_tsv(0, 0, 0, 2, 1),
            "one\t1\ntwo\t2\nthree\t3\n"
        );
        session_clip_copy(0, 0, 0, 2, 0, false);
        session_clip_paste(0, 0, 3).unwrap();
        assert_eq!(
            crate::session_cell_input(0, 1, 3),
            "two",
            "the paste has the hidden row"
        );
    }

    /// …and a row a filter filtered out is not.
    #[test]
    fn rows_a_filter_hides_are_left_out() {
        session_new();
        for (r, v) in ["head", "one", "two", "three"].iter().enumerate() {
            session_set_cell(0, r as u32, 0, v).unwrap();
        }
        session_set_filter_range(0, 0, 0, 3, 0).unwrap();
        session_set_filter_values(0, 0, vec!["one".into(), "three".into()]).unwrap();
        assert_eq!(session_copy_tsv(0, 0, 0, 3, 0), "head\none\nthree\n");
        // A grid the host chose is copied as given, in sheet order.
        assert_eq!(
            session_copy_tsv_grid(0, vec![3, 0, 3], vec![0]),
            "head\nthree\n"
        );
    }
}
