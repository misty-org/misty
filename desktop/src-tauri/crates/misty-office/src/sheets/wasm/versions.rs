use super::*;
use crate::sheets::transaction::version::VersionKind;

fn kind_from(name: &str) -> Result<VersionKind, JsError> {
    match name {
        "autosave" => Ok(VersionKind::Autosave),
        "saved" => Ok(VersionKind::Saved),
        "named" => Ok(VersionKind::Named),
        other => Err(JsError::new(&format!(
            "unknown version kind `{other}`; expected autosave, saved or named"
        ))),
    }
}

#[wasm_bindgen]
pub fn session_capture_version(
    kind: &str,
    name: Option<String>,
    at_ms: f64,
) -> Result<String, JsError> {
    let kind = kind_from(kind)?;
    let name = name.filter(|n| !n.trim().is_empty());
    with_session_mut(|s| {
        let captured = s.capture_version(kind, name, at_ms as i64)?;
        Ok(serde_json::json!({
            "id": captured.id.0,
            "stored": captured.stored,
            "evicted": captured.evicted.iter().map(|v| v.0).collect::<Vec<_>>(),
        })
        .to_string())
    })
}

#[wasm_bindgen]
pub fn session_versions() -> String {
    with_session(|s| {
        let mut out: Vec<serde_json::Value> = s
            .versions()
            .visible()
            .map(|v| {
                serde_json::json!({
                    "id": v.id.0,
                    "kind": match v.kind {
                        VersionKind::Autosave => "autosave",
                        VersionKind::Saved => "saved",
                        VersionKind::Named => "named",
                    },
                    "name": v.name,
                    "at": v.captured_at_ms,
                    "revision": v.revision,
                    "bytes": v.byte_len,
                })
            })
            .collect();
        out.reverse();
        serde_json::Value::Array(out).to_string()
    })
    .unwrap_or_else(|| "[]".to_owned())
}

#[wasm_bindgen]
pub fn session_versions_bytes() -> f64 {
    with_session(|s| s.versions().total_bytes() as f64).unwrap_or(0.0)
}

#[wasm_bindgen]
pub fn session_hide_version(id: f64) -> bool {
    with_session_mut(|s| {
        Ok(s.versions_mut()
            .hide(crate::sheets::transaction::version::VersionId(id as u64)))
    })
    .unwrap_or(false)
}

#[wasm_bindgen]
pub fn session_plan_restore(id: f64) -> Result<String, JsError> {
    with_session_mut(|s| {
        let report = s.plan_restore(crate::sheets::transaction::version::VersionId(id as u64))?;
        Ok(serde_json::json!({
            "cellsChanged": report.cells_changed,
            "sheetsAdded": report.sheets_added,
            "sheetsRemoved": report.sheets_removed,
            "empty": report.is_empty(),
            "unexpressed": report
                .unexpressed
                .iter()
                .map(|u| format!("{u:?}"))
                .collect::<Vec<_>>(),
        })
        .to_string())
    })
}

#[wasm_bindgen]
pub fn session_restore_version(id: f64, at_ms: f64) -> Result<String, JsError> {
    with_session_mut(|s| {
        let done = s.restore_version(
            crate::sheets::transaction::version::VersionId(id as u64),
            at_ms as i64,
        )?;
        Ok(serde_json::json!({
            "restoredFrom": done.restored_from.0,
            "preserved": done.preserved.map(|v| v.0),
            "cellsChanged": done.report.cells_changed,
            "sheetsAdded": done.report.sheets_added,
            "sheetsRemoved": done.report.sheets_removed,
        })
        .to_string())
    })
}
