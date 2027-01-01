use super::*;

#[wasm_bindgen]
pub fn session_rename_sheet(index: usize, name: &str) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let name = name.trim();
        if name.is_empty() {
            return Err(JsError::new("sheet name cannot be empty"));
        }
        let wb = session.workbook();
        if wb
            .sheets
            .iter()
            .enumerate()
            .any(|(i, sh)| i != index && sh.name == name)
        {
            return Err(JsError::new("a sheet with that name already exists"));
        }
        if index >= wb.sheets.len() {
            return Ok(());
        }
        session
            .edit(EditOperation::RenameSheet {
                index,
                name: name.to_owned(),
            })
            .map_err(js)?;
        Ok(())
    })
}

#[wasm_bindgen]
pub fn session_delete_sheet(index: usize) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        if session.workbook().sheets.len() <= 1 {
            return Err(JsError::new("cannot delete the last sheet"));
        }
        if index >= session.workbook().sheets.len() {
            return Ok(());
        }
        session
            .edit(EditOperation::RemoveSheet { index })
            .map_err(js)?;
        Ok(())
    })
}

#[wasm_bindgen]
pub fn session_move_sheet(from: usize, to: usize) -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let len = session.workbook().sheets.len();
        if from >= len || to >= len || from == to {
            return Ok(());
        }
        session
            .edit(EditOperation::MoveSheet { from, to })
            .map_err(js)?;
        Ok(())
    })
}

#[wasm_bindgen]
pub fn session_duplicate_sheet(index: usize) -> Result<usize, JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        let len = session.workbook().sheets.len();
        let mut clone = match session.workbook().sheets.get(index) {
            Some(src) => src.clone(),
            None => return Err(JsError::new("no such sheet")),
        };
        clone.id = SheetId(Id::from_parts(0x5348, 2000 + len as u64));
        let base = clone.name.clone();
        let mut n = 2;
        let mut name = format!("{base} ({n})");
        while session.workbook().sheets.iter().any(|sh| sh.name == name) {
            n += 1;
            name = format!("{base} ({n})");
        }
        clone.name = name;
        let at = index + 1;
        session
            .edit(EditOperation::InsertSheet {
                index: at,
                sheet: Box::new(clone),
            })
            .map_err(js)?;
        Ok(at)
    })
}

#[wasm_bindgen]
pub fn session_set_tab_color(sheet: usize, hex: &str) -> Result<(), JsError> {
    let cleaned = hex.trim().trim_start_matches('#');
    let color = if cleaned.len() == 6 && cleaned.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(cleaned.to_ascii_uppercase())
    } else {
        None
    };
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        if session.workbook().sheets.get(sheet).is_none() {
            return Ok(());
        }
        session
            .edit(EditOperation::SetTabColor { sheet, color })
            .map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_set_list_validation_range(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    source: &str,
) -> Result<(), JsError> {
    let source = source.trim().trim_start_matches('=').trim().to_owned();
    if source.is_empty() {
        return Err(JsError::new("a list needs a source range"));
    }
    edit_sheet_metadata(sheet, move |_, data| {
        let (rr0, cc0, rr1, cc1) = (r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1));
        data.validations.retain(|v| {
            !(v.range.start.row <= rr1
                && v.range.end.row >= rr0
                && v.range.start.col <= cc1
                && v.range.end.col >= cc0)
        });
        let mut rule = DataValidation::list(
            CellRange::new(CellRef::new(rr0, cc0), CellRef::new(rr1, cc1)),
            Vec::new(),
        );
        rule.formula1 = source.clone();
        data.validations.push(rule);
    })
}

#[wasm_bindgen]
pub fn session_set_list_validation(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    values: Vec<String>,
) -> Result<(), JsError> {
    edit_sheet_metadata(sheet, move |_, data| {
        let (rr0, cc0, rr1, cc1) = (r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1));
        data.validations.retain(|v| {
            !(v.range.start.row <= rr1
                && v.range.end.row >= rr0
                && v.range.start.col <= cc1
                && v.range.end.col >= cc0)
        });
        let clean: Vec<String> = values
            .into_iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        if !clean.is_empty() {
            data.validations.push(DataValidation::list(
                CellRange::new(CellRef::new(rr0, cc0), CellRef::new(rr1, cc1)),
                clean,
            ));
        }
    })
}

#[wasm_bindgen]
pub fn session_set_cell_protection(
    sheet: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    which: &str,
    on: bool,
) -> Result<(), JsError> {
    let which = which.to_owned();
    apply_style_range(sheet, r0, c0, r1, c1, move |st| match which.as_str() {
        "locked" => st.locked = (!on).then_some(false),
        "hidden" => st.formula_hidden = on.then_some(true),
        _ => {}
    })
}

#[wasm_bindgen]
pub fn session_cell_protection(sheet: usize, row: u32, col: u32) -> String {
    with_session(|s| {
        let wb = s.workbook();
        let style = wb
            .sheets
            .get(sheet)
            .and_then(|sh| sh.cells.get(CellRef::new(row, col)))
            .and_then(|c| c.style)
            .and_then(|id| wb.styles.get(id));
        format!(
            "{{\"locked\":{},\"hidden\":{}}}",
            style.and_then(|st| st.locked).unwrap_or(true),
            style.and_then(|st| st.formula_hidden).unwrap_or(false)
        )
    })
    .unwrap_or_else(|| "{\"locked\":true,\"hidden\":false}".to_owned())
}

#[wasm_bindgen]
pub fn session_range_protection(sheet: usize, r0: u32, c0: u32, r1: u32, c1: u32) -> String {
    let (r0, r1) = (r0.min(r1), r0.max(r1));
    let (c0, c1) = (c0.min(c1), c0.max(c1));
    with_session(|s| {
        let wb = s.workbook();
        let mut locked = (false, false);
        let mut hidden = (false, false);
        let mut stored: u64 = 0;
        if let Some(sh) = wb.sheets.get(sheet) {
            for (at, cell) in sh.cells.iter() {
                if at.row < r0 || at.row > r1 || at.col < c0 || at.col > c1 {
                    continue;
                }
                stored += 1;
                let st = cell.style.and_then(|id| wb.styles.get(id));
                if st.and_then(|st| st.locked).unwrap_or(true) {
                    locked.0 = true;
                } else {
                    locked.1 = true;
                }
                if st.and_then(|st| st.formula_hidden).unwrap_or(false) {
                    hidden.0 = true;
                } else {
                    hidden.1 = true;
                }
            }
        }
        let area = u64::from(r1 - r0 + 1) * u64::from(c1 - c0 + 1);
        if stored < area {
            locked.0 = true;
            hidden.1 = true;
        }
        let tri = |(on, off): (bool, bool)| match (on, off) {
            (true, true) => "null",
            (true, false) => "true",
            _ => "false",
        };
        format!("{{\"locked\":{},\"hidden\":{}}}", tri(locked), tri(hidden))
    })
    .unwrap_or_else(|| "{\"locked\":true,\"hidden\":false}".to_owned())
}

#[wasm_bindgen]
pub fn session_page_setup(sheet: usize) -> String {
    with_session(|s| {
        let p = &s.workbook().sheets.get(sheet)?.print;
        let mut items: Vec<String> = Vec::new();
        let mut push = |group: &str, map: &std::collections::BTreeMap<String, String>| {
            for (k, v) in map {
                items.push(format!(
                    "{}:{}",
                    json_string(&format!("{group}.{k}")),
                    json_string(v)
                ));
            }
        };
        push("page", &p.page);
        push("margins", &p.margins);
        push("options", &p.options);
        push("setupPr", &p.setup_pr);
        push("hf", &p.header_footer_text);
        Some(format!("{{{}}}", items.join(",")))
    })
    .flatten()
    .unwrap_or_else(|| "{}".to_owned())
}

#[wasm_bindgen]
pub fn session_active_sheet() -> usize {
    with_session(|s| {
        s.workbook()
            .sheets
            .iter()
            .position(|sh| {
                sh.view.tab_selected
                    && sh.visibility == crate::sheets::model::SheetVisibility::Visible
            })
            .unwrap_or(0)
    })
    .unwrap_or(0)
}

#[wasm_bindgen]
pub fn session_set_active_sheet(index: usize) -> bool {
    SESSION.with(|cell| {
        cell.borrow_mut()
            .as_mut()
            .is_some_and(|s| s.set_active_sheet(index))
    })
}

#[wasm_bindgen]
pub fn session_sheet_visibility() -> String {
    with_session(|s| {
        let items: Vec<String> = s
            .workbook()
            .sheets
            .iter()
            .map(|sheet| json_string(sheet.visibility.ooxml().unwrap_or("visible")))
            .collect();
        format!("[{}]", items.join(","))
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[wasm_bindgen]
pub fn session_set_sheet_visibility(index: usize, state: &str) -> Result<(), JsError> {
    {
        let next = SheetVisibility::from_ooxml(state);
        if !next.is_visible() {
            let visible = with_session(|s| {
                s.workbook()
                    .sheets
                    .iter()
                    .enumerate()
                    .filter(|(i, sh)| *i != index && sh.visibility.is_visible())
                    .count()
            })
            .unwrap_or(0);
            if visible == 0 {
                return Err(JsError::new("a workbook needs at least one visible sheet"));
            }
        }
        edit_sheet_metadata(index, move |_, data| {
            data.visibility = next;
        })
    }
}

#[wasm_bindgen]
pub fn session_sheet_names() -> String {
    with_session(|s| {
        let names: Vec<String> = s
            .workbook()
            .sheets
            .iter()
            .map(|sheet| json_string(&sheet.name))
            .collect();
        format!("[{}]", names.join(","))
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[wasm_bindgen]
pub fn session_used_bounds(sheet: usize) -> String {
    with_session(|s| {
        let mut rows = 0u32;
        let mut cols = 0u32;
        if let Some(sheet) = s.workbook().sheets.get(sheet) {
            for (at, _) in sheet.cells.iter() {
                rows = rows.max(at.row + 1);
                cols = cols.max(at.col + 1);
            }
        }
        format!("{{\"rows\":{rows},\"cols\":{cols}}}")
    })
    .unwrap_or_else(|| "{\"rows\":0,\"cols\":0}".to_owned())
}

#[wasm_bindgen]
#[must_use]
pub fn session_data_bar_style() -> String {
    let style = crate::sheets::render::data_bar_style();
    format!(
        r#"{{"padX":{},"padY":{},"alpha":{},"defaultColor":"{}"}}"#,
        style.pad_x, style.pad_y, style.alpha, style.default_color
    )
}

#[cfg(test)]
mod active_sheet_tests {
    use super::*;
    use crate::sheets::wasm::history::session_edits_applied;

    fn three_sheets() -> Workbook {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        for (i, name) in ["One", "Two", "Three"].into_iter().enumerate() {
            wb.sheets
                .push(Sheet::new(SheetId(Id::from_parts(2, i as u64 + 1)), name));
        }
        wb
    }

    #[test]
    fn the_sheet_left_open_is_the_one_the_file_opens_on() {
        set_session(WorkbookSession::from_workbook(three_sheets()));
        let applied = session_edits_applied();
        assert!(session_set_active_sheet(2));
        assert_eq!(session_edits_applied(), applied);
        assert_eq!(session_active_sheet(), 2);
        let bytes =
            with_session(|s| s.save_as(crate::sheets::sdk::SessionFormat::Xlsx).unwrap()).unwrap();
        set_session(WorkbookSession::open(bytes).unwrap());
        assert_eq!(session_active_sheet(), 2);
    }
}
