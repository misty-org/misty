use serde_json::{json, Value};
use tauri::{
    plugin::{Builder, TauriPlugin},
    Emitter, EventTarget, Manager, Runtime, Webview,
};

use super::frames;

const MAX_BRIDGE_PAYLOAD_BYTES: usize = 1024 * 1024;

pub fn validate_bridge_request(
    label: &str,
    method: &str,
    params: &Value,
    gesture_token: Option<u64>,
) -> Result<(), String> {
    if !label.starts_with("misty-plugin-") {
        return Err("Only isolated plugin webviews may call plugin-bridge.".into());
    }
    if method.trim().is_empty() || method.len() > 128 {
        return Err("Invalid plugin-bridge method.".into());
    }
    let serialized_len = serde_json::to_string(params)
        .map(|s| s.len())
        .unwrap_or(usize::MAX);
    if serialized_len > MAX_BRIDGE_PAYLOAD_BYTES {
        return Err("Plugin bridge payload exceeds 1 MiB.".into());
    }
    if method == "shell.openExternal" {
        if gesture_token.is_none() {
            return Err("shell.openExternal requires a fresh user gesture.".into());
        }
        let target = params
            .get("url")
            .and_then(Value::as_str)
            .ok_or_else(|| "shell.openExternal requires a url string.".to_owned())?;
        let parsed = url::Url::parse(target).map_err(|_| "Invalid external URL.".to_owned())?;
        if !matches!(parsed.scheme(), "https" | "http") {
            return Err("Only http and https URLs are permitted.".into());
        }
    }
    Ok(())
}

#[tauri::command]
async fn call<R: Runtime>(
    webview: Webview<R>,
    method: String,
    params: Value,
    gesture_token: Option<u64>,
) -> Result<Value, String> {
    let label = webview.label();
    validate_bridge_request(label, &method, &params, gesture_token)?;
    let (frame_id, install_id, owner_label) = frames::owner_of(label)
        .ok_or_else(|| "Plugin frame is not registered.".to_owned())?;
    let current_url = webview
        .url()
        .map_err(|_| "Plugin frame has no committed URL.".to_owned())?;
    if !frames::origin_matches_install(&install_id, &current_url) {
        return Err("Plugin frame origin does not match its installed bundle.".into());
    }
    let payload = json!({
        "frameId": frame_id,
        "installId": install_id,
        "method": method,
        "params": params,
        "gestureToken": gesture_token,
    });
    webview
        .app_handle()
        .emit_to(
            EventTarget::webview(&owner_label),
            "misty://plugin-bridge",
            payload,
        )
        .map_err(|e| format!("Failed to forward plugin bridge message: {e}"))?;
    Ok(json!({ "ok": true }))
}

pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("plugin-bridge")
        .invoke_handler(tauri::generate_handler![call])
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_webview_label_payload_cap_and_gesture_on_open_external() {
        assert!(validate_bridge_request("window-1", "panel.ping", &json!({}), None).is_err());
        assert!(
            validate_bridge_request("misty-plugin-abc", "panel.ping", &json!({"k":"v"}), None)
                .is_ok()
        );
        assert!(validate_bridge_request(
            "misty-plugin-abc",
            "shell.openExternal",
            &json!({"url": "https://example.com"}),
            None
        )
        .is_err());
        assert!(validate_bridge_request(
            "misty-plugin-abc",
            "shell.openExternal",
            &json!({"url": "file:///etc/passwd"}),
            Some(123)
        )
        .is_err());
        assert!(validate_bridge_request(
            "misty-plugin-abc",
            "shell.openExternal",
            &json!({"url": "https://example.com"}),
            Some(123)
        )
        .is_ok());
        let huge = json!({ "data": "x".repeat(MAX_BRIDGE_PAYLOAD_BYTES + 16) });
        assert!(validate_bridge_request("misty-plugin-abc", "editor.edit", &huge, None).is_err());
    }
}
