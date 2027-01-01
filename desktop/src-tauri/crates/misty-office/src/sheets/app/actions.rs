use crate::sheets::layout::adjust_format_decimals;
use crate::sheets::model::{BorderEdge, Borders, CellRange, CellRef, CellValue, HAlign, VAlign};
use crate::sheets::transaction::{CellShift, Operation, SheetMetadata};
use serde_json::{Value, json};

use super::address::{
    checked_cell_args, checked_range_args, read_sheet_range, resolve_sheet_idx, resolve_sheet_value,
};
use super::data_actions::{dispatch_data, validate_cell_input};
use super::objects_actions::dispatch_objects;
use super::{CopiedBlock, CopiedCell, SheetSession, clean_hex, parse_underline};

pub(super) fn u32_arg(p: &Value, key: &str, default: u32) -> u32 {
    p.get(key)
        .and_then(Value::as_u64)
        .map(|v| v as u32)
        .unwrap_or(default)
}

pub(super) fn usize_arg(p: &Value, key: &str, default: usize) -> usize {
    p.get(key)
        .and_then(Value::as_u64)
        .map(|v| v as usize)
        .unwrap_or(default)
}

pub(super) fn range_args(p: &Value) -> (u32, u32, u32, u32) {
    checked_range_args(p).unwrap_or_else(|_| {
        let r1 = u32_arg(p, "r1", 0);
        let c1 = u32_arg(p, "c1", 0);
        let r2 = u32_arg(p, "r2", r1);
        let c2 = u32_arg(p, "c2", c1);
        (r1.min(r2), c1.min(c2), r1.max(r2), c1.max(c2))
    })
}

fn checked_multi_range_args(p: &Value) -> Result<Vec<(u32, u32, u32, u32)>, String> {
    if let Some(arr) = p.get("ranges").and_then(Value::as_array) {
        if !arr.is_empty() {
            return arr.iter().map(checked_range_args).collect();
        }
    }
    Ok(vec![checked_range_args(p)?])
}

pub(super) fn capture_meta(st: &SheetSession, sheet: usize) -> Result<SheetMetadata, String> {
    let target = st
        .session
        .workbook()
        .sheets
        .get(sheet)
        .ok_or_else(|| "Sheet not found.".to_string())?;
    Ok(SheetMetadata::capture(target))
}

fn check_cell_editable(st: &SheetSession, sidx: usize, row: u32, col: u32) -> Result<(), String> {
    check_range_editable(st, sidx, (row, col, row, col))
}

/// Refuses a change that would reach a locked cell of a protected sheet.
pub(super) fn check_range_editable(
    st: &SheetSession,
    sidx: usize,
    (r1, c1, r2, c2): (u32, u32, u32, u32),
) -> Result<(), String> {
    let wb = st.session.workbook();
    let Some(sh) = wb.sheets.get(sidx) else {
        return Ok(());
    };
    if !sh.protection.as_ref().is_some_and(|p| p.is_enabled()) {
        return Ok(());
    }
    let locked = |row: u32, col: u32| {
        sh.cells
            .get(CellRef::new(row, col))
            .and_then(|c| c.style)
            .and_then(|sid| wb.styles.get(sid))
            .and_then(|s| s.locked)
            .unwrap_or(true)
    };
    if (r1..=r2).any(|row| (c1..=c2).any(|col| locked(row, col))) {
        return Err("The cell you are trying to change is on a protected sheet.".to_string());
    }
    Ok(())
}

fn make_edge(style: &str, color: Option<String>) -> BorderEdge {
    BorderEdge {
        style: style.to_string(),
        color,
    }
}

fn apply_border_choice(
    borders: &mut Borders,
    choice: &str,
    edge_style: &str,
    edge_color: Option<String>,
    row: u32,
    col: u32,
    r1: u32,
    c1: u32,
    r2: u32,
    c2: u32,
) {
    match choice {
        "none" => {
            borders.top = None;
            borders.right = None;
            borders.bottom = None;
            borders.left = None;
        }
        "all" => {
            borders.top = Some(make_edge(edge_style, edge_color.clone()));
            borders.right = Some(make_edge(edge_style, edge_color.clone()));
            borders.bottom = Some(make_edge(edge_style, edge_color.clone()));
            borders.left = Some(make_edge(edge_style, edge_color));
        }
        "outer" => {
            if row == r1 {
                borders.top = Some(make_edge(edge_style, edge_color.clone()));
            }
            if row == r2 {
                borders.bottom = Some(make_edge(edge_style, edge_color.clone()));
            }
            if col == c1 {
                borders.left = Some(make_edge(edge_style, edge_color.clone()));
            }
            if col == c2 {
                borders.right = Some(make_edge(edge_style, edge_color));
            }
        }
        "inner" => {
            if row > r1 {
                borders.top = Some(make_edge(edge_style, edge_color.clone()));
            }
            if row < r2 {
                borders.bottom = Some(make_edge(edge_style, edge_color.clone()));
            }
            if col > c1 {
                borders.left = Some(make_edge(edge_style, edge_color.clone()));
            }
            if col < c2 {
                borders.right = Some(make_edge(edge_style, edge_color));
            }
        }
        "top" => {
            if row == r1 {
                borders.top = Some(make_edge(edge_style, edge_color));
            }
        }
        "bottom" => {
            if row == r2 {
                borders.bottom = Some(make_edge(edge_style, edge_color));
            }
        }
        "left" => {
            if col == c1 {
                borders.left = Some(make_edge(edge_style, edge_color));
            }
        }
        "right" => {
            if col == c2 {
                borders.right = Some(make_edge(edge_style, edge_color));
            }
        }
        _ => {}
    }
}

pub(super) fn dispatch(st: &mut SheetSession, action: &str, p: &Value) -> Result<Value, String> {
    if action == "setActiveSheet" {
        let sel = p
            .get("sheet")
            .or_else(|| p.get("name"))
            .or_else(|| p.get("index"))
            .ok_or_else(|| "Missing `sheet`, `name`, or `index` for setActiveSheet.".to_string())?;
        let idx = resolve_sheet_value(st, sel)?;
        st.active_sheet = idx;
        st.session.set_active_sheet(idx);
        return Ok(json!({ "activeSheet": idx }));
    }

    let sidx = resolve_sheet_idx(st, p)?;
    if action == "read" {
        return read_sheet_range(st, sidx, p);
    }
    if let Some(res) = dispatch_data(st, sidx, action, p) {
        return res;
    }
    if let Some(res) = dispatch_objects(st, sidx, action, p) {
        return res;
    }

    match action {
        "setCell" => {
            let (row, col) = checked_cell_args(p)?;
            let input = p.get("input").and_then(Value::as_str).unwrap_or("");
            check_cell_editable(st, sidx, row, col)?;
            validate_cell_input(st, sidx, row, col, input)?;
            let op = st.session.input_edit(sidx, CellRef::new(row, col), input);
            st.session.edit(op).map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "setCells" => {
            let edits = p
                .get("edits")
                .and_then(Value::as_array)
                .ok_or_else(|| "Missing edits array".to_string())?;
            let mut ops = Vec::with_capacity(edits.len());
            for item in edits {
                let (row, col) = checked_cell_args(item)?;
                let input = item.get("input").and_then(Value::as_str).unwrap_or("");
                check_cell_editable(st, sidx, row, col)?;
                validate_cell_input(st, sidx, row, col, input)?;
                ops.push(st.session.input_edit(sidx, CellRef::new(row, col), input));
            }
            let count = ops.len();
            if !ops.is_empty() {
                st.session
                    .edit(Operation::Batch(ops))
                    .map_err(|e| e.to_string())?;
            }
            Ok(json!({ "count": count, "changed": count > 0 }))
        }
        "clearRange" => {
            let ranges = checked_multi_range_args(p)?;
            let mode = p.get("mode").and_then(Value::as_str).unwrap_or("contents");
            let mut ops = Vec::new();
            for (r1, c1, r2, c2) in ranges {
                check_range_editable(st, sidx, (r1, c1, r2, c2))?;
                for r in r1..=r2 {
                    for c in c1..=c2 {
                        let at = CellRef::new(r, c);
                        match mode {
                            "all" => ops.push(Operation::ClearCell { sheet: sidx, at }),
                            "formats" => ops.push(Operation::SetStyle {
                                sheet: sidx,
                                at,
                                style: None,
                            }),
                            _ => ops.push(Operation::SetValue {
                                sheet: sidx,
                                at,
                                value: CellValue::Empty,
                            }),
                        }
                    }
                }
            }
            if !ops.is_empty() {
                st.session
                    .edit(Operation::Batch(ops))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Value::Null)
        }
        "applyStyle" => {
            let ranges = checked_multi_range_args(p)?;
            let patch = p.get("patch").unwrap_or(p);
            let edge_style = patch
                .get("borderStyle")
                .and_then(Value::as_str)
                .unwrap_or("thin");
            let edge_color = patch
                .get("borderColor")
                .and_then(Value::as_str)
                .and_then(clean_hex);
            let mut ops = Vec::new();
            for (r1, c1, r2, c2) in ranges {
                for r in r1..=r2 {
                    for c in c1..=c2 {
                        let at = CellRef::new(r, c);
                        let mut style = {
                            let wb = st.session.workbook();
                            wb.sheets
                                .get(sidx)
                                .and_then(|sh| sh.cells.get(at))
                                .and_then(|cell| cell.style)
                                .and_then(|sid| wb.styles.get(sid))
                                .cloned()
                                .unwrap_or_default()
                        };
                        if patch.get("clearStyle").and_then(Value::as_bool) == Some(true) {
                            ops.push(Operation::SetStyle {
                                sheet: sidx,
                                at,
                                style: None,
                            });
                            continue;
                        }
                        if let Some(v) = patch.get("bold").and_then(Value::as_bool) {
                            style.bold = v;
                        }
                        if let Some(v) = patch.get("italic").and_then(Value::as_bool) {
                            style.italic = v;
                        }
                        if let Some(v) = patch.get("underline").and_then(Value::as_bool) {
                            style.underline = parse_underline(v);
                        }
                        if let Some(v) = patch.get("strike").and_then(Value::as_bool) {
                            style.strike = v;
                        }
                        if let Some(v) = patch.get("wrap").and_then(Value::as_bool) {
                            style.wrap = v;
                        }
                        if let Some(v) = patch.get("fontName") {
                            style.font_name =
                                v.as_str().filter(|s| !s.is_empty()).map(str::to_string);
                        }
                        if let Some(v) = patch.get("fontSize").and_then(Value::as_f64) {
                            if v > 0.0 {
                                style.font_size_hp = Some((v * 2.0).round() as u32);
                            }
                        }
                        if let Some(v) = patch.get("fontColor") {
                            let hex = v.as_str().and_then(clean_hex);
                            style.set_font_color(hex, None);
                        }
                        if let Some(v) = patch.get("fillColor") {
                            let hex = v.as_str().and_then(clean_hex);
                            style.set_fill_color(hex, None);
                        }
                        if let Some(v) = patch.get("align") {
                            style.align = v.as_str().and_then(HAlign::from_ooxml);
                        }
                        if let Some(v) = patch.get("valign") {
                            style.valign = v.as_str().and_then(VAlign::from_ooxml);
                        }
                        if let Some(v) = patch.get("rotation").and_then(Value::as_u64) {
                            style.rotation = (v as u16).min(255);
                        }
                        if let Some(v) = patch.get("indent").and_then(Value::as_u64) {
                            style.indent = (v as u8).min(15);
                        }
                        if let Some(delta) = patch.get("indentDelta").and_then(Value::as_i64) {
                            style.indent = (style.indent as i64 + delta).clamp(0, 15) as u8;
                        }
                        if let Some(v) = patch.get("locked").and_then(Value::as_bool) {
                            style.locked = Some(v);
                        }
                        if let Some(v) = patch.get("formulaHidden").and_then(Value::as_bool) {
                            style.formula_hidden = Some(v);
                        }
                        if let Some(v) = patch.get("numberFormat") {
                            style.number_format = v
                                .as_str()
                                .filter(|s| !s.is_empty() && *s != "General")
                                .map(str::to_string);
                        }
                        if let Some(delta) = patch.get("decimalsDelta").and_then(Value::as_i64) {
                            style.number_format = Some(adjust_format_decimals(
                                style.number_format.as_deref().unwrap_or("General"),
                                delta as i32,
                            ));
                        }
                        if let Some(choice) = patch.get("border").and_then(Value::as_str) {
                            let mut b = style.border.clone().unwrap_or_default();
                            apply_border_choice(
                                &mut b,
                                choice,
                                edge_style,
                                edge_color.clone(),
                                r,
                                c,
                                r1,
                                c1,
                                r2,
                                c2,
                            );
                            style.border = if b.is_empty() { None } else { Some(b) };
                        }
                        let sid = if style.is_default() {
                            None
                        } else {
                            Some(st.session.workbook_mut().styles.intern(style))
                        };
                        ops.push(Operation::SetStyle {
                            sheet: sidx,
                            at,
                            style: sid,
                        });
                    }
                }
            }
            if !ops.is_empty() {
                st.session
                    .edit(Operation::Batch(ops))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Value::Null)
        }
        "copyStyle" => {
            let src_r = u32_arg(p, "srcRow", 0);
            let src_c = u32_arg(p, "srcCol", 0);
            let (r1, c1, r2, c2) = range_args(p);
            let src_style = st
                .session
                .workbook()
                .sheets
                .get(sidx)
                .and_then(|sh| sh.cells.get(CellRef::new(src_r, src_c)))
                .and_then(|c| c.style);
            let mut ops = Vec::new();
            for r in r1..=r2 {
                for c in c1..=c2 {
                    ops.push(Operation::SetStyle {
                        sheet: sidx,
                        at: CellRef::new(r, c),
                        style: src_style,
                    });
                }
            }
            if !ops.is_empty() {
                st.session
                    .edit(Operation::Batch(ops))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Value::Null)
        }
        "copyRange" => {
            let (r1, c1, r2, c2) = checked_range_args(p)?;
            let cut = p.get("cut").and_then(Value::as_bool).unwrap_or(false);
            let rows = r2 - r1 + 1;
            let cols = c2 - c1 + 1;
            let mut cells = Vec::with_capacity((rows * cols) as usize);
            let mut lines = Vec::with_capacity(rows as usize);
            for r in r1..=r2 {
                let mut row_txt = Vec::with_capacity(cols as usize);
                for c in c1..=c2 {
                    let at = CellRef::new(r, c);
                    let display = st.session.cell_display(sidx, at);
                    let (cell, style) = {
                        let wb = st.session.workbook();
                        let cell = wb.sheets.get(sidx).and_then(|sh| sh.cells.get(at)).cloned();
                        let style = cell
                            .as_ref()
                            .and_then(|ce| ce.style)
                            .and_then(|sid| wb.styles.get(sid))
                            .cloned();
                        (cell, style)
                    };
                    row_txt.push(display);
                    cells.push(CopiedCell { cell, style });
                }
                lines.push(row_txt.join("\t"));
            }
            st.clipboard = Some(CopiedBlock {
                source_sheet: sidx,
                r1,
                c1,
                rows,
                cols,
                cut_at: cut.then(|| st.session.edits_applied()),
                cells,
            });
            Ok(json!({ "tsv": lines.join("\n") }))
        }
        "pasteSpecial" => {
            let dst_r = u32_arg(p, "startRow", 0);
            let dst_c = u32_arg(p, "startCol", 0);
            let mode = p.get("mode").and_then(Value::as_str).unwrap_or("all");
            let transpose = p.get("transpose").and_then(Value::as_bool).unwrap_or(false);
            let Some(block) = st.clipboard.clone() else {
                return Err("Clipboard is empty.".to_string());
            };
            let (tall, wide) = if transpose {
                (block.cols, block.rows)
            } else {
                (block.rows, block.cols)
            };
            check_range_editable(st, sidx, (dst_r, dst_c, dst_r + tall - 1, dst_c + wide - 1))?;
            // Any change since the cut may have moved those cells or written in them, so then they stay.
            let moves = mode == "all" && block.cut_at == Some(st.session.edits_applied());
            if moves {
                let (r2, c2) = (block.r1 + block.rows - 1, block.c1 + block.cols - 1);
                check_range_editable(st, block.source_sheet, (block.r1, block.c1, r2, c2))?;
            }
            let mut ops = Vec::new();
            for (idx, item) in block.cells.iter().enumerate() {
                let dr = (idx as u32) / block.cols;
                let dc = (idx as u32) % block.cols;
                let (tr, tc) = if transpose {
                    (dst_r + dc, dst_c + dr)
                } else {
                    (dst_r + dr, dst_c + dc)
                };
                let target = CellRef::new(tr, tc);
                match mode {
                    "values" => {
                        let val = item
                            .cell
                            .as_ref()
                            .map(|c| c.value.clone())
                            .unwrap_or(CellValue::Empty);
                        ops.push(Operation::SetValue {
                            sheet: sidx,
                            at: target,
                            value: val,
                        });
                    }
                    "formulas" => {
                        let existing_style = st
                            .session
                            .workbook()
                            .sheets
                            .get(sidx)
                            .and_then(|sh| sh.cells.get(target))
                            .and_then(|c| c.style);
                        if let Some(cell) = &item.cell {
                            let mut next_cell = cell.clone();
                            next_cell.style = existing_style;
                            ops.push(Operation::SetCell {
                                sheet: sidx,
                                at: target,
                                cell: Some(next_cell),
                            });
                        } else {
                            ops.push(Operation::SetValue {
                                sheet: sidx,
                                at: target,
                                value: CellValue::Empty,
                            });
                        }
                    }
                    "formats" => {
                        let sid = item
                            .style
                            .as_ref()
                            .filter(|s| !s.is_default())
                            .map(|s| st.session.workbook_mut().styles.intern(s.clone()));
                        ops.push(Operation::SetStyle {
                            sheet: sidx,
                            at: target,
                            style: sid,
                        });
                    }
                    _ => {
                        // "all": formulas (shifted) + values + styles
                        let sid = item
                            .style
                            .as_ref()
                            .filter(|s| !s.is_default())
                            .map(|s| st.session.workbook_mut().styles.intern(s.clone()));
                        if let Some(cell) = &item.cell {
                            let mut next_cell = cell.clone();
                            next_cell.style = sid;
                            // Stored relative Expr automatically shifts when placed at `target`!
                            ops.push(Operation::SetCell {
                                sheet: sidx,
                                at: target,
                                cell: Some(next_cell),
                            });
                        } else {
                            ops.push(Operation::ClearCell {
                                sheet: sidx,
                                at: target,
                            });
                        }
                    }
                }
            }
            if moves {
                for r in block.r1..(block.r1 + block.rows) {
                    for c in block.c1..(block.c1 + block.cols) {
                        let in_dest = block.source_sheet == sidx
                            && r >= dst_r
                            && r < dst_r + tall
                            && c >= dst_c
                            && c < dst_c + wide;
                        if !in_dest {
                            ops.push(Operation::ClearCell {
                                sheet: block.source_sheet,
                                at: CellRef::new(r, c),
                            });
                        }
                    }
                }
                st.clipboard = None;
            }
            if !ops.is_empty() {
                st.session
                    .edit(Operation::Batch(ops))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Value::Null)
        }
        "mergeCells" => {
            let (r1, c1, r2, c2) = checked_range_args(p)?;
            if r1 == r2 && c1 == c2 {
                return Ok(Value::Null);
            }
            let new_range = CellRange::new(CellRef::new(r1, c1), CellRef::new(r2, c2));
            let mut meta = capture_meta(st, sidx)?;
            meta.merges.retain(|m| {
                m.end.row < r1 || m.start.row > r2 || m.end.col < c1 || m.start.col > c2
            });
            meta.merges.push(new_range);
            st.session
                .edit(Operation::set_sheet_metadata(sidx, meta))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "unmergeCells" => {
            let (r1, c1, r2, c2) = checked_range_args(p)?;
            let mut meta = capture_meta(st, sidx)?;
            let before = meta.merges.len();
            meta.merges.retain(|m| {
                m.end.row < r1 || m.start.row > r2 || m.end.col < c1 || m.start.col > c2
            });
            if meta.merges.len() != before {
                st.session
                    .edit(Operation::set_sheet_metadata(sidx, meta))
                    .map_err(|e| e.to_string())?;
            }
            Ok(Value::Null)
        }
        "insertRows" => {
            let at = u32_arg(p, "at", 0);
            let count = u32_arg(p, "count", 1).max(1);
            st.session
                .edit(Operation::InsertRows {
                    sheet: sidx,
                    at,
                    count,
                })
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "deleteRows" => {
            let at = u32_arg(p, "at", 0);
            let count = u32_arg(p, "count", 1).max(1);
            st.session
                .edit(Operation::DeleteRows {
                    sheet: sidx,
                    at,
                    count,
                })
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "insertCols" => {
            let at = u32_arg(p, "at", 0);
            let count = u32_arg(p, "count", 1).max(1);
            st.session
                .edit(Operation::InsertColumns {
                    sheet: sidx,
                    at,
                    count,
                })
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "deleteCols" => {
            let at = u32_arg(p, "at", 0);
            let count = u32_arg(p, "count", 1).max(1);
            st.session
                .edit(Operation::DeleteColumns {
                    sheet: sidx,
                    at,
                    count,
                })
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "insertCells" => {
            let (r1, c1, r2, c2) = range_args(p);
            let shift = match p.get("shift").and_then(Value::as_str).unwrap_or("down") {
                "right" => CellShift::Right,
                _ => CellShift::Down,
            };
            st.session
                .edit(Operation::ShiftCells {
                    sheet: sidx,
                    range: CellRange::new(CellRef::new(r1, c1), CellRef::new(r2, c2)),
                    shift,
                })
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "deleteCells" => {
            let (r1, c1, r2, c2) = range_args(p);
            let shift = match p.get("shift").and_then(Value::as_str).unwrap_or("up") {
                "left" => CellShift::Left,
                _ => CellShift::Up,
            };
            st.session
                .edit(Operation::ShiftCells {
                    sheet: sidx,
                    range: CellRange::new(CellRef::new(r1, c1), CellRef::new(r2, c2)),
                    shift,
                })
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "hideRows" => {
            let (r1, _, r2, _) = range_args(p);
            let mut meta = capture_meta(st, sidx)?;
            for r in r1..=r2 {
                meta.hidden_rows.insert(r);
            }
            st.session
                .edit(Operation::set_sheet_metadata(sidx, meta))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "unhideRows" => {
            let (r1, _, r2, _) = range_args(p);
            let mut meta = capture_meta(st, sidx)?;
            let all = p.get("all").and_then(Value::as_bool).unwrap_or(false);
            if all {
                meta.hidden_rows.clear();
            } else {
                for r in r1..=r2 {
                    meta.hidden_rows.remove(&r);
                }
            }
            st.session
                .edit(Operation::set_sheet_metadata(sidx, meta))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "hideCols" => {
            let (_, c1, _, c2) = range_args(p);
            let mut meta = capture_meta(st, sidx)?;
            for c in c1..=c2 {
                meta.hidden_cols.insert(c);
            }
            st.session
                .edit(Operation::set_sheet_metadata(sidx, meta))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "unhideCols" => {
            let (_, c1, _, c2) = range_args(p);
            let mut meta = capture_meta(st, sidx)?;
            let all = p.get("all").and_then(Value::as_bool).unwrap_or(false);
            if all {
                meta.hidden_cols.clear();
            } else {
                for c in c1..=c2 {
                    meta.hidden_cols.remove(&c);
                }
            }
            st.session
                .edit(Operation::set_sheet_metadata(sidx, meta))
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "setColWidth" => {
            let col = u32_arg(p, "col", 0);
            let width = p
                .get("widthPx")
                .and_then(Value::as_f64)
                .map(|px| (px.clamp(24.0, 800.0) * 15.0).round() as i64);
            st.session
                .edit(Operation::SetColumnWidth {
                    sheet: sidx,
                    col,
                    width,
                })
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "setRowHeight" => {
            let row = u32_arg(p, "row", 0);
            let height = p
                .get("heightPx")
                .and_then(Value::as_f64)
                .map(|px| (px.clamp(18.0, 400.0) * 15.0).round() as i64);
            st.session
                .edit(Operation::SetRowHeight {
                    sheet: sidx,
                    row,
                    height,
                })
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "autoFitCol" => {
            let col = u32_arg(p, "col", 0);
            let mut max_chars = 8usize;
            if let Some(sh) = st.session.workbook().sheets.get(sidx) {
                for (at, _) in sh.cells.iter() {
                    if at.col == col {
                        let len = st.session.cell_display(sidx, at).chars().count();
                        if len > max_chars {
                            max_chars = len;
                        }
                    }
                }
            }
            let px = ((max_chars as f64) * 7.8 + 20.0).clamp(64.0, 420.0);
            st.session
                .edit(Operation::SetColumnWidth {
                    sheet: sidx,
                    col,
                    width: Some((px * 15.0).round() as i64),
                })
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        "autoFitRow" => {
            let row = u32_arg(p, "row", 0);
            let mut max_lines = 1usize;
            if let Some(sh) = st.session.workbook().sheets.get(sidx) {
                for (at, _) in sh.cells.iter() {
                    if at.row == row {
                        let disp = st.session.cell_display(sidx, at);
                        let lines = disp.lines().count().max(1);
                        if lines > max_lines {
                            max_lines = lines;
                        }
                    }
                }
            }
            let px = ((max_lines as f64) * 20.0 + 6.0).clamp(24.0, 300.0);
            st.session
                .edit(Operation::SetRowHeight {
                    sheet: sidx,
                    row,
                    height: Some((px * 15.0).round() as i64),
                })
                .map_err(|e| e.to_string())?;
            Ok(Value::Null)
        }
        other => super::workbook_actions::dispatch_workbook(st, sidx, other, p),
    }
}
