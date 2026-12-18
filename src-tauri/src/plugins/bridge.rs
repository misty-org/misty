use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{json, Value};
use tauri::{
    plugin::{Builder, TauriPlugin},
    Emitter, EventTarget, Manager, Runtime, Webview,
};
use tokio::sync::oneshot;

use super::bridge_policy::{
    authorize_call, is_allowed_guest_event, is_valid_external_url,
};
use super::{consent, frames};

pub const MAX_BRIDGE_PAYLOAD_BYTES: usize = 1024 * 1024;
pub const DEFAULT_TIMEOUT_MS: u64 = 30_000;
pub const MIN_TIMEOUT_MS: u64 = 100;
pub const MAX_TIMEOUT_MS: u64 = 60_000;
pub const MAX_INFLIGHT_PER_FRAME: usize = 64;

struct PendingCall {
    owner_label: String,
    tx: oneshot::Sender<Value>,
}

static PENDING: LazyLock<Mutex<HashMap<(String, u64), PendingCall>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static NEXT_REQ_ID: AtomicU64 = AtomicU64::new(1);

fn pending() -> MutexGuard<'static, HashMap<(String, u64), PendingCall>> {
    PENDING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn error_envelope(id: u64, code: &str, message: impl Into<String>) -> Value {
    let retryable = matches!(code, "rate_limited" | "unavailable" | "timeout" | "conflict");
    json!({
        "orca": 1,
        "kind": "res",
        "id": id,
        "error": {
            "code": code,
            "message": message.into(),
            "retryable": retryable,
        }
    })
}

pub fn clamp_timeout_ms(raw: Option<u64>) -> u64 {
    raw.unwrap_or(DEFAULT_TIMEOUT_MS)
        .clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS)
}

fn register_pending_in_map(
    map: &mut HashMap<(String, u64), PendingCall>,
    owner_label: &str,
    frame_id: &str,
    req_id: u64,
) -> Result<oneshot::Receiver<Value>, (&'static str, String)> {
    let key = (frame_id.to_owned(), req_id);
    if map.contains_key(&key) {
        return Err((
            "conflict",
            format!("Duplicate in-flight plugin bridge request id {req_id}."),
        ));
    }
    let inflight_for_frame = map.keys().filter(|(fid, _)| fid == frame_id).count();
    if inflight_for_frame >= MAX_INFLIGHT_PER_FRAME {
        return Err((
            "rate_limited",
            format!("Frame '{frame_id}' exceeded {MAX_INFLIGHT_PER_FRAME} concurrent host calls."),
        ));
    }
    let (tx, rx) = oneshot::channel();
    map.insert(
        key,
        PendingCall {
            owner_label: owner_label.to_owned(),
            tx,
        },
    );
    Ok(rx)
}

fn try_resolve_in_map(
    map: &mut HashMap<(String, u64), PendingCall>,
    owner_label: &str,
    frame_id: &str,
    message: &Value,
) -> bool {
    if message.get("orca").and_then(Value::as_u64) != Some(1)
        || message.get("kind").and_then(Value::as_str) != Some("res")
    {
        return false;
    }
    let Some(req_id) = message.get("id").and_then(Value::as_u64) else {
        return false;
    };
    let key = (frame_id.to_owned(), req_id);
    let matches_owner = map
        .get(&key)
        .is_some_and(|entry| entry.owner_label == owner_label);
    if !matches_owner {
        return false;
    }
    if let Some(entry) = map.remove(&key) {
        let _ = entry.tx.send(message.clone());
        return true;
    }
    false
}

fn cancel_pending_in_map(
    map: &mut HashMap<(String, u64), PendingCall>,
    frame_id: &str,
    req_id: u64,
) -> bool {
    map.remove(&(frame_id.to_owned(), req_id)).is_some()
}

fn cancel_frame_in_map(map: &mut HashMap<(String, u64), PendingCall>, frame_id: &str) -> usize {
    let before = map.len();
    map.retain(|(fid, _), _| fid != frame_id);
    before - map.len()
}

pub fn try_resolve_response(owner_label: &str, frame_id: &str, message: &Value) -> bool {
    let mut map = pending();
    try_resolve_in_map(&mut map, owner_label, frame_id, message)
}

pub fn cancel_frame_pending(frame_id: &str) -> usize {
    let mut map = pending();
    cancel_frame_in_map(&mut map, frame_id)
}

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
        if !is_valid_external_url(target) {
            return Err("Only http, https, and mailto URLs are permitted.".into());
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
async fn call<R: Runtime>(
    webview: Webview<R>,
    method: String,
    params: Value,
    gesture_token: Option<u64>,
    kind: Option<String>,
    request_id: Option<u64>,
    timeout_ms: Option<u64>,
    user_activation: Option<bool>,
) -> Result<Value, String> {
    let label = webview.label();
    if !label.starts_with("misty-plugin-") {
        return Err("Only isolated plugin webviews may call plugin-bridge.".into());
    }
    let meta = frames::meta_of(label)
        .ok_or_else(|| "Plugin frame is not registered.".to_owned())?;
    let current_url = webview
        .url()
        .map_err(|_| "Plugin frame has no committed URL.".to_owned())?;
    if !frames::origin_matches_install(&meta.install_id, &current_url) {
        return Err("Plugin frame origin does not match its installed bundle.".into());
    }

    let envelope_kind = kind.as_deref().unwrap_or("req");
    let serialized_len = serde_json::to_string(&params)
        .map(|s| s.len())
        .unwrap_or(usize::MAX);
    if serialized_len > MAX_BRIDGE_PAYLOAD_BYTES {
        if envelope_kind == "req" {
            let req_id = request_id.unwrap_or(0);
            return Ok(error_envelope(
                req_id,
                "too_large",
                "Plugin bridge payload exceeds 1 MiB.",
            ));
        }
        return Err("Plugin bridge payload exceeds 1 MiB.".into());
    }

    match envelope_kind {
        "evt" => {
            if !is_allowed_guest_event(&method) {
                return Err("Unsupported plugin bridge event.".into());
            }
            let payload = json!({
                "orca": 1,
                "kind": "evt",
                "frameId": meta.frame_id,
                "installId": meta.install_id,
                "surface": meta.surface.as_str(),
                "event": method,
                "method": method,
                "params": params,
                "payload": params,
            });
            webview
                .app_handle()
                .emit_to(
                    EventTarget::webview(&meta.owner_label),
                    "misty://plugin-bridge",
                    payload,
                )
                .map_err(|e| format!("Failed to forward plugin bridge event: {e}"))?;
            Ok(json!({ "ok": true }))
        }
        "cancel" => {
            if let Some(id) = request_id {
                let mut map = pending();
                cancel_pending_in_map(&mut map, &meta.frame_id, id);
            }
            let payload = json!({
                "orca": 1,
                "kind": "cancel",
                "id": request_id,
                "frameId": meta.frame_id,
                "installId": meta.install_id,
                "surface": meta.surface.as_str(),
            });
            let _ = webview.app_handle().emit_to(
                EventTarget::webview(&meta.owner_label),
                "misty://plugin-bridge",
                payload,
            );
            Ok(json!({ "ok": true }))
        }
        "req" => {
            let req_id =
                request_id.unwrap_or_else(|| NEXT_REQ_ID.fetch_add(1, Ordering::Relaxed));
            if method.trim().is_empty() || method.len() > 128 {
                return Ok(error_envelope(
                    req_id,
                    "invalid_request",
                    "Invalid plugin-bridge method.",
                ));
            }
            let activated = user_activation.unwrap_or(false) || gesture_token.is_some();
            if let Err((code, msg)) = authorize_call(
                meta.surface,
                &method,
                &params,
                activated,
                |cap| consent::has_capability(&meta.install_id, cap),
            ) {
                return Ok(error_envelope(req_id, code, msg));
            }

            let rx = {
                let mut map = pending();
                match register_pending_in_map(&mut map, &meta.owner_label, &meta.frame_id, req_id) {
                    Ok(rx) => rx,
                    Err((code, msg)) => return Ok(error_envelope(req_id, code, msg)),
                }
            };

            let payload = json!({
                "orca": 1,
                "kind": "req",
                "id": req_id,
                "requestId": req_id,
                "frameId": meta.frame_id,
                "installId": meta.install_id,
                "surface": meta.surface.as_str(),
                "method": method,
                "params": params,
                "gestureToken": gesture_token,
                "userActivation": activated,
            });
            if let Err(err) = webview.app_handle().emit_to(
                EventTarget::webview(&meta.owner_label),
                "misty://plugin-bridge",
                payload,
            ) {
                let mut map = pending();
                cancel_pending_in_map(&mut map, &meta.frame_id, req_id);
                return Ok(error_envelope(
                    req_id,
                    "unavailable",
                    format!("Failed to forward plugin bridge message: {err}"),
                ));
            }

            let timeout = clamp_timeout_ms(timeout_ms);
            match tokio::time::timeout(Duration::from_millis(timeout), rx).await {
                Ok(Ok(response)) => Ok(response),
                Ok(Err(_)) => Ok(error_envelope(
                    req_id,
                    "cancelled",
                    "Plugin host call was cancelled.",
                )),
                Err(_) => {
                    let mut map = pending();
                    cancel_pending_in_map(&mut map, &meta.frame_id, req_id);
                    Ok(error_envelope(
                        req_id,
                        "timeout",
                        format!("Plugin host call '{method}' timed out after {timeout}ms."),
                    ))
                }
            }
        }
        _ => Ok(error_envelope(
            request_id.unwrap_or(0),
            "invalid_request",
            "Unsupported plugin bridge envelope kind.",
        )),
    }
}

pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("plugin-bridge")
        .invoke_handler(tauri::generate_handler![call])
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::bridge_policy::{method_policy, HOST_API_METHODS};
    use crate::plugins::frames::FrameSurface;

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
        assert!(validate_bridge_request(
            "misty-plugin-abc",
            "shell.openExternal",
            &json!({"url": "mailto:team@mistysys.com"}),
            Some(123)
        )
        .is_ok());
        let huge = json!({ "data": "x".repeat(MAX_BRIDGE_PAYLOAD_BYTES + 16) });
        assert!(validate_bridge_request("misty-plugin-abc", "editor.edit", &huge, None).is_err());
    }

    #[test]
    fn policy_covers_all_42_orca_methods_and_enforces_surface_capability_and_activation() {
        assert_eq!(HOST_API_METHODS.len(), 42);
        assert!(method_policy("workspace.readContext").is_some());
        assert!(method_policy("appearance.apply").is_some());

        // Surface visibility: panel cannot call worker-only terminal.sendText
        let err = authorize_call(
            FrameSurface::Panel,
            "terminal.sendText",
            &json!({}),
            true,
            |_| true,
        )
        .unwrap_err();
        assert_eq!(err.0, "not_permitted");

        // Worker cannot call frame-only shell.openExternal or files.saveAs
        let err = authorize_call(
            FrameSurface::Worker,
            "shell.openExternal",
            &json!({"url": "https://mistysys.com"}),
            true,
            |_| true,
        )
        .unwrap_err();
        assert_eq!(err.0, "not_permitted");

        // userActivation required on shell.openExternal and files.saveAs
        let err = authorize_call(
            FrameSurface::Panel,
            "files.saveAs",
            &json!({"data": "hello"}),
            false,
            |_| true,
        )
        .unwrap_err();
        assert_eq!(err.0, "not_permitted");
        assert!(authorize_call(
            FrameSurface::Panel,
            "files.saveAs",
            &json!({"data": "hello"}),
            true,
            |_| false,
        )
        .is_ok());

        // Capability gate
        let err = authorize_call(
            FrameSurface::Panel,
            "workspace.readContext",
            &json!({}),
            false,
            |_| false,
        )
        .unwrap_err();
        assert_eq!(err.0, "capability_denied");
        assert!(authorize_call(
            FrameSurface::Editor,
            "workspace.readContext",
            &json!({}),
            false,
            |cap| cap == "workspace:read",
        )
        .is_ok());

        // No capability required
        assert!(authorize_call(
            FrameSurface::Panel,
            "editor.readTypography",
            &json!({}),
            false,
            |_| false,
        )
        .is_ok());
        assert!(authorize_call(
            FrameSurface::Panel,
            "plugin.request",
            &json!({}),
            false,
            |_| false,
        )
        .is_ok());
    }

    #[tokio::test]
    async fn correlates_responses_enforces_owner_timeout_cancel_and_inflight_cap() {
        let mut map = HashMap::new();
        let rx = register_pending_in_map(&mut map, "window-1", "frame-a", 7).unwrap();

        let res = json!({ "orca": 1, "kind": "res", "id": 7, "result": { "ok": true } });
        // Wrong owner or wrong frame must not resolve
        assert!(!try_resolve_in_map(&mut map, "window-2", "frame-a", &res));
        assert!(!try_resolve_in_map(&mut map, "window-1", "frame-b", &res));
        assert!(try_resolve_in_map(&mut map, "window-1", "frame-a", &res));
        assert_eq!(rx.await.unwrap(), res);

        // Timeout cleans up pending entry
        let rx_timeout = register_pending_in_map(&mut map, "window-1", "frame-a", 8).unwrap();
        let timed = tokio::time::timeout(Duration::from_millis(15), rx_timeout).await;
        assert!(timed.is_err());
        assert!(cancel_pending_in_map(&mut map, "frame-a", 8));

        // Frame close cancels all pending entries for that frame only
        let rx_a = register_pending_in_map(&mut map, "window-1", "frame-a", 9).unwrap();
        let _rx_b = register_pending_in_map(&mut map, "window-1", "frame-b", 9).unwrap();
        assert_eq!(cancel_frame_in_map(&mut map, "frame-a"), 1);
        assert!(rx_a.await.is_err());
        assert_eq!(map.len(), 1);

        // Rate limit at MAX_INFLIGHT_PER_FRAME
        let mut cap_map = HashMap::new();
        for i in 0..MAX_INFLIGHT_PER_FRAME as u64 {
            assert!(register_pending_in_map(&mut cap_map, "window-1", "frame-cap", i).is_ok());
        }
        let err = register_pending_in_map(
            &mut cap_map,
            "window-1",
            "frame-cap",
            MAX_INFLIGHT_PER_FRAME as u64,
        )
        .unwrap_err();
        assert_eq!(err.0, "rate_limited");
    }
}
