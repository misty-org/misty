use super::*;

pub(crate) fn merge_hits(
    m: &crate::sheets::model::CellRange,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> bool {
    !(m.end.row < r0 || m.start.row > r1 || m.end.col < c0 || m.start.col > c1)
}

#[wasm_bindgen]
pub fn session_merge_cells(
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
        let Some(mut op) = current_sheet_metadata(session, sheet) else {
            return Ok(());
        };
        if let EditOperation::SetSheetMetadata { data, .. } = &mut op {
            let merges = &mut data.merges;
            merges.retain(|m| !merge_hits(m, r0, c0, r1, c1));
            if r0 != r1 || c0 != c1 {
                merges.push(CellRange::new(CellRef::new(r0, c0), CellRef::new(r1, c1)));
            }
        }
        session.edit(op).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_merge_hidden_count(sheet: usize, r0: u32, c0: u32, r1: u32, c1: u32) -> u32 {
    with_session(|s| {
        let Some(sh) = s.workbook().sheets.get(sheet) else {
            return 0;
        };
        let mut n = 0;
        for r in r0..=r1 {
            for c in c0..=c1 {
                if r == r0 && c == c0 {
                    continue;
                }
                let occupied = sh
                    .cells
                    .get(CellRef::new(r, c))
                    .is_some_and(|cell| cell.formula.is_some() || cell.value != CellValue::Empty);
                if occupied {
                    n += 1;
                }
            }
        }
        n
    })
    .unwrap_or(0)
}

#[wasm_bindgen]
pub fn session_merge_cells_discarding(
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
        merge_discarding(session, sheet, r0, c0, r1, c1)
    })
}

pub(crate) fn merge_discarding(
    session: &mut WorkbookSession,
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<(), JsError> {
    {
        let Some(mut merge_op) = current_sheet_metadata(session, sheet) else {
            return Ok(());
        };
        if let EditOperation::SetSheetMetadata { data, .. } = &mut merge_op {
            let merges = &mut data.merges;
            merges.retain(|m| !merge_hits(m, r0, c0, r1, c1));
            if r0 != r1 || c0 != c1 {
                merges.push(CellRange::new(CellRef::new(r0, c0), CellRef::new(r1, c1)));
            }
        }
        let mut ops = vec![merge_op];
        for r in r0..=r1 {
            for c in c0..=c1 {
                if r == r0 && c == c0 {
                    continue;
                }
                let at = CellRef::new(r, c);
                let existing = session
                    .workbook()
                    .sheets
                    .get(sheet)
                    .and_then(|s| s.cells.get(at));
                let Some(existing) = existing else { continue };
                if existing.formula.is_none() && existing.value == CellValue::Empty {
                    continue;
                }
                match existing.style {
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
    }
}

#[wasm_bindgen]
pub fn session_unmerge_cells(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let Some(mut op) = current_sheet_metadata(session, sheet) else {
            return Ok(());
        };
        if let EditOperation::SetSheetMetadata { data, .. } = &mut op {
            let merges = &mut data.merges;
            merges.retain(|m| !merge_hits(m, r0, c0, r1, c1));
        }
        session.edit(op).map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_range_stats(sheet: usize, r0: u32, c0: u32, r1: u32, c1: u32) -> String {
    with_session(|s| {
        let wb = s.workbook();
        let Some(sh) = wb.sheets.get(sheet) else {
            return "{\"count\":0,\"numeric\":0}".to_owned();
        };
        let (mut count, mut numeric, mut sum) = (0u64, 0u64, 0f64);
        let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
        for r in r0..=r1 {
            for c in c0..=c1 {
                let Some(cell) = sh.cells.get(CellRef::new(r, c)) else {
                    continue;
                };
                if cell.value.is_empty() {
                    continue;
                }
                count += 1;
                if let CellValue::Number(n) = cell.value {
                    numeric += 1;
                    sum += n;
                    min = min.min(n);
                    max = max.max(n);
                }
            }
        }
        if numeric == 0 {
            return format!("{{\"count\":{count},\"numeric\":0}}");
        }
        let avg = sum / numeric as f64;
        format!(
            "{{\"count\":{count},\"numeric\":{numeric},\"sum\":{sum},\"avg\":{avg},\"min\":{min},\"max\":{max}}}"
        )
    })
    .unwrap_or_else(|| "{\"count\":0,\"numeric\":0}".to_owned())
}

#[wasm_bindgen]
pub fn session_delete_rows(sheet: usize, at: u32, count: u32) -> Result<(), JsError> {
    guard_protected(sheet, at, 0, at.saturating_add(count.max(1) - 1), 0)?;
    commit_edit(EditOperation::DeleteRows { sheet, at, count })
}

#[wasm_bindgen]
pub fn session_insert_columns(sheet: usize, at: u32, count: u32) -> Result<(), JsError> {
    guard_protected(sheet, 0, at, 0, at.saturating_add(count.max(1) - 1))?;
    commit_edit(EditOperation::InsertColumns { sheet, at, count })
}

#[wasm_bindgen]
pub fn session_delete_columns(sheet: usize, at: u32, count: u32) -> Result<(), JsError> {
    guard_protected(sheet, 0, at, 0, at.saturating_add(count.max(1) - 1))?;
    commit_edit(EditOperation::DeleteColumns { sheet, at, count })
}

#[wasm_bindgen]
pub fn session_move_columns(sheet: usize, at: u32, count: u32, before: u32) -> Result<(), JsError> {
    let last = at.saturating_add(count.max(1) - 1);
    guard_protected(sheet, 0, at.min(before), 0, last.max(before))?;
    commit_edit(EditOperation::MoveColumns {
        sheet,
        at,
        count,
        before,
    })
}

#[wasm_bindgen]
pub fn session_move_rows(sheet: usize, at: u32, count: u32, before: u32) -> Result<(), JsError> {
    let last = at.saturating_add(count.max(1) - 1);
    guard_protected(sheet, at.min(before), 0, last.max(before), 0)?;
    commit_edit(EditOperation::MoveRows {
        sheet,
        at,
        count,
        before,
    })
}

#[wasm_bindgen]
pub fn session_set_valign(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    valign: &str,
) -> Result<(), JsError> {
    let value = VAlign::from_ooxml(if valign == "middle" { "center" } else { valign });
    apply_style_range(sheet, r0, c0, r1, c1, move |st| st.valign = value)
}

#[wasm_bindgen]
pub fn session_import_summary() -> String {
    with_session(|s| {
        let report = s.compatibility_report();
        if report.is_clean() {
            return String::new();
        }
        let mut dropped: Vec<String> = Vec::new();
        let mut degraded: Vec<String> = Vec::new();
        for e in report.entries() {
            match e.model {
                crate::sheets::import::ModelOutcome::Omitted => dropped.push(e.feature),
                crate::sheets::import::ModelOutcome::Degraded => degraded.push(e.feature),
                crate::sheets::import::ModelOutcome::Mapped => {}
            }
        }
        let mut parts = Vec::new();
        if !dropped.is_empty() {
            parts.push(format!("not read: {}", dropped.join(", ")));
        }
        if !degraded.is_empty() {
            parts.push(format!("partly read: {}", degraded.join(", ")));
        }
        parts.join("; ")
    })
    .unwrap_or_default()
}

#[wasm_bindgen]
pub fn session_sort_range_multi(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    key_cols: Vec<u32>,
    ascending: Vec<u8>,
) -> Result<(), JsError> {
    if key_cols.is_empty() || r1 <= r0 {
        return Ok(());
    }
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;

        struct RowCell {
            cell: Cell,
            formula: Option<Expr>,
        }
        struct Row {
            src_row: u32,
            keys: Vec<(u8, f64, String)>,
            blank: bool,
            hidden: bool,
            cells: Vec<Option<RowCell>>,
        }
        let mut rows: Vec<Row> = Vec::new();
        if let Some(sh) = session.workbook().sheets.get(sheet) {
            let wb = session.workbook();
            for r in r0..=r1 {
                let sort_key = |value: &CellValue| match value {
                    CellValue::Number(n) => (0u8, *n, String::new()),
                    CellValue::Bool(b) => (0, if *b { 1.0 } else { 0.0 }, String::new()),
                    CellValue::SharedString(id) | CellValue::InlineString(id) => (
                        1,
                        0.0,
                        wb.strings.get(*id).unwrap_or_default().to_lowercase(),
                    ),
                    CellValue::Error(_) => (2, 0.0, String::new()),
                    CellValue::Empty => (3, 0.0, String::new()),
                };
                let value_at = |col: u32| {
                    sh.cells
                        .get(CellRef::new(r, col))
                        .map(|c| c.value.clone())
                        .unwrap_or(CellValue::Empty)
                };
                let kv = value_at(key_cols[0]);
                let keys: Vec<(u8, f64, String)> =
                    key_cols.iter().map(|c| sort_key(&value_at(*c))).collect();
                let cells = (c0..=c1)
                    .map(|c| {
                        sh.cells.get(CellRef::new(r, c)).map(|cell| RowCell {
                            cell: cell.clone(),
                            formula: cell.formula.and_then(|h| wb.formula(h)).cloned(),
                        })
                    })
                    .collect();
                rows.push(Row {
                    src_row: r,
                    keys,
                    blank: kv.is_empty(),
                    hidden: sh.is_row_hidden(r),
                    cells,
                });
            }
        } else {
            return Ok(());
        }

        let (movable, _pinned): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(|r| !r.hidden);
        let slots: Vec<u32> = movable.iter().map(|r| r.src_row).collect();

        let (mut filled, empties): (Vec<Row>, Vec<Row>) =
            movable.into_iter().partition(|r| !r.blank);
        filled.sort_by(|a, b| {
            for (i, (ka, kb)) in a.keys.iter().zip(b.keys.iter()).enumerate() {
                let ord =
                    ka.0.cmp(&kb.0)
                        .then_with(|| ka.1.partial_cmp(&kb.1).unwrap_or(Ordering::Equal))
                        .then_with(|| ka.2.cmp(&kb.2));
                if ord != Ordering::Equal {
                    return if ascending.get(i).copied().unwrap_or(1) != 0 {
                        ord
                    } else {
                        ord.reverse()
                    };
                }
            }
            Ordering::Equal
        });
        filled.extend(empties);

        let mut ops = Vec::with_capacity(filled.len() * (c1 - c0 + 1) as usize);
        for (i, row) in filled.into_iter().enumerate() {
            let r = slots[i];
            let dr = r as i64 - row.src_row as i64;
            for (j, c) in (c0..=c1).enumerate() {
                let cell = row.cells[j].as_ref().map(|rc| {
                    let mut out = rc.cell.clone();
                    if let Some(expr) = &rc.formula {
                        let from = Origin::at(row.src_row, c);
                        let to = Origin::at(r, c);
                        let absolute = restore_at(expr, from, ABSOLUTE);
                        let shifted = restore_at(
                            &sort_reanchor(&absolute, dr, row.src_row, c0, c1),
                            ABSOLUTE,
                            to,
                        );
                        out.formula = Some(session.workbook_mut().store_formula(shifted));
                    }
                    out
                });
                ops.push(EditOperation::SetCell {
                    sheet,
                    at: CellRef::new(r, c),
                    cell,
                });
            }
        }
        if ops.is_empty() {
            return Ok(());
        }
        let mut sort = crate::sheets::model::SortState::default();
        sort.attrs.insert(
            "ref".to_owned(),
            format!(
                "{}{}:{}{}",
                crate::sheets::formula::column_to_letters(c0),
                r0 + 1,
                crate::sheets::formula::column_to_letters(c1),
                r1 + 1
            ),
        );
        for (i, &key) in key_cols.iter().enumerate() {
            let mut cond: std::collections::BTreeMap<String, String> = Default::default();
            cond.insert(
                "ref".to_owned(),
                format!(
                    "{}{}:{}{}",
                    crate::sheets::formula::column_to_letters(key),
                    r0 + 1,
                    crate::sheets::formula::column_to_letters(key),
                    r1 + 1
                ),
            );
            if ascending.get(i).copied().unwrap_or(1) == 0 {
                cond.insert("descending".to_owned(), "1".to_owned());
            }
            sort.conditions.push(cond);
        }
        if let Some(sh) = session.workbook().sheets.get(sheet).cloned() {
            let mut data = SheetMetadata::capture(&sh);
            data.sort_state = Some(sort);
            ops.push(EditOperation::set_sheet_metadata(sheet, data));
        }
        session.edit(EditOperation::Batch(ops)).map_err(js)
    })
}

pub(crate) fn ref_moves_with_row(r: &StoredRef, src_row: u32, c0: u32, c1: u32) -> bool {
    !r.row_absolute
        && r.sheet.is_none()
        && r.row == i64::from(src_row)
        && r.col >= i64::from(c0)
        && r.col <= i64::from(c1)
}

pub(crate) fn shifted_row(r: &StoredRef, dr: i64) -> StoredRef {
    let mut out = r.clone();
    out.row = (r.row + dr).max(0);
    out
}

pub(crate) fn sort_reanchor(expr: &Expr, dr: i64, src_row: u32, c0: u32, c1: u32) -> Expr {
    match expr {
        Expr::Reference(r) if ref_moves_with_row(r, src_row, c0, c1) => {
            Expr::Reference(shifted_row(r, dr))
        }
        Expr::Range(a, b)
            if ref_moves_with_row(a, src_row, c0, c1) && ref_moves_with_row(b, src_row, c0, c1) =>
        {
            Expr::Range(shifted_row(a, dr), shifted_row(b, dr))
        }
        Expr::Unary { op, operand } => Expr::Unary {
            op: *op,
            operand: Box::new(sort_reanchor(operand, dr, src_row, c0, c1)),
        },
        Expr::Binary { op, left, right } => Expr::Binary {
            op: *op,
            left: Box::new(sort_reanchor(left, dr, src_row, c0, c1)),
            right: Box::new(sort_reanchor(right, dr, src_row, c0, c1)),
        },
        Expr::Function { name, args } => Expr::Function {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| sort_reanchor(a, dr, src_row, c0, c1))
                .collect(),
        },
        other => other.clone(),
    }
}

#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn session_set_font_flags(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
) -> Result<(), JsError> {
    apply_style_range(sheet, r0, c0, r1, c1, move |st| {
        st.bold = bold;
        st.italic = italic;
        st.underline = underline.then_some(Underline::Single);
        st.strike = strike;
    })
}

#[wasm_bindgen]
pub fn session_set_rotation(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    rotation: u16,
) -> Result<(), JsError> {
    let rot = rotation.min(255);
    apply_style_range(sheet, r0, c0, r1, c1, move |st| st.rotation = rot)
}

#[cfg(test)]
mod move_tests {
    use super::{
        session_cell_input, session_cells, session_move_columns, session_new, session_set_cell,
        session_undo,
    };

    fn shown(row: u32, col: u32) -> String {
        let json = session_cells(0, row, col, row, col);
        let cells: Vec<serde_json::Value> = serde_json::from_str(&json).expect("cells are json");
        cells
            .iter()
            .find(|c| c["r"] == row && c["c"] == col)
            .and_then(|c| c["t"].as_str())
            .unwrap_or_default()
            .to_owned()
    }

    #[test]
    fn moving_a_column_through_the_binding_relocates_data_and_references() {
        session_new();
        session_set_cell(0, 0, 0, "1").unwrap();
        session_set_cell(0, 0, 1, "2").unwrap();
        session_set_cell(0, 0, 2, "3").unwrap();
        session_set_cell(0, 0, 7, "=B1*10").unwrap();
        session_set_cell(0, 0, 8, "=SUM(A1:C1)").unwrap();

        session_move_columns(0, 1, 1, 5).expect("drag B before F");

        assert_eq!(session_cell_input(0, 0, 1), "3", "C closed up behind B");
        assert_eq!(session_cell_input(0, 0, 4), "2", "B landed in column E");
        assert_eq!(
            session_cell_input(0, 0, 7),
            "=E1*10",
            "the reference followed the column"
        );
        assert_eq!(
            session_cell_input(0, 0, 8),
            "=SUM(A1:B1)",
            "the range the column was dragged out of shrinks to what survives"
        );

        assert_eq!(shown(0, 7), "20", "=E1*10 over the moved column");
        assert_eq!(
            shown(0, 8),
            "4",
            "SUM(A1:B1) is 1 + 3 now that B was dragged out of it"
        );
        session_set_cell(0, 0, 4, "5").unwrap();
        assert_eq!(shown(0, 7), "50", "an edit after the move still propagates");

        session_undo().expect("undo");
        session_undo().expect("undo");
        assert_eq!(session_cell_input(0, 0, 1), "2");
        assert_eq!(session_cell_input(0, 0, 2), "3");
        assert_eq!(session_cell_input(0, 0, 7), "=B1*10");
        assert_eq!(session_cell_input(0, 0, 8), "=SUM(A1:C1)");
        assert_eq!(shown(0, 8), "6");
    }
}
