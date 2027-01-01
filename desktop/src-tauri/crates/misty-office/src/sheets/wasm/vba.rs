use super::*;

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
