//! Managed MCP server configuration, live health/tool discovery, sealed local
//! secret storage, and per-tool enable/disable enforcement across engines.
//!
//! Security invariants:
//! - Bearer tokens, custom header values, and stdio environment variable values
//!   for Misty-managed servers are sealed locally in the OS keychain via
//!   `crate::account::credential_store`. They never enter SQLite plaintext,
//!   sync payloads, logs, or responses returned to the renderer.
//! - Stdio servers are always spawned with fixed argument arrays
//!   (`Command::new(command).args(&args)`), never through a shell (`sh -c`).
//! - Workspace-scoped CLI servers require an explicit confirmation fingerprint
//!   from `engine_mcp_probe_plan` before any command or network probe runs.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use misty_core::clock::now_ms;
use misty_core::storage::store::Store;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use tauri::State;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use toml_edit::{value as toml_value, Array, DocumentMut, Item as TomlItem, Table};
use zeroize::Zeroizing;

use crate::app::runtime::MistyRuntime;
use crate::config::mcp::probe::{expand_env, launch_command, ProbeTarget};
use crate::config::mcp::{McpError, MISTY_SERVER_NAME};

use super::commands::person_window;

#[path = "mcp_servers.rs"]
mod servers;
use servers::*;

#[path = "mcp_cli_config.rs"]
mod cli_config;
use cli_config::*;

#[path = "mcp_transport.rs"]
mod transport;
pub(crate) use transport::*;

#[path = "mcp_run_config.rs"]
mod run_config;
pub(crate) use run_config::*;

const SECRET_SERVICE: &str = "com.mistysys.desktop";
const PROTOCOL_VERSION: &str = "2025-06-18";
const CLIENT_NAME: &str = "misty";
const STDIO_TIMEOUT: Duration = Duration::from_secs(25);
const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
const CALL_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_LINE_BYTES: usize = 16 * 1024 * 1024;
const MAX_TOOL_PAGES: usize = 10;
const MAX_TOOLS: usize = 500;
const MANAGED_PREFIX: &str = "managed:";

static CONFIG_WRITE_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct SealedServerSecrets {
    bearer_token: Option<String>,
    headers: BTreeMap<String, String>,
    env: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
struct ManagedServerRow {
    id: String,
    name: String,
    transport: String,
    url: Option<String>,
    command: Option<String>,
    args: Vec<String>,
    env_keys: Vec<String>,
    header_keys: Vec<String>,
    auth_mode: String,
    engines: Vec<String>,
    enabled: bool,
    updated_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpManagedServerView {
    pub id: String,
    pub entry_id: String,
    pub name: String,
    pub transport: String,
    pub url: Option<String>,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub env_keys: Vec<String>,
    pub header_keys: Vec<String>,
    pub has_bearer: bool,
    pub auth_mode: String,
    pub engines: Vec<String>,
    pub enabled: bool,
    pub updated_at: i64,
    pub disabled_tools: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpManagedListResponse {
    pub servers: Vec<McpManagedServerView>,
    pub disabled_tools_by_server: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpInspectResult {
    pub entry_id: String,
    pub origin: String,
    pub name: String,
    pub transport: String,
    pub url: Option<String>,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub env_keys: Vec<String>,
    pub header_keys: Vec<String>,
    pub has_bearer: bool,
    pub auth_mode: String,
    pub engines: Vec<String>,
    pub enabled: bool,
    pub writable: bool,
    pub readonly_reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpKeyValueInput {
    pub key: String,
    /// `None` preserves an existing sealed/saved value when editing; `Some(v)` replaces it.
    pub value: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSaveRequest {
    /// When set, updates an existing managed (`managed:<id>`) or user-scoped CLI entry.
    #[serde(default)]
    pub entry_id: Option<String>,
    pub name: String,
    /// `"http"` | `"sse"` | `"stdio"`
    pub transport: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: Vec<McpKeyValueInput>,
    #[serde(default)]
    pub headers: Vec<McpKeyValueInput>,
    /// `"none"` | `"bearer"` | `"headers"` | `"oauth"`
    #[serde(default)]
    pub auth_mode: Option<String>,
    /// `None` with `keep_existing_bearer = true` preserves existing sealed bearer token on edit.
    #[serde(default)]
    pub bearer_token: Option<String>,
    #[serde(default)]
    pub keep_existing_bearer: bool,
    #[serde(default)]
    pub engines: Vec<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpDeleteRequest {
    pub entry_id: String,
    #[serde(default)]
    pub engine: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolsListRequest {
    pub entry_id: String,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub plan_fingerprint: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpDiscoveredTool {
    pub name: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub read_only: bool,
    pub destructive: bool,
    pub has_ui: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolsListResult {
    pub status: String,
    pub message: Option<String>,
    pub server_name: Option<String>,
    pub protocol_version: Option<String>,
    pub instructions: Option<String>,
    pub tools: Vec<McpDiscoveredTool>,
    pub tool_count: usize,
    pub elapsed_ms: u64,
    pub supports_oauth: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSetToolEnabledRequest {
    pub server_key: String,
    pub server_name: String,
    #[serde(default)]
    pub engine: Option<String>,
    pub tool_names: Vec<String>,
    pub enabled: bool,
}

/// Resolved executable MCP server target used by probes and MCP App rendering.
#[derive(Debug, Clone)]
pub(crate) struct ResolvedMcpTarget {
    pub(crate) server_key: String,
    pub(crate) server_name: String,
    pub(crate) target: ProbeTarget,
    pub(crate) is_sse: bool,
    pub(crate) supports_oauth: bool,
}

#[derive(Debug, Clone)]
struct DisabledToolRow {
    server_key: String,
    server_name: String,
    engine: String,
    tool_name: String,
}

// ---------------------------------------------------------------------------
// Database & sealed secret helpers
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Direct Apps OAuth token helper (for remote MCP servers using OAuth)
// ---------------------------------------------------------------------------

async fn oauth_bearer_for_url(account: &str, target_url: &str) -> Option<String> {
    let connections = crate::agents::connected_apps::direct::tools::connections(account)
        .await
        .ok()?;
    let normalized = target_url.trim_end_matches('/');
    let matched = connections.into_iter().find(|conn| {
        conn.url
            .trim_end_matches('/')
            .eq_ignore_ascii_case(normalized)
    })?;
    if matched.access_token.trim().is_empty() {
        None
    } else {
        Some(matched.access_token)
    }
}

// ---------------------------------------------------------------------------
// CLI user-config helpers (inspect & edit claude_user / codex_user / grok_user)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Managed server CRUD
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// MCP JSON-RPC transport (stdio, Streamable HTTP, legacy SSE)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Run-time assembly & enforcement (for runs.rs, claude_core_launch.rs, codex.rs, ticket_start.rs)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn engine_mcp_managed_list<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, MistyRuntime>,
) -> Result<McpManagedListResponse, String> {
    person_window(&webview)?;
    let store = state.environment.store();
    tokio::task::spawn_blocking(move || {
        let rows = load_managed_rows(&store)?;
        let disabled_rows = load_all_disabled_rows(&store)?;
        let mut disabled_by_server: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for row in disabled_rows {
            disabled_by_server
                .entry(row.server_key)
                .or_default()
                .push(row.tool_name);
        }
        let servers = rows
            .into_iter()
            .map(|row| {
                let secrets = load_sealed_secrets(&row.id).unwrap_or_default();
                let entry_id = format!("{MANAGED_PREFIX}{}", row.id);
                let disabled_tools = disabled_by_server
                    .get(&entry_id)
                    .cloned()
                    .unwrap_or_default();
                McpManagedServerView {
                    id: row.id,
                    entry_id,
                    name: row.name,
                    transport: row.transport,
                    url: row.url.as_deref().map(redact_url),
                    command: row.command,
                    args: row.args,
                    env_keys: row.env_keys,
                    header_keys: row.header_keys,
                    has_bearer: secrets.bearer_token.is_some(),
                    auth_mode: row.auth_mode,
                    engines: row.engines,
                    enabled: row.enabled,
                    updated_at: row.updated_at,
                    disabled_tools,
                }
            })
            .collect();
        Ok(McpManagedListResponse {
            servers,
            disabled_tools_by_server: disabled_by_server,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn engine_mcp_inspect<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, MistyRuntime>,
    entry_id: String,
    workspace: Option<String>,
) -> Result<McpInspectResult, String> {
    person_window(&webview)?;
    let store = state.environment.store();
    tokio::task::spawn_blocking(move || {
        if let Some(id) = entry_id.strip_prefix(MANAGED_PREFIX) {
            let row = load_managed_row(&store, id)?
                .ok_or_else(|| "That MCP server no longer exists.".to_owned())?;
            let secrets = load_sealed_secrets(&row.id).unwrap_or_default();
            return Ok(McpInspectResult {
                entry_id,
                origin: "managed".to_owned(),
                name: row.name,
                transport: row.transport,
                url: row.url,
                command: row.command,
                args: row.args,
                env_keys: row.env_keys,
                header_keys: row.header_keys,
                has_bearer: secrets.bearer_token.is_some(),
                auth_mode: row.auth_mode,
                engines: row.engines,
                enabled: row.enabled,
                writable: true,
                readonly_reason: None,
            });
        }
        let ws = validate_workspace_opt(workspace.as_deref())?;
        let target =
            crate::config::mcp::probe_target(&entry_id, ws.as_deref()).map_err(mcp_err_text)?;
        let (source, name) = entry_id
            .split_once(':')
            .ok_or_else(|| "Invalid MCP entry id.".to_owned())?;
        let name_owned = name.to_owned();
        let engine = source.split('_').next().unwrap_or("claude").to_owned();
        let editable = matches!(source, "claude_user" | "codex_user" | "grok_user");
        let transport = match target.transport.as_deref() {
            Some("sse") => "sse".to_owned(),
            Some("http") | Some("streamable-http") | Some("remote") => "http".to_owned(),
            Some("stdio") | Some("local") => "stdio".to_owned(),
            _ if target.url.is_some() => "http".to_owned(),
            _ => "stdio".to_owned(),
        };
        let has_bearer = target
            .headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("authorization") && v.starts_with("Bearer "));
        let header_keys: Vec<String> = target.headers.iter().map(|(k, _)| k.clone()).collect();
        let env_keys: Vec<String> = target.env.iter().map(|(k, _)| k.clone()).collect();
        let auth_mode = if transport == "stdio" {
            "none".to_owned()
        } else if has_bearer && header_keys.len() == 1 {
            "bearer".to_owned()
        } else if !header_keys.is_empty() {
            "headers".to_owned()
        } else {
            "none".to_owned()
        };
        Ok(McpInspectResult {
            entry_id,
            origin: "cli".to_owned(),
            name: name_owned,
            transport,
            url: target.url.as_deref().map(redact_url),
            command: target.command,
            args: target.args,
            env_keys,
            header_keys,
            has_bearer,
            auth_mode,
            engines: vec![engine],
            enabled: true,
            writable: editable,
            readonly_reason: (!editable).then(|| "Edit this server in its config file.".to_owned()),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn engine_mcp_save<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, MistyRuntime>,
    request: McpSaveRequest,
) -> Result<Option<McpManagedServerView>, String> {
    person_window(&webview)?;
    let store = state.environment.store();
    tokio::task::spawn_blocking(move || match request.entry_id.as_deref() {
        Some(entry_id) if entry_id.starts_with(MANAGED_PREFIX) => {
            let id = entry_id.strip_prefix(MANAGED_PREFIX).unwrap_or("");
            save_managed_server(&store, Some(id), &request).map(Some)
        }
        Some(entry_id) if !entry_id.trim().is_empty() => {
            update_cli_server(entry_id, &request)?;
            Ok(None)
        }
        _ => save_managed_server(&store, None, &request).map(Some),
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn engine_mcp_set_managed_enabled<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, MistyRuntime>,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    person_window(&webview)?;
    let clean_id = id
        .strip_prefix(MANAGED_PREFIX)
        .unwrap_or(id.as_str())
        .trim()
        .to_owned();
    if clean_id.is_empty() {
        return Err("Missing MCP server identifier.".to_owned());
    }
    let store = state.environment.store();
    tokio::task::spawn_blocking(move || {
        let conn = store.connect().map_err(db_err)?;
        ensure_tables(&conn)?;
        let changed = conn
            .execute(
                "UPDATE mcp_managed_servers SET enabled = ?1, updated_at = ?2 WHERE id = ?3",
                params![if enabled { 1_i64 } else { 0_i64 }, now_ms(), clean_id],
            )
            .map_err(db_err)?;
        if changed == 0 {
            return Err("That MCP server was not found.".to_owned());
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn engine_mcp_delete<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, MistyRuntime>,
    request: McpDeleteRequest,
) -> Result<(), String> {
    person_window(&webview)?;
    let store = state.environment.store();
    if let Some(id) = request.entry_id.strip_prefix(MANAGED_PREFIX) {
        let id = id.trim().to_owned();
        let entry_id = request.entry_id.clone();
        return tokio::task::spawn_blocking(move || {
            let conn = store.connect().map_err(db_err)?;
            ensure_tables(&conn)?;
            conn.execute("DELETE FROM mcp_managed_servers WHERE id = ?1", [&id])
                .map_err(db_err)?;
            conn.execute(
                "DELETE FROM mcp_disabled_tools WHERE server_key = ?1",
                [&entry_id],
            )
            .map_err(db_err)?;
            let _ = delete_sealed_secrets(&id);
            Ok(())
        })
        .await
        .map_err(|e| e.to_string())?;
    }

    let (source, parsed_name) = request
        .entry_id
        .split_once(':')
        .ok_or_else(|| "Invalid MCP server identifier.".to_owned())?;
    let engine = request
        .engine
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| source.split('_').next().unwrap_or(""));
    let name = request
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(parsed_name.trim());
    if name.eq_ignore_ascii_case(MISTY_SERVER_NAME) {
        return Err("Misty's own server is managed by Misty.".to_owned());
    }
    crate::config::mcp::add::remove_server(engine, name)
        .await
        .map_err(mcp_err_text)?;
    let entry_id = request.entry_id.clone();
    let _ = tokio::task::spawn_blocking(move || {
        if let Ok(conn) = store.connect() {
            let _ = ensure_tables(&conn);
            let _ = conn.execute(
                "DELETE FROM mcp_disabled_tools WHERE server_key = ?1",
                [&entry_id],
            );
        }
    })
    .await;
    Ok(())
}

#[tauri::command]
pub async fn engine_mcp_tools_list<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, MistyRuntime>,
    request: McpToolsListRequest,
) -> Result<McpToolsListResult, String> {
    person_window(&webview)?;
    let account = crate::agents::connected_apps::window_account(webview.label());
    let store = state.environment.store();
    let entry_id = request.entry_id.trim().to_owned();
    let started = Instant::now();

    let resolved = if entry_id.starts_with(MANAGED_PREFIX) {
        resolve_server_by_key(&store, &account, &entry_id).await?
    } else {
        let entry_clone = entry_id.clone();
        let workspace = request.workspace.clone();
        let fingerprint = request.plan_fingerprint.clone();
        tokio::task::spawn_blocking(move || -> Result<ResolvedMcpTarget, String> {
            let ws = validate_workspace_opt(workspace.as_deref())?;
            let target = crate::config::mcp::probe_target(&entry_clone, ws.as_deref())
                .map_err(mcp_err_text)?;
            if target.from_workspace
                && fingerprint.as_deref() != Some(probe_fingerprint(&target).as_str())
            {
                return Err(
                    "Workspace MCP config changed since it was confirmed; confirm it again."
                        .to_owned(),
                );
            }
            let server_name = entry_clone
                .split_once(':')
                .map(|(_, s)| s.to_owned())
                .unwrap_or_else(|| entry_clone.clone());
            let is_sse = target
                .transport
                .as_deref()
                .is_some_and(|t| t.eq_ignore_ascii_case("sse"));
            let supports_oauth = target
                .url
                .as_deref()
                .is_some_and(|u| u.starts_with("https://"));
            Ok(ResolvedMcpTarget {
                server_key: entry_clone,
                server_name,
                target,
                is_sse,
                supports_oauth,
            })
        })
        .await
        .map_err(|e| e.to_string())??
    };

    let outcome = match resolved.target.kind() {
        "stdio" => discover_stdio(&resolved.target).await,
        "http" => discover_http(&resolved.target, resolved.is_sse).await,
        _ => TransportOutcome::Failed(
            "The server config has neither a command nor an address to connect to.".to_owned(),
        ),
    };
    let elapsed_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;

    match outcome {
        TransportOutcome::NeedsAuth(message) => Ok(McpToolsListResult {
            status: "needs_auth".to_owned(),
            message: Some(message),
            server_name: Some(resolved.server_name),
            protocol_version: None,
            instructions: None,
            tools: Vec::new(),
            tool_count: 0,
            elapsed_ms,
            supports_oauth: resolved.supports_oauth,
        }),
        TransportOutcome::Failed(message) => Ok(McpToolsListResult {
            status: "failed".to_owned(),
            message: Some(message),
            server_name: Some(resolved.server_name),
            protocol_version: None,
            instructions: None,
            tools: Vec::new(),
            tool_count: 0,
            elapsed_ms,
            supports_oauth: resolved.supports_oauth,
        }),
        TransportOutcome::Ok(session) => {
            let store_clone = store.clone();
            let key_clone = resolved.server_key.clone();
            let disabled = tokio::task::spawn_blocking(move || {
                disabled_tools_for_key(&store_clone, &key_clone).unwrap_or_default()
            })
            .await
            .unwrap_or_default();

            let protocol_version = session
                .initialized
                .get("protocolVersion")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let server_name = session
                .initialized
                .pointer("/serverInfo/name")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or(Some(resolved.server_name));
            let instructions = session
                .initialized
                .get("instructions")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);

            let tools: Vec<McpDiscoveredTool> = session
                .tools
                .iter()
                .filter_map(|tool| {
                    let name = tool.get("name").and_then(Value::as_str)?.trim().to_owned();
                    if name.is_empty() {
                        return None;
                    }
                    let title = tool
                        .get("title")
                        .or_else(|| tool.pointer("/annotations/title"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                    let description = tool
                        .get("description")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned);
                    let read_only = tool
                        .pointer("/annotations/readOnlyHint")
                        .and_then(Value::as_bool)
                        == Some(true);
                    let destructive = tool
                        .pointer("/annotations/destructiveHint")
                        .and_then(Value::as_bool)
                        == Some(true);
                    let has_ui = tool
                        .pointer("/_meta/ui/resourceUri")
                        .or_else(|| tool.pointer("/_meta/ui~1resourceUri"))
                        .and_then(Value::as_str)
                        .is_some_and(|uri| uri.starts_with("ui://"));
                    let enabled = !disabled.contains(&name);
                    Some(McpDiscoveredTool {
                        name,
                        title,
                        description,
                        read_only,
                        destructive,
                        has_ui,
                        enabled,
                    })
                })
                .collect();
            let tool_count = tools.len();
            Ok(McpToolsListResult {
                status: "connected".to_owned(),
                message: None,
                server_name,
                protocol_version,
                instructions,
                tools,
                tool_count,
                elapsed_ms,
                supports_oauth: resolved.supports_oauth,
            })
        }
    }
}

#[tauri::command]
pub async fn engine_mcp_set_tool_enabled<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    state: State<'_, MistyRuntime>,
    request: McpSetToolEnabledRequest,
) -> Result<Vec<String>, String> {
    person_window(&webview)?;
    let server_key = request.server_key.trim().to_owned();
    let server_name = request.server_name.trim().to_owned();
    if server_key.is_empty() || server_name.is_empty() {
        return Err("Missing MCP server name or identifier.".to_owned());
    }
    if server_name.eq_ignore_ascii_case(MISTY_SERVER_NAME) {
        return Err("Misty's built-in tools are managed through page permissions.".to_owned());
    }
    let engine = request.engine.unwrap_or_default().trim().to_owned();
    let tool_names: Vec<String> = request
        .tool_names
        .into_iter()
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty() && t.len() <= 256 && !t.contains('\0'))
        .collect();
    if tool_names.is_empty() {
        return Err("Choose at least one tool to update.".to_owned());
    }
    let enabled = request.enabled;
    let store = state.environment.store();
    tokio::task::spawn_blocking(move || {
        let mut conn = store.connect().map_err(db_err)?;
        ensure_tables(&conn)?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db_err)?;
        let at = now_ms();
        for tool in &tool_names {
            if enabled {
                tx.execute(
                    "DELETE FROM mcp_disabled_tools WHERE server_key = ?1 AND tool_name = ?2",
                    params![server_key, tool],
                )
                .map_err(db_err)?;
            } else {
                tx.execute(
                    "INSERT INTO mcp_disabled_tools (server_key, server_name, engine, tool_name, disabled_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT (server_key, tool_name) DO UPDATE SET
                        server_name = excluded.server_name,
                        engine = excluded.engine,
                        disabled_at = excluded.disabled_at",
                    params![server_key, server_name, engine, tool, at],
                )
                .map_err(db_err)?;
            }
        }
        tx.commit().map_err(db_err)?;
        let remaining: Vec<String> = disabled_tools_for_key(&store, &server_key)?
            .into_iter()
            .collect();
        Ok(remaining)
    })
    .await
    .map_err(|e| e.to_string())?
}
