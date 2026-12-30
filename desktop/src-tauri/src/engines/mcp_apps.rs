//! Interactive MCP App backend bridge for engine-emitted `mcp_app` items.
//!
//! Resolves `ui://` resources from either Misty's connected Direct Apps or
//! configured/managed MCP servers, enforces MIME/size/CSP checks, returns a
//! `misty-view` double-sandbox URL (never exposing Tauri IPC to app HTML), and
//! proxies interactive `tools/call` and `resources/read` requests with strict
//! read-only/non-destructive and disabled-tool guardrails.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::State;

use crate::agents::connected_apps::direct::{
    sandbox, tools as direct_tools, views as direct_views,
};
use crate::agents::connected_apps::policy::{self, Kind};
use crate::agents::connected_apps::window_account;
use crate::app::runtime::MistyRuntime;

use super::commands::person_window;
use super::mcp_manage::{
    check_disabled_mcp_tool, resolve_server_by_key, resolve_server_by_name, rpc_list_tools,
    rpc_request, ResolvedMcpTarget,
};

const MCP_APP_MIME: &str = "text/html;profile=mcp-app";
const PLAIN_HTML_MIME: &str = "text/html";
const RESOURCE_TTL: Duration = Duration::from_secs(10 * 60);
const TOOLS_TTL: Duration = Duration::from_secs(5 * 60);
const HTML_LIMIT: usize = 2 << 20;
const DIRECT_PREFIX: &str = "direct:";

#[derive(Clone)]
struct CachedResource {
    html: String,
    meta: Value,
    fetched_at: Instant,
}

#[derive(Clone)]
struct CachedTools {
    tools: Vec<Value>,
    fetched_at: Instant,
}

fn resource_cache() -> &'static Mutex<HashMap<String, CachedResource>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedResource>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn tools_cache() -> &'static Mutex<HashMap<String, CachedTools>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedTools>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineMcpAppOpenRequest {
    pub server: String,
    pub app_uri: String,
    pub tool_name: String,
    #[serde(default)]
    pub force_reload: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineMcpAppOpened {
    pub server_key: String,
    pub server_name: String,
    pub uri: String,
    pub html: String,
    pub meta: Value,
    pub sandbox: String,
    pub tool: Value,
    pub can_call_tools: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineMcpAppCallRequest {
    pub server_key: String,
    pub name: String,
    #[serde(default)]
    pub arguments: Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineMcpAppReadRequest {
    pub server_key: String,
    pub uri: String,
}

fn normalize_mime(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase()
}

fn is_allowed_html_mime(raw: &str) -> bool {
    let norm = normalize_mime(raw);
    norm == MCP_APP_MIME
        || norm == PLAIN_HTML_MIME
        || norm.starts_with("text/html;charset=")
        || norm.starts_with("text/html;profile=mcp-app;")
}

fn parse_resource_html(uri: &str, read: &Value) -> Result<(String, Value), String> {
    let contents = read
        .get("contents")
        .and_then(Value::as_array)
        .ok_or_else(|| "The MCP server returned no app resource contents.".to_owned())?;
    let content = contents
        .iter()
        .find(|item| item.get("uri").and_then(Value::as_str) == Some(uri))
        .or_else(|| contents.first())
        .ok_or_else(|| "The MCP server sent an empty app resource.".to_owned())?;
    let mime = content
        .get("mimeType")
        .and_then(Value::as_str)
        .unwrap_or(PLAIN_HTML_MIME);
    if !is_allowed_html_mime(mime) {
        return Err(format!(
            "The app view returned unsupported content type \"{mime}\"."
        ));
    }
    let html = match (
        content.get("text").and_then(Value::as_str),
        content.get("blob").and_then(Value::as_str),
    ) {
        (Some(text), _) => text.to_owned(),
        (None, Some(blob)) => base64::engine::general_purpose::STANDARD
            .decode(blob)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .ok_or_else(|| "The app's encoded HTML couldn't be decoded.".to_owned())?,
        (None, None) => return Err("The app view returned empty HTML.".to_owned()),
    };
    if html.trim().is_empty() {
        return Err("The app view returned empty HTML.".to_owned());
    }
    if html.len() > HTML_LIMIT {
        return Err("The app view is too large to render safely (over 2 MiB).".to_owned());
    }
    let meta = content
        .pointer("/_meta/ui")
        .cloned()
        .unwrap_or_else(|| json!({}));
    Ok((html, meta))
}

fn validate_ui_uri(uri: &str) -> Result<String, String> {
    let trimmed = uri.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 || trimmed.chars().any(char::is_control) {
        return Err("Invalid MCP app resource URI.".to_owned());
    }
    if !trimmed.starts_with("ui://") {
        return Err("Only ui:// MCP app resources can be rendered.".to_owned());
    }
    Ok(trimmed.to_owned())
}

fn server_matches_connection(server: &str, app: &str, name: &str, url: &str) -> bool {
    let wanted = server.trim();
    if wanted.is_empty() {
        return false;
    }
    if app.eq_ignore_ascii_case(wanted) || name.eq_ignore_ascii_case(wanted) {
        return true;
    }
    if let Ok(parsed) = url::Url::parse(url) {
        if let Some(host) = parsed.host_str() {
            if host.eq_ignore_ascii_case(wanted) {
                return true;
            }
        }
    }
    false
}

fn upper_slug(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

async fn cached_tools_for(resolved: &ResolvedMcpTarget) -> Result<Vec<Value>, String> {
    if let Some(cached) = tools_cache()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&resolved.server_key)
        .cloned()
    {
        if cached.fetched_at.elapsed() < TOOLS_TTL {
            return Ok(cached.tools);
        }
    }
    let tools = rpc_list_tools(resolved).await?;
    tools_cache()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(
            resolved.server_key.clone(),
            CachedTools {
                tools: tools.clone(),
                fetched_at: Instant::now(),
            },
        );
    Ok(tools)
}

#[tauri::command]
pub async fn engine_mcp_app_open<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, MistyRuntime>,
    request: EngineMcpAppOpenRequest,
) -> Result<EngineMcpAppOpened, String> {
    person_window(&webview)?;
    let owner = window_account(webview.label());
    let uri = validate_ui_uri(&request.app_uri)?;
    let server_name = request.server.trim().to_owned();
    let tool_name = request.tool_name.trim().to_owned();
    if server_name.is_empty() {
        return Err("The MCP app did not name its server.".to_owned());
    }

    // 1. Try connected Direct Apps first (handles OAuth-authenticated remote MCP servers).
    if let Ok(connections) = direct_tools::connections(&owner).await {
        if let Some(connection) = connections
            .into_iter()
            .find(|c| server_matches_connection(&server_name, &c.app, &c.name, &c.url))
        {
            let server_key = format!("{DIRECT_PREFIX}{}", connection.id);
            let cache_key = format!("{server_key}\n{uri}");
            let (html, meta) = {
                let cached = if !request.force_reload {
                    resource_cache()
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .get(&cache_key)
                        .cloned()
                        .filter(|c| c.fetched_at.elapsed() < RESOURCE_TTL)
                } else {
                    None
                };
                if let Some(cached) = cached {
                    (cached.html, cached.meta)
                } else {
                    let read = direct_views::read(&owner, &connection.id, &uri)
                        .await
                        .map_err(|f| f.message)?;
                    let (html, meta) = parse_resource_html(&uri, &read)?;
                    resource_cache()
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .insert(
                            cache_key,
                            CachedResource {
                                html: html.clone(),
                                meta: meta.clone(),
                                fetched_at: Instant::now(),
                            },
                        );
                    (html, meta)
                }
            };
            let sandbox_url = sandbox::address(&meta["csp"]);
            return Ok(EngineMcpAppOpened {
                server_key,
                server_name: connection.name,
                uri,
                html,
                meta,
                sandbox: sandbox_url,
                tool: json!({ "name": tool_name, "title": tool_name }),
                can_call_tools: true,
            });
        }
    }

    // 2. Fall back to Misty-managed or user-level CLI MCP servers.
    let store = state.environment.store();
    let resolved = resolve_server_by_name(&store, &owner, &server_name)
        .await
        .ok_or_else(|| {
            format!("MCP server \"{server_name}\" isn't configured or connected on this computer.")
        })?;
    let cache_key = format!("{}\n{uri}", resolved.server_key);
    let (html, meta) = {
        let cached = if !request.force_reload {
            resource_cache()
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&cache_key)
                .cloned()
                .filter(|c| c.fetched_at.elapsed() < RESOURCE_TTL)
        } else {
            None
        };
        if let Some(cached) = cached {
            (cached.html, cached.meta)
        } else {
            let read = rpc_request(&resolved, "resources/read", json!({ "uri": uri })).await?;
            let (html, meta) = parse_resource_html(&uri, &read)?;
            resource_cache()
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(
                    cache_key,
                    CachedResource {
                        html: html.clone(),
                        meta: meta.clone(),
                        fetched_at: Instant::now(),
                    },
                );
            (html, meta)
        }
    };
    let sandbox_url = sandbox::address(&meta["csp"]);
    Ok(EngineMcpAppOpened {
        server_key: resolved.server_key,
        server_name: resolved.server_name,
        uri,
        html,
        meta,
        sandbox: sandbox_url,
        tool: json!({ "name": tool_name, "title": tool_name }),
        can_call_tools: true,
    })
}

#[tauri::command]
pub async fn engine_mcp_app_call<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, MistyRuntime>,
    request: EngineMcpAppCallRequest,
) -> Result<Value, String> {
    person_window(&webview)?;
    let owner = window_account(webview.label());
    let name = request.name.trim().to_owned();
    if name.is_empty() || name.len() > 256 || name.contains('\0') {
        return Err("Invalid tool name.".to_owned());
    }

    // Route connected Direct App views through Misty's hardened apps_view_call handler.
    if let Some(conn_id) = request.server_key.strip_prefix(DIRECT_PREFIX) {
        return direct_views::call(&owner, conn_id, &name, &request.arguments)
            .await
            .map_err(|f| f.message);
    }

    let store = state.environment.store();
    let resolved = resolve_server_by_key(&store, &owner, &request.server_key).await?;

    // Enforce user's per-tool disable switches from CHAT-34.
    if let Some(reason) = check_disabled_mcp_tool(&store, "", &name, Some(&resolved.server_name)) {
        return Err(reason);
    }

    // Inspect tool metadata & enforce read-only / non-destructive safety.
    let tools = cached_tools_for(&resolved).await?;
    let tool = tools
        .iter()
        .find(|t| t.get("name").and_then(Value::as_str) == Some(name.as_str()))
        .ok_or_else(|| format!("\"{name}\" isn't one of this MCP server's tools."))?;

    if !direct_views::visible_to(tool, "app") {
        return Err(format!("\"{name}\" isn't open to the app's view."));
    }
    let mut tags = Vec::new();
    if tool
        .pointer("/annotations/readOnlyHint")
        .and_then(Value::as_bool)
        == Some(true)
    {
        tags.push("readOnlyHint".to_owned());
    }
    if tool
        .pointer("/annotations/destructiveHint")
        .and_then(Value::as_bool)
        == Some(true)
    {
        tags.push("destructiveHint".to_owned());
    }
    let slug = format!(
        "{}_{}",
        upper_slug(&resolved.server_name),
        upper_slug(&name)
    );
    if matches!(
        policy::classify(&slug, &tags),
        Kind::Consequential | Kind::Destructive
    ) {
        return Err(
            "Misty asks before anything is sent, shared or deleted, so this can't run from the app's view. Ask the agent to do it."
                .to_owned(),
        );
    }

    rpc_request(
        &resolved,
        "tools/call",
        json!({ "name": name, "arguments": request.arguments }),
    )
    .await
}

#[tauri::command]
pub async fn engine_mcp_app_read<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, MistyRuntime>,
    request: EngineMcpAppReadRequest,
) -> Result<Value, String> {
    person_window(&webview)?;
    let owner = window_account(webview.label());
    let uri = request.uri.trim().to_owned();
    if uri.is_empty() || uri.len() > 2048 || uri.chars().any(char::is_control) {
        return Err("Invalid resource URI.".to_owned());
    }
    if let Some(conn_id) = request.server_key.strip_prefix(DIRECT_PREFIX) {
        return direct_views::read(&owner, conn_id, &uri)
            .await
            .map_err(|f| f.message);
    }
    let store = state.environment.store();
    let resolved = resolve_server_by_key(&store, &owner, &request.server_key).await?;
    rpc_request(&resolved, "resources/read", json!({ "uri": uri })).await
}
