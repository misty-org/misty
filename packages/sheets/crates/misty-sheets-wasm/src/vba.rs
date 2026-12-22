//! The read-only VBA viewer (`MACRO-05`, docs/99 §4): the VBA project a
//! macro-enabled workbook carries, decoded for **reading only**. Nothing here
//! runs VBA, edits it, or touches the bytes the next save writes.

use super::*;

/// The decoded VBA project as JSON:
///
/// `{"present":bool, "error":string|null, "name":string, "codePage":number,
///   "codePageSupported":bool,
///   "modules":[{"name","kind","source":string|null,"error":string|null}]}`
///
/// `kind` is `standard`, `class`, `document` or `designer`. A project that
/// will not decode has `error` set and no modules; a module that will not
/// decode has its own `error` and a null `source`, and the others still read.
/// Every key is always present.
#[wasm_bindgen]
pub fn session_vba_modules() -> String {
    let absent = || {
        serde_json::json!({
            "present": false, "error": null, "name": "", "codePage": 0,
            "codePageSupported": true, "modules": [],
        })
    };
    let value = with_session(|s| match s.vba_project() {
        None => absent(),
        Some(Err(e)) => serde_json::json!({
            "present": true, "error": e.to_string(), "name": "", "codePage": 0,
            "codePageSupported": true, "modules": [],
        }),
        Some(Ok(p)) => serde_json::json!({
            "present": true,
            "error": null,
            "name": p.name,
            "codePage": p.code_page,
            "codePageSupported": p.code_page_supported,
            "modules": p.modules.iter().map(|m| serde_json::json!({
                "name": m.name,
                "kind": m.kind.as_str(),
                "source": m.source.as_ref().ok(),
                "error": m.source.as_ref().err().map(ToString::to_string),
            })).collect::<Vec<_>>(),
        }),
    })
    .unwrap_or_else(absent);
    value.to_string()
}
