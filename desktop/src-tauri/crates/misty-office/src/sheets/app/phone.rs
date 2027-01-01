//! What the phone needs of a workbook beyond the shared actions: where its lines are, one cell at a
//! time, and any part of a sheet as a picture. Distances are in points, 96 to the inch.

use crate::sheets::layout::{DEFAULT_COL_WIDTH, DEFAULT_ROW_HEIGHT, GridGeometry, Viewport};
use crate::sheets::model::{CellRef, Sheet, SheetVisibility};
use crate::sheets::sdk::{SessionFormat, render_sheet_tile_png};
use serde_json::{Value, json};
use std::collections::BTreeMap;

use super::{SheetSession, actions, sessions, snapshot};

const TWIPS: i64 = 15;
/// Lines shown past the last used one, so a sheet doesn't end where its numbers do.
const SPARE_ROWS: u32 = 30;
const SPARE_COLS: u32 = 4;
const MIN_ROWS: u32 = 60;
const MIN_COLS: u32 = 12;

fn with<T>(
    id: &str,
    job: impl FnOnce(&mut SheetSession) -> Result<T, String>,
) -> Result<T, String> {
    let mut guard = sessions().lock().map_err(|_| "Sheets engine is busy.")?;
    job(guard.get_mut(id).ok_or("This sheet isn't open.")?)
}

/// Lets go of a workbook whose last call broke, so the others stay usable.
pub(crate) fn drop_broken(id: &str) {
    sessions().clear_poison();
    if let Ok(mut guard) = sessions().lock() {
        guard.remove(id);
    }
}

fn sheet_of(st: &SheetSession, index: usize) -> Result<&Sheet, String> {
    st.session
        .workbook()
        .sheets
        .get(index)
        .ok_or_else(|| "This workbook has no such sheet.".into())
}

/// Sizes for the lines a file gives none, the way a spreadsheet app works them out as it opens
/// one. They are only for looking at the sheet, so nothing saves them.
#[derive(Default)]
pub(crate) struct Fitted {
    cols: Vec<(u32, i64)>,
    rows: Vec<(u32, i64)>,
}

/// How many rows are read to decide how wide a column should be.
const FITTED_ROWS: u32 = 500;
/// The tallest a row can be, as in Excel.
const TALLEST: i64 = 409 * 20;

pub(crate) fn fit(id: &str) -> Result<(), String> {
    with(id, |st| {
        refit(st, false);
        Ok(())
    })
}

/// Works the sizes out again. A column keeps the width it opened with, so typing in it doesn't
/// move the ones beside it, unless the columns themselves moved.
fn refit(st: &mut SheetSession, moved: bool) {
    let before = std::mem::take(&mut st.fitted);
    st.fitted = (0..st.session.workbook().sheets.len())
        .map(|index| fitted(st, index))
        .collect();
    if moved {
        return;
    }
    for (now, before) in st.fitted.iter_mut().zip(before) {
        now.cols = before.cols;
    }
}

fn fitted(st: &SheetSession, index: usize) -> Fitted {
    let book = st.session.workbook();
    let sheet = &book.sheets[index];
    let mut fitted = Fitted::default();
    // A .csv has no widths at all, so every column gets the room its text needs.
    if matches!(st.session.format(), SessionFormat::Delimited(_)) {
        let mut longest = BTreeMap::new();
        for (at, _) in sheet.cells.row_band(0, FITTED_ROWS) {
            let length = st.session.cell_display(index, at).chars().count() as i64;
            let most = longest.entry(at.col).or_insert(0);
            *most = length.max(*most);
        }
        // The same room a character gets when a column is fitted on the computer.
        let wide = |length: i64| (length * 117 + 300).clamp(DEFAULT_COL_WIDTH, 420 * TWIPS);
        fitted.cols = longest
            .into_iter()
            .map(|(col, length)| (col, wide(length)))
            .collect();
    }
    let usual = sheet.rows.default.unwrap_or(DEFAULT_ROW_HEIGHT);
    let mut tallest = BTreeMap::new();
    for (at, cell) in sheet.cells.iter() {
        let Some(style) = cell.style.and_then(|style| book.styles.get(style)) else {
            continue;
        };
        let size = i64::from(
            style
                .font_size_hp
                .or(book.default_font_size_hp)
                .unwrap_or(22),
        );
        if (size <= 23 && !style.wrap) || sheet.rows.sizes.contains_key(&at.row) {
            continue;
        }
        let text = st.session.cell_display(index, at);
        let merged = || sheet.merges.iter().any(|merge| merge.start == at);
        if text.is_empty() || (style.wrap && merged()) {
            continue;
        }
        let lines = if style.wrap {
            let width = sheet.columns.sizes.get(&at.col).copied();
            let width = width.or(sheet.columns.default).unwrap_or(DEFAULT_COL_WIDTH);
            // A letter is about half as wide as its font is tall.
            let across = ((width - 60) / (size * 5)).max(1);
            let rows_of = |line: &str| (line.chars().count() as i64 + across - 1) / across;
            text.lines().map(|line| rows_of(line).max(1)).sum()
        } else {
            1
        };
        // A line is 1.25 times its font's size, and a half point is 10 twips.
        let needed = (lines * size * 25 / 2 + 25).min(TALLEST);
        let most = tallest.entry(at.row).or_insert(usual);
        *most = needed.max(*most);
    }
    fitted.rows = tallest.into_iter().collect();
    fitted
}

fn geometry_of(st: &SheetSession, index: usize) -> Result<GridGeometry, String> {
    let sheet = sheet_of(st, index)?;
    let mut geometry = GridGeometry::for_sheet(sheet);
    let Some(fitted) = st.fitted.get(index) else {
        return Ok(geometry);
    };
    for &(col, width) in &fitted.cols {
        if !sheet.columns.sizes.contains_key(&col) && !sheet.hidden_cols.contains(&col) {
            geometry.columns.set_size(col, width);
        }
    }
    for &(row, height) in &fitted.rows {
        let hidden = sheet.hidden_rows.contains(&row) || sheet.filter_hidden.contains(&row);
        if !sheet.rows.sizes.contains_key(&row) && !hidden {
            geometry.rows.set_size(row, height);
        }
    }
    Ok(geometry)
}

pub(crate) fn info(id: &str) -> Result<Value, String> {
    with(id, |st| Ok(info_of(st)))
}

fn info_of(st: &SheetSession) -> Value {
    let sheets: Vec<Value> = st
        .session
        .workbook()
        .sheets
        .iter()
        .enumerate()
        .filter(|(_, sheet)| sheet.visibility == SheetVisibility::Visible)
        .map(|(index, sheet)| json!({ "index": index, "name": sheet.name }))
        .collect();
    json!({
        "sheets": sheets,
        "canUndo": st.session.can_undo(),
        "canRedo": st.session.can_redo(),
        "revision": st.revision,
    })
}

/// How far a sheet reaches: past its cells, merged cells, charts and pictures.
fn reach(sheet: &Sheet) -> (u32, u32) {
    let last = sheet.cells.last_row();
    let mut rows = last.map_or(0, |row| row + 1);
    let mut cols = last
        .and_then(|row| sheet.cells.last_col_in_rows(0, row))
        .map_or(0, |col| col + 1);
    let ends = sheet
        .merges
        .iter()
        .map(|merge| merge.end)
        .chain(sheet.charts.iter().map(|chart| chart.anchor.end));
    for end in ends {
        rows = rows.max(end.row + 1);
        cols = cols.max(end.col + 1);
    }
    (rows, cols)
}

/// Where every row and column starts, ending with where the last one stops.
pub(crate) fn grid(id: &str, index: usize) -> Result<Value, String> {
    with(id, |st| {
        let sheet = sheet_of(st, index)?;
        let geometry = geometry_of(st, index)?;
        let (used_rows, used_cols) = reach(sheet);
        let rows = (used_rows + SPARE_ROWS).max(MIN_ROWS);
        let cols = (used_cols + SPARE_COLS).max(MIN_COLS);
        let starts = |count: u32, offset: &dyn Fn(u32) -> i64| -> Vec<f64> {
            (0..=count)
                .map(|line| offset(line) as f64 / TWIPS as f64)
                .collect()
        };
        Ok(json!({
            "rows": starts(rows, &|line| geometry.rows.offset(line)),
            "cols": starts(cols, &|line| geometry.columns.offset(line)),
            "usedRows": used_rows,
            "usedCols": used_cols,
            "frozenRows": sheet.view.frozen_rows,
            "frozenCols": sheet.view.frozen_cols,
            "filtered": sheet.auto_filter.is_some(),
        }))
    })
}

/// One cell, or the whole merged cell it is part of.
pub(crate) fn cell(id: &str, index: usize, row: u32, col: u32) -> Result<Value, String> {
    with(id, |st| {
        let sheet = sheet_of(st, index)?;
        let merge = sheet.merges.iter().find(|merge| {
            (merge.start.row..=merge.end.row).contains(&row)
                && (merge.start.col..=merge.end.col).contains(&col)
        });
        let (start, end) = merge.map_or_else(
            || (CellRef::new(row, col), CellRef::new(row, col)),
            |merge| (merge.start, merge.end),
        );
        let found = sheet.cells.get(start);
        let hides_formula = sheet.protection.as_ref().is_some_and(|p| p.is_enabled())
            && found
                .and_then(|cell| cell.style)
                .and_then(|style| st.session.workbook().styles.get(style))
                .and_then(|style| style.formula_hidden)
                == Some(true);
        let style = found
            .and_then(|cell| cell.style)
            .and_then(|style| st.session.workbook().styles.get(style));
        let formula = found.is_some_and(|cell| cell.formula.is_some());
        let display = st.session.cell_display(index, start);
        let input = if formula && hides_formula {
            display.clone()
        } else {
            st.session.cell_input(index, start)
        };
        Ok(json!({
            "row": start.row, "col": start.col, "endRow": end.row, "endCol": end.col,
            "display": display, "input": input, "formula": formula && !hides_formula,
            "style": style.map_or(Value::Null, snapshot::style_json),
        }))
    })
}

pub(crate) fn act(id: &str, action: &str, payload: &Value) -> Result<Value, String> {
    with(id, |st| {
        let extra = actions::dispatch(st, action, payload)?;
        st.revision = st.revision.saturating_add(1);
        refit(st, matches!(action, "insertCols" | "deleteCols"));
        Ok(json!({ "info": info_of(st), "extra": extra }))
    })
}

/// Takes the last change back, or makes it again.
pub(crate) fn history(id: &str, back: bool) -> Result<Value, String> {
    let label = with(id, |st| {
        Ok(if back {
            st.session.undo_label()
        } else {
            st.session.redo_label()
        })
    })?;
    if back {
        super::undo(id.into())?;
    } else {
        super::redo(id.into())?;
    }
    with(id, |st| {
        refit(st, label.is_some_and(|label| label.ends_with(" columns")));
        Ok(info_of(st))
    })
}

/// The part of a sheet at `[x, y, width, height]`, `scale` pixels to the point.
pub(crate) fn draw(id: &str, index: usize, area: [i64; 4], scale: f64) -> Result<Vec<u8>, String> {
    with(id, |st| {
        let geometry = geometry_of(st, index)?;
        let [x, y, width, height] = area;
        let viewport = Viewport {
            x: x.max(0) * TWIPS,
            y: y.max(0) * TWIPS,
            width: width.clamp(1, 2048) * TWIPS,
            height: height.clamp(1, 2048) * TWIPS,
        };
        let dpi = (96.0 * scale.clamp(0.25, 4.0)).round() as u32;
        render_sheet_tile_png(st.session.workbook(), index, &geometry, &viewport, dpi)
            .map_err(|error| error.to_string())
    })
}
