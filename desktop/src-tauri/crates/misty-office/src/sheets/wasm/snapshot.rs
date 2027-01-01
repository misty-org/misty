//! Workbook snapshots, and undo.

use super::*;

#[wasm_bindgen]
pub fn session_load_snapshot(bytes: &[u8]) -> Result<(), JsError> {
    let workbook = Workbook::from_snapshot(bytes).map_err(js)?;
    let mut session = WorkbookSession::from_workbook(workbook);
    session.set_undo_depth(Some(crate::sheets::wasm::EDITOR_UNDO_DEPTH));
    SESSION.with(|cell| {
        *cell.borrow_mut() = Some(session);
    });
    Ok(())
}

#[wasm_bindgen]
pub fn session_snapshot() -> Result<Vec<u8>, JsError> {
    SESSION.with(|cell| {
        let guard = cell.borrow();
        let session = guard.as_ref().ok_or_else(|| JsError::new("no session"))?;
        session.workbook().to_snapshot().map_err(js)
    })
}

#[wasm_bindgen]
#[must_use]
pub fn session_undo_mark() -> f64 {
    with_session(|s| s.undo_mark() as f64).unwrap_or(-1.0)
}

#[wasm_bindgen]
pub fn session_group_undo_since(mark: f64) -> bool {
    if mark.is_nan() || mark < 0.0 {
        return false;
    }
    SESSION.with(|cell| {
        cell.borrow_mut()
            .as_mut()
            .is_some_and(|s| s.group_undo_since(mark as u64))
    })
}

#[wasm_bindgen]
pub fn session_undo() -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        session.undo().map_err(js)
    })
}
