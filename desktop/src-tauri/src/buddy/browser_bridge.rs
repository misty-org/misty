//! Optional localhost authenticated bridge (`127.0.0.1`) for the Buddy MV3 companion
//! browser extension (Chrome / Edge / Brave / Arc / Vivaldi).
//!
//! Security contract:
//! - Binds strictly to `127.0.0.1` (never `0.0.0.0`).
//! - Disabled by default until enabled or queried by the user.
//! - Every endpoint requires a constant-time verified bearer token generated per pairing.
//! - Accepts only DOM rect updates (Tier 2 sticky tracking) and lightweight page summaries.

use std::sync::{LazyLock, Mutex};

use axum::{
    body::Bytes,
    extract::State,
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::annotations::ClipRect;

const BRIDGE_PORT: u16 = 47821;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserBridgeStatus {
    pub running: bool,
    pub port: u16,
    pub endpoint: String,
    pub token_preview: String,
    pub connected_tab_url: Option<String>,
    pub connected_tab_title: Option<String>,
}

#[derive(Debug, Clone)]
struct BridgeRuntime {
    running: bool,
    token: String,
    connected_tab_url: Option<String>,
    connected_tab_title: Option<String>,
}

static STATE: LazyLock<Mutex<BridgeRuntime>> = LazyLock::new(|| {
    Mutex::new(BridgeRuntime {
        running: false,
        token: generate_token(),
        connected_tab_url: None,
        connected_tab_title: None,
    })
});

fn generate_token() -> String {
    format!(
        "mb_{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let ha = Sha256::digest(a.as_bytes());
    let hb = Sha256::digest(b.as_bytes());
    let mut diff = 0u8;
    for (x, y) in ha.iter().zip(hb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn check_auth(headers: &HeaderMap, expected: &str) -> Result<(), StatusCode> {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .ok_or(StatusCode::UNAUTHORIZED)?;
    if constant_time_eq(auth.trim(), expected) {
        Ok(())
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

#[derive(Clone)]
struct SharedBridge;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DomAnchorUpdate {
    selector: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    viewport_width: Option<f64>,
    viewport_height: Option<f64>,
    tab_url: Option<String>,
    tab_title: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TabHeartbeat {
    url: String,
    title: String,
}

fn json_ok(value: serde_json::Value) -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json")],
        serde_json::to_vec(&value).unwrap_or_else(|_| b"{}".to_vec()),
    )
        .into_response()
}

async fn handle_ping(
    State(_): State<SharedBridge>,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let token = STATE
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .token
        .clone();
    check_auth(&headers, &token)?;
    Ok(json_ok(
        serde_json::json!({ "ok": true, "bridge": "misty-buddy" }),
    ))
}

async fn handle_heartbeat(
    State(_): State<SharedBridge>,
    headers: HeaderMap,
    raw: Bytes,
) -> Result<Response, StatusCode> {
    let token = STATE
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .token
        .clone();
    check_auth(&headers, &token)?;
    let body: TabHeartbeat = serde_json::from_slice(&raw).map_err(|_| StatusCode::BAD_REQUEST)?;
    let mut s = STATE.lock().unwrap_or_else(|p| p.into_inner());
    s.connected_tab_url = Some(body.url.chars().take(512).collect());
    s.connected_tab_title = Some(body.title.chars().take(200).collect());
    Ok(json_ok(serde_json::json!({ "ok": true })))
}

async fn handle_anchor_update(
    State(_): State<SharedBridge>,
    headers: HeaderMap,
    raw: Bytes,
) -> Result<Response, StatusCode> {
    let token = STATE
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .token
        .clone();
    check_auth(&headers, &token)?;
    let body: DomAnchorUpdate =
        serde_json::from_slice(&raw).map_err(|_| StatusCode::BAD_REQUEST)?;
    if let (Some(u), Some(t)) = (body.tab_url, body.tab_title) {
        let mut s = STATE.lock().unwrap_or_else(|p| p.into_inner());
        s.connected_tab_url = Some(u.chars().take(512).collect());
        s.connected_tab_title = Some(t.chars().take(200).collect());
    }
    let clip = match (body.viewport_width, body.viewport_height) {
        (Some(vw), Some(vh)) if vw > 0.0 && vh > 0.0 => Some(ClipRect {
            x: 0.0,
            y: 0.0,
            width: vw,
            height: vh,
        }),
        _ => None,
    };
    let updated = super::sticky::update_dom_rect(
        &body.selector,
        body.x,
        body.y,
        body.width.max(4.0),
        body.height.max(4.0),
        clip,
    );
    Ok(json_ok(
        serde_json::json!({ "ok": true, "updated": updated }),
    ))
}

pub(crate) fn status() -> BrowserBridgeStatus {
    let s = STATE.lock().unwrap_or_else(|p| p.into_inner());
    let preview = if s.token.len() > 12 {
        format!("{}…{}", &s.token[..6], &s.token[s.token.len() - 4..])
    } else {
        "***".into()
    };
    BrowserBridgeStatus {
        running: s.running,
        port: BRIDGE_PORT,
        endpoint: format!("http://127.0.0.1:{BRIDGE_PORT}"),
        token_preview: preview,
        connected_tab_url: s.connected_tab_url.clone(),
        connected_tab_title: s.connected_tab_title.clone(),
    }
}

/// Return full pairing token only when the user explicitly clicks Copy Pairing Token in Settings.
pub(crate) fn pairing_token() -> String {
    STATE
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .token
        .clone()
}

pub(crate) fn rotate_token() -> BrowserBridgeStatus {
    STATE.lock().unwrap_or_else(|p| p.into_inner()).token = generate_token();
    status()
}

pub(crate) fn start() -> Result<BrowserBridgeStatus, String> {
    {
        let mut s = STATE.lock().unwrap_or_else(|p| p.into_inner());
        if s.running {
            return Ok(status());
        }
        s.running = true;
    }

    tauri::async_runtime::spawn(async move {
        let app = Router::new()
            .route("/v1/ping", get(handle_ping))
            .route("/v1/heartbeat", post(handle_heartbeat))
            .route("/v1/anchor", post(handle_anchor_update))
            .with_state(SharedBridge);

        let addr = format!("127.0.0.1:{BRIDGE_PORT}");
        match tokio::net::TcpListener::bind(&addr).await {
            Ok(listener) => {
                let _ = axum::serve(listener, app).await;
            }
            Err(_) => {
                STATE.lock().unwrap_or_else(|p| p.into_inner()).running = false;
            }
        }
    });

    Ok(status())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_token_check_works() {
        assert!(constant_time_eq("mb_abc123", "mb_abc123"));
        assert!(!constant_time_eq("mb_abc123", "mb_abc124"));
    }
}
