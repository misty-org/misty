use super::*;

#[wasm_bindgen]
pub fn session_edits_applied() -> f64 {
    with_session(|s| s.edits_applied() as f64).unwrap_or(0.0)
}

#[wasm_bindgen]
pub fn session_redo_label() -> String {
    with_session(|s| s.redo_label().unwrap_or_default().to_owned()).unwrap_or_default()
}

#[wasm_bindgen]
pub fn session_clear_history() {
    SESSION.with(|cell| {
        if let Some(session) = cell.borrow_mut().as_mut() {
            session.clear_history();
        }
    });
}

#[wasm_bindgen]
#[must_use]
pub fn register_font(bytes: &[u8]) -> bool {
    crate::sheets::render::register_face(bytes.to_vec())
}

#[wasm_bindgen]
pub fn session_redo() -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        session.redo().map_err(js)
    })
}

#[wasm_bindgen]
pub fn session_can_undo() -> bool {
    with_session(|s| s.can_undo()).unwrap_or(false)
}

#[wasm_bindgen]
pub fn session_can_redo() -> bool {
    with_session(|s| s.can_redo()).unwrap_or(false)
}

#[wasm_bindgen]
pub fn session_save() -> Result<Vec<u8>, JsError> {
    SESSION.with(|cell| {
        let guard = cell.borrow();
        let session = guard.as_ref().ok_or_else(|| JsError::new("no session"))?;
        session
            .save_as(crate::sheets::sdk::SessionFormat::Xlsx)
            .map_err(js)
    })
}

#[cfg(test)]
mod undo_depth_tests {
    use super::*;

    #[test]
    fn an_installed_session_keeps_a_hundred_undo_steps() {
        let mut wb = Workbook::new(Id::from_parts(1, 1));
        wb.sheets
            .push(Sheet::new(SheetId(Id::from_parts(2, 1)), "Sheet1"));
        set_session(WorkbookSession::from_workbook(wb));
        SESSION.with(|cell| {
            let mut guard = cell.borrow_mut();
            let s = guard.as_mut().unwrap();
            for n in 0..150 {
                s.edit(EditOperation::SetValue {
                    sheet: 0,
                    at: CellRef::new(n, 0),
                    value: CellValue::Number(f64::from(n)),
                })
                .unwrap();
            }
            let mut steps = 0;
            while s.can_undo() && steps < 1000 {
                s.undo().unwrap();
                steps += 1;
            }
            assert_eq!(steps, 100);
        });
    }
}
