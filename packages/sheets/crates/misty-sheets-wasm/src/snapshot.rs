//! Workbook snapshots, and undo.

use super::*;

/// Replace the workbook with a normalized-model snapshot.
///
/// # Errors
///
/// If the bytes are not a snapshot this engine can read — including one written
/// by a different `SCHEMA_VERSION`, which is refused rather than half-loaded.
#[wasm_bindgen]
pub fn session_load_snapshot(bytes: &[u8]) -> Result<(), JsError> {
    // `from_snapshot`, not bare `serde_json`: the snapshot format carries a
    // `SCHEMA_VERSION` and refuses a version it does not know, and the server
    // writes it with the matching `to_snapshot`. Reading it as a plain
    // `Workbook` happens to work today and would fail the first time the schema
    // moved — at runtime, in a browser, on somebody's document.
    // Parsed before anything is replaced, so a snapshot this cannot read
    // leaves the open document untouched rather than half-loaded. (Not tested
    // natively: constructing the `JsError` that failure returns panics off
    // wasm, and a test that cannot run is worse than one that is missing.)
    let workbook = Workbook::from_snapshot(bytes).map_err(js)?;
    // Installed directly, not through `set_session`, so the undo bound that
    // function applies to every other session is applied here by hand.
    let mut session = WorkbookSession::from_workbook(workbook);
    session.set_undo_depth(Some(crate::EDITOR_UNDO_DEPTH));
    SESSION.with(|cell| {
        *cell.borrow_mut() = Some(session);
    });
    Ok(())
}

/// The workbook as a snapshot.
#[wasm_bindgen]
pub fn session_snapshot() -> Result<Vec<u8>, JsError> {
    SESSION.with(|cell| {
        let guard = cell.borrow();
        let session = guard.as_ref().ok_or_else(|| JsError::new("no session"))?;
        session.workbook().to_snapshot().map_err(js)
    })
}

/// A mark for [`session_group_undo_since`], taken before the edits of one
/// gesture; `-1` with no session.
#[wasm_bindgen]
#[must_use]
pub fn session_undo_mark() -> f64 {
    with_session(|s| s.undo_mark() as f64).unwrap_or(-1.0)
}

/// Make everything applied since [`session_undo_mark`] one undo step — the
/// value typed and the column widening it caused (`XL-UX-036`). Returns
/// whether the history was regrouped.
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

/// Undo the last edit.
#[wasm_bindgen]
pub fn session_undo() -> Result<(), JsError> {
    SESSION.with(|cell| {
        let mut guard = cell.borrow_mut();
        let session = guard.as_mut().ok_or_else(|| JsError::new("no session"))?;
        session.undo().map_err(js)
    })
}
