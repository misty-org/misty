// SPDX-License-Identifier: Apache-2.0
// Ported from opencanvas (crates/oc-server/src/routes/history.rs), Copyright 2026 CasualOffice.

use misty_canvas_model::diff::{Limits, diff_docs};
use serde_json::Value;

use super::doc::from_state;

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub(crate) async fn canvas_history_diff(from: Vec<u8>, to: Vec<u8>) -> Result<Option<Value>, String> {
    blocking(move || {
        let old = from_state(&from)?;
        let new = from_state(&to)?;
        Ok(diff_docs(&old, &new, &Limits::default()).ok())
    })
    .await
}

#[tauri::command]
pub(crate) async fn canvas_history_restore(live: Vec<u8>, target: Vec<u8>) -> Result<Vec<u8>, String> {
    blocking(move || {
        let live = from_state(&live)?;
        let target = misty_canvas_model::doc_to_json(&from_state(&target)?);
        misty_canvas_model::restore::restore_update(&live, &target).map_err(|err| format!("This version can't be restored: {err}"))
    })
    .await
}
