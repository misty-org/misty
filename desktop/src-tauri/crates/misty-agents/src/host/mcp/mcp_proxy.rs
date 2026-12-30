//! The address on this computer where agents reach Misty's tools. Nothing but an agent Misty started can use it.

use std::sync::{Arc, Mutex};

use axum::{
    body::to_bytes,
    extract::{Request, State},
    http::{header, HeaderMap, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::any,
    Router,
};
use rmcp::transport::streamable_http_server::{
    session::local::LocalSessionManager, StreamableHttpService,
};
use serde_json::{json, Value};
use tokio::net::TcpListener;

use crate::host::mcp::mcp_server::{HostMcpServer, HostRmcpHandler, RUN_OVER_MESSAGE};

pub(crate) const USUAL_PORT: u16 = 47601;
const REQUEST_LIMIT: usize = 4 << 20;

#[derive(Clone)]
struct Served {
    server: Arc<HostMcpServer>,
    tools: StreamableHttpService<HostRmcpHandler, LocalSessionManager>,
}

type Serving = Arc<Mutex<Option<Served>>>;

#[derive(Default)]
pub(crate) struct McpProxy {
    port: tokio::sync::OnceCell<u16>,
    serving: Serving,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl McpProxy {
    pub(crate) fn attach_host_server(&self, server: Arc<HostMcpServer>) {
        let control = Arc::downgrade(&server);
        let window_open = Arc::new(move || {
            control
                .upgrade()
                .and_then(|server| server.control_opt())
                .is_some_and(|control| control.clients.apps() > 0)
        });
        let tools = Arc::clone(&server).build_rmcp_service(window_open);
        *lock(&self.serving) = Some(Served { server, tools });
    }

    pub(crate) async fn port(&self, preferred: u16) -> std::io::Result<u16> {
        let serving = Arc::clone(&self.serving);
        self.port
            .get_or_try_init(|| async move {
                let listener = match TcpListener::bind(("127.0.0.1", preferred)).await {
                    Ok(listener) => listener,
                    Err(_) => TcpListener::bind(("127.0.0.1", 0)).await?,
                };
                let port = listener.local_addr()?.port();
                let router = Router::new().fallback(any(serve)).with_state(serving);
                tokio::spawn(async move {
                    if let Err(error) = axum::serve(listener, router).await {
                        tracing::warn!(%error, "Misty host MCP HTTP server ended");
                    }
                });
                Ok(port)
            })
            .await
            .copied()
    }
}

/// Validates `Origin` and `Host` headers on every inbound request to refuse browser/web-page
/// and DNS-rebinding access to Misty's loopback MCP server.
pub(crate) fn validate_loopback_headers(headers: &HeaderMap, uri: &Uri) -> Result<(), Response> {
    // 1. Refuse ANY `Origin` header — only local CLI agent processes connect here, never web pages.
    if headers.contains_key(header::ORIGIN) {
        return Err((
            StatusCode::FORBIDDEN,
            "Forbidden: Browser Origin header is not allowed on Misty MCP server.",
        )
            .into_response());
    }

    // 2. Require a strictly loopback `Host` header (or authority).
    let raw_host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .or_else(|| uri.authority().map(|a| a.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let Some(host) = raw_host else {
        return Err((StatusCode::FORBIDDEN, "Forbidden: Missing Host header.").into_response());
    };
    if !is_loopback_host(host) {
        return Err((
            StatusCode::FORBIDDEN,
            "Forbidden: Host header must be a loopback address.",
        )
            .into_response());
    }
    Ok(())
}

fn is_loopback_host(authority: &str) -> bool {
    if authority.contains('@')
        || authority.contains('/')
        || authority.bytes().any(|b| b.is_ascii_whitespace())
    {
        return false;
    }
    if let Some(rest) = authority.strip_prefix('[') {
        let Some((ip, tail)) = rest.split_once(']') else {
            return false;
        };
        let port_ok = tail.is_empty()
            || tail
                .strip_prefix(':')
                .is_some_and(|p| !p.is_empty() && p.parse::<u16>().is_ok());
        return ip == "::1" && port_ok;
    }
    let (host, port_ok) = match authority.split_once(':') {
        Some((h, p)) => (h, !p.is_empty() && p.parse::<u16>().is_ok()),
        None => (authority, true),
    };
    port_ok && (host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost"))
}

fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let tok = raw.strip_prefix("Bearer ")?.trim();
    (!tok.is_empty()).then(|| tok.to_owned())
}

async fn serve(State(serving): State<Serving>, request: Request) -> Response {
    if let Err(rejected) = validate_loopback_headers(request.headers(), request.uri()) {
        return rejected;
    }
    let Some(token) = bearer_token(request.headers()) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let served = lock(&serving).clone();
    match served.filter(|served| served.server.is_host_token(&token)) {
        Some(served) => served.tools.handle(request).await.into_response(),
        None => answer_unknown(request).await,
    }
}

/// An agent whose run is long gone gets a plain answer. A 401 would make it ask its person to sign in to Misty.
async fn answer_unknown(request: Request) -> Response {
    if request.method() != Method::POST {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let Ok(bytes) = to_bytes(request.into_body(), REQUEST_LIMIT).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    let Ok(message) = serde_json::from_slice::<Value>(&bytes) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match reply_to_unknown(&message) {
        Some(reply) => (
            [(header::CONTENT_TYPE, "application/json")],
            reply.to_string(),
        )
            .into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

fn reply_to_unknown(message: &Value) -> Option<Value> {
    if let Value::Array(batch) = message {
        let replies: Vec<Value> = batch.iter().filter_map(reply_to_unknown).collect();
        return (!replies.is_empty()).then_some(Value::Array(replies));
    }
    let id = message.get("id").filter(|id| !id.is_null())?;
    if message["method"].as_str() == Some("tools/call") {
        return Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "content": [{ "type": "text", "text": RUN_OVER_MESSAGE }],
                "structuredContent": { "status": "unavailable", "reason": RUN_OVER_MESSAGE },
                "isError": true,
            },
        }));
    }
    Some(json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": -32000, "message": RUN_OVER_MESSAGE },
    }))
}

#[cfg(test)]
#[path = "mcp_proxy_tests.rs"]
mod tests;
