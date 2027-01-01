//! Zero-port, scoped Unix-socket CDP bridge for `@misty/agent-kit`'s `browser-harness`.
//!
//! Security model:
//! - Binds a private Unix domain socket (`0600` inside a `0700` directory) — **no TCP port**.
//! - Never exposes personal `page-*` tabs (only agent/Bot tabs, optionally pinned to an allowlist).
//! - Allowlists safe page-interaction CDP domains and blocks `Browser.*`, `Extensions.*`, etc.
//! - CEF's `NetworkGuard` / `BotNetworkLock` stay enforced inside `on_before_resource_load`.
//! - Automatically glides Misty's visible cursor overlay (with click ripple) on `Input.dispatchMouseEvent`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CdpBridgeStartRequest {
    /// Optional explicit allowlist of agent/Bot `tab_id`s this bridge may access.
    /// When omitted, all currently open non-personal (`!page-*`) tabs are reachable.
    #[serde(default)]
    pub tab_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CdpBridgeHandle {
    pub bridge_id: String,
    pub socket_path: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CdpBridgeStopRequest {
    pub bridge_id: String,
}

struct RunningBridge {
    socket_path: PathBuf,
    shutdown: tokio::sync::watch::Sender<bool>,
}

static BRIDGES: LazyLock<Mutex<HashMap<String, RunningBridge>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Only allow non-personal tabs (never `page-*`, which hold the user's sign-ins and extensions).
fn is_agent_accessible_tab(tab_id: &str, allowed: Option<&HashSet<String>>) -> bool {
    if tab_id.is_empty() || tab_id.starts_with("page-") {
        return false;
    }
    match allowed {
        Some(set) => set.contains(tab_id),
        None => true,
    }
}

/// Strict allowlist of CDP domains/methods safe for a scoped agent tab session.
fn is_method_allowed(method: &str) -> bool {
    let Some((domain, name)) = method.split_once('.') else {
        return false;
    };
    if matches!(
        (domain, name),
        ("Network", "getAllCookies")
            | ("Network", "clearBrowserCookies")
            | ("Network", "clearBrowserCache")
            | ("Network", "setCookies")
    ) {
        return false;
    }
    matches!(
        domain,
        "Page"
            | "Runtime"
            | "DOM"
            | "DOMSnapshot"
            | "Accessibility"
            | "Input"
            | "Network"
            | "Emulation"
            | "Log"
            | "Console"
            | "CSS"
            | "LayerTree"
            | "Performance"
            | "Overlay"
    )
}

async fn send_cdp(
    app: &AppHandle,
    tab_id: String,
    method: String,
    params: Value,
) -> Result<Value, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let app_err = app
        .run_on_main_thread(move || {
            let res = misty_cef::live::send_cdp_on_ui_thread(&tab_id, None, &method, &params);
            let _ = tx.send(res);
        })
        .map_err(|e| e.to_string());
    app_err?;
    let cdp_rx = rx
        .await
        .map_err(|_| "Main thread dropped CDP call.".to_owned())?
        .ok_or_else(|| "Browser tab is not running.".to_owned())?;
    tokio::time::timeout(std::time::Duration::from_secs(30), cdp_rx)
        .await
        .map_err(|_| "CDP call timed out.".to_owned())?
        .map_err(|_| "Browser tab closed before answering.".to_owned())?
}

/// Best-effort visual cursor update before forwarding `Input.dispatchMouseEvent`.
fn maybe_animate_cursor(app: &AppHandle, tab_id: &str, method: &str, params: &Value) {
    if method != "Input.dispatchMouseEvent" {
        return;
    }
    let (Some(x), Some(y)) = (params["x"].as_f64(), params["y"].as_f64()) else {
        return;
    };
    let script = match params["type"].as_str() {
        Some("mousePressed") => crate::browser::agent_pages::cursor::click_script(x, y),
        Some("mouseMoved") => crate::browser::agent_pages::cursor::move_script(x, y, true),
        _ => return,
    };
    let tab_id = tab_id.to_owned();
    let eval_params = json!({
        "expression": script,
        "returnByValue": false,
        "userGesture": false,
    });
    let _ = app.run_on_main_thread(move || {
        let _ = misty_cef::live::send_cdp_on_ui_thread(
            &tab_id,
            None,
            "Runtime.evaluate",
            &eval_params,
        );
    });
}

#[cfg(unix)]
fn socket_dir() -> Result<PathBuf, String> {
    use std::os::unix::fs::PermissionsExt;
    let base = dirs::home_dir()
        .ok_or_else(|| "Cannot locate home directory for CDP socket.".to_owned())?
        .join(".misty")
        .join("run");
    std::fs::create_dir_all(&base).map_err(|e| format!("Failed to create socket dir: {e}"))?;
    std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700))
        .map_err(|e| format!("Failed to secure socket dir: {e}"))?;
    Ok(base)
}

#[cfg(unix)]
async fn handle_client(
    app: AppHandle,
    stream: tokio::net::UnixStream,
    allowed_tabs: Option<Arc<HashSet<String>>>,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let (read_half, mut write_half) = stream.into_split();
    let (out_tx, mut out_rx) = tokio::sync::mpsc::unbounded_channel::<String>();

    let writer = tokio::spawn(async move {
        while let Some(line) = out_rx.recv().await {
            if write_half.write_all(line.as_bytes()).await.is_err()
                || write_half.write_all(b"\n").await.is_err()
            {
                break;
            }
        }
    });

    // Maps attached CDP sessionId -> tab_id for this connection only.
    let sessions: Arc<Mutex<HashMap<String, String>>> = Arc::new(Mutex::new(HashMap::new()));

    // Fan out matching CDP events for tabs attached on this connection.
    let mut event_rx = misty_cef::live::subscribe_cdp_events();
    let event_sessions = sessions.clone();
    let event_out = out_tx.clone();
    let mut event_shutdown = shutdown.clone();
    let events_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = event_shutdown.changed() => {
                    if *event_shutdown.borrow() { break; }
                }
                ev = event_rx.recv() => {
                    let Ok(ev) = ev else {
                        if matches!(ev, Err(tokio::sync::broadcast::error::RecvError::Closed)) {
                            break;
                        }
                        continue;
                    };
                    let matching: Vec<String> = event_sessions
                        .lock()
                        .ok()
                        .map(|map| {
                            map.iter()
                                .filter(|(_, tab)| **tab == ev.tab_id)
                                .map(|(sid, _)| sid.clone())
                                .collect()
                        })
                        .unwrap_or_default();
                    for sid in matching {
                        let msg = json!({
                            "method": ev.method,
                            "params": ev.params,
                            "sessionId": sid,
                        });
                        if let Ok(line) = serde_json::to_string(&msg) {
                            let _ = event_out.send(line);
                        }
                    }
                }
            }
        }
    });

    let mut lines = BufReader::new(read_half).lines();
    loop {
        let line = tokio::select! {
            _ = shutdown.changed() => {
                if *shutdown.borrow() { break; }
                continue;
            }
            next = lines.next_line() => match next {
                Ok(Some(line)) => line,
                _ => break,
            }
        };

        let Ok(req) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(id) = req.get("id").and_then(Value::as_i64) else {
            continue;
        };
        let method = req["method"].as_str().unwrap_or("").to_owned();
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
        let session_id = req.get("sessionId").and_then(Value::as_str).map(str::to_owned);

        let reply = match method.as_str() {
            "Target.getTargets" => {
                let targets: Vec<Value> = misty_cef::CefBrowserManager::global()
                    .map(|cef| {
                        cef.tabs
                            .list()
                            .into_iter()
                            .filter(|t| is_agent_accessible_tab(&t.id, allowed_tabs.as_deref()))
                            .map(|t| {
                                json!({
                                    "targetId": t.id,
                                    "type": "page",
                                    "title": t.title,
                                    "url": t.url,
                                    "attached": false,
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                json!({ "id": id, "result": { "targetInfos": targets } })
            }
            "Target.attachToTarget" => {
                let target_id = params["targetId"].as_str().unwrap_or("").to_owned();
                if !is_agent_accessible_tab(&target_id, allowed_tabs.as_deref()) {
                    json!({
                        "id": id,
                        "error": { "code": -32001, "message": "Target is not accessible to this run." }
                    })
                } else {
                    let sid = format!("misty-cdp-{}", Uuid::new_v4().simple());
                    if let Ok(mut map) = sessions.lock() {
                        map.insert(sid.clone(), target_id);
                    }
                    json!({ "id": id, "result": { "sessionId": sid } })
                }
            }
            "Target.detachFromTarget" => {
                if let Some(sid) = params["sessionId"].as_str() {
                    if let Ok(mut map) = sessions.lock() {
                        map.remove(sid);
                    }
                }
                json!({ "id": id, "result": {} })
            }
            _ => {
                if !is_method_allowed(&method) {
                    json!({
                        "id": id,
                        "error": { "code": -32601, "message": format!("CDP method not allowed: {method}") }
                    })
                } else {
                    let tab_id = session_id.as_deref().and_then(|sid| {
                        sessions.lock().ok().and_then(|map| map.get(sid).cloned())
                    });
                    match tab_id {
                        None => json!({
                            "id": id,
                            "error": { "code": -32001, "message": "No attached tab for sessionId. Call Target.attachToTarget first." }
                        }),
                        Some(tab_id) => {
                            maybe_animate_cursor(&app, &tab_id, &method, &params);
                            match send_cdp(&app, tab_id, method, params).await {
                                Ok(result) => json!({ "id": id, "result": result }),
                                Err(message) => json!({
                                    "id": id,
                                    "error": { "code": -32000, "message": message }
                                }),
                            }
                        }
                    }
                }
            }
        };

        if let Ok(text) = serde_json::to_string(&reply) {
            let _ = out_tx.send(text);
        }
    }

    events_task.abort();
    drop(out_tx);
    let _ = writer.await;
}

/// Start a scoped, zero-port Unix-socket CDP bridge for `@misty/agent-kit`'s `browser-harness`.
#[tauri::command]
pub async fn browser_cdp_bridge_start(
    app: AppHandle,
    request: CdpBridgeStartRequest,
) -> Result<CdpBridgeHandle, String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let dir = socket_dir()?;
        let bridge_id = Uuid::new_v4().simple().to_string();
        let socket_path = dir.join(format!("cdp-{bridge_id}.sock"));
        let _ = std::fs::remove_file(&socket_path);

        let listener = tokio::net::UnixListener::bind(&socket_path)
            .map_err(|e| format!("Failed to bind CDP Unix socket: {e}"))?;
        std::fs::set_permissions(&socket_path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("Failed to secure CDP Unix socket: {e}"))?;

        let allowed_tabs = request.tab_ids.map(|ids| {
            Arc::new(
                ids.into_iter()
                    .filter(|id| !id.is_empty() && !id.starts_with("page-"))
                    .collect::<HashSet<_>>(),
            )
        });

        let (shutdown_tx, mut shutdown_rx) = tokio::sync::watch::channel(false);
        let cleanup_path = socket_path.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() { break; }
                    }
                    accepted = listener.accept() => {
                        match accepted {
                            Ok((stream, _)) => {
                                let app = app.clone();
                                let allowed = allowed_tabs.clone();
                                let rx = shutdown_rx.clone();
                                tokio::spawn(handle_client(app, stream, allowed, rx));
                            }
                            Err(_) => break,
                        }
                    }
                }
            }
            let _ = std::fs::remove_file(&cleanup_path);
        });

        let socket_str = socket_path.to_string_lossy().into_owned();
        if let Ok(mut map) = BRIDGES.lock() {
            map.insert(
                bridge_id.clone(),
                RunningBridge {
                    socket_path,
                    shutdown: shutdown_tx,
                },
            );
        }
        Ok(CdpBridgeHandle {
            bridge_id,
            socket_path: socket_str,
        })
    }

    #[cfg(not(unix))]
    {
        let _ = (app, request);
        Err("CDP Unix-socket bridge is currently supported on macOS and Linux only.".to_owned())
    }
}

/// Stop a running scoped CDP bridge and remove its socket file.
#[tauri::command]
pub async fn browser_cdp_bridge_stop(request: CdpBridgeStopRequest) -> Result<(), String> {
    if let Ok(mut map) = BRIDGES.lock() {
        if let Some(running) = map.remove(&request.bridge_id) {
            let _ = running.shutdown.send(true);
            let _ = std::fs::remove_file(&running.socket_path);
        }
    }
    Ok(())
}
