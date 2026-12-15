// The engines' own MCP servers (Settings › Tools › MCP servers): what each CLI's config files
// declare, and what a live session reported.
//
// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// See NOTICE.
//
// Design constraints:
// - "Enabled in config" and "connected at runtime" are two separate sections, each with its own
//   source, collection time and failure reason.
// - Entry ids are generated here; the write commands never take a file path from the window.
//   Project sources must sit inside a folder linked to a Space (`support::ensure_allowed`).
// - Enabling and disabling is offered only for sources whose write semantics were verified on the
//   real CLI: Codex user/project `config.toml` `enabled`, the enabled/disabled lists for Claude's
//   project `.mcp.json`, and Claude's per-project `disabledMcpServers`. Everything else is shown
//   read-only with the reason.
// - Writes to one path are serialized, checked against a version (a content hash) for conflicts,
//   and replaced atomically. A file that fails to parse is never written or reset.
// - Lists and details redact URL query credentials, auth headers and environment values.
// - Misty's own server (`misty`, injected by `engines/mcp.rs`) is never listed as editable and
//   never written.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub mod add;
mod config;
pub mod oauth;
pub mod probe;
pub mod runtime;
mod sources;

use config::*;
use sources::engine_of_source;

pub const MISTY_SERVER_NAME: &str = "misty";

pub fn source_in_workspace(source: &str) -> bool {
    if source == sources::SOURCE_CLAUDE_LOCAL {
        return false;
    }
    sources::source_spec(source).is_none_or(|spec| spec.scope == "project")
}

pub fn probe_target(
    entry_id: &str,
    workspace: Option<&str>,
) -> Result<probe::ProbeTarget, McpError> {
    let (source, name) = entry_id
        .split_once(':')
        .ok_or_else(|| McpError::invalid("invalid MCP entry id"))?;
    let name = name.trim();
    if name.is_empty() {
        return Err(McpError::invalid("MCP server name must not be empty"));
    }
    let mut target = config::probe_target(source, name, workspace)?;
    target.from_workspace = source_in_workspace(source);
    Ok(target)
}

pub fn server_names(engine: Option<&str>) -> Vec<String> {
    let mut config = read_config_entries(None);
    sources::append_entries(&mut config, None);
    let mut names: Vec<String> = config
        .entries
        .into_iter()
        .filter(|entry| entry.enabled && engine.is_none_or(|engine| entry.engine == engine))
        .map(|entry| entry.name)
        .collect();
    names.sort();
    names.dedup();
    names
}

pub fn shared_servers(engine: &str, names: &[String]) -> serde_json::Map<String, serde_json::Value> {
    let mut config = read_config_entries(None);
    sources::append_entries(&mut config, None);
    let mut shared = serde_json::Map::new();
    for name in names {
        if name == MISTY_SERVER_NAME {
            continue;
        }
        let entries = config
            .entries
            .iter()
            .filter(|entry| entry.enabled && &entry.name == name);
        if entries.clone().any(|entry| entry.engine == engine) {
            continue;
        }
        let server = entries
            .filter_map(|entry| probe_target(&entry.id, None).ok())
            .find_map(|target| definition(&target));
        if let Some(server) = server {
            shared.insert(name.clone(), server);
        }
    }
    shared
}

fn definition(target: &probe::ProbeTarget) -> Option<serde_json::Value> {
    let expanded = |pairs: &[(String, String)]| -> serde_json::Map<String, serde_json::Value> {
        pairs
            .iter()
            .map(|(key, value)| (key.clone(), probe::expand_env(value).into()))
            .collect()
    };
    match target.kind() {
        "stdio" => {
            let mut server = serde_json::json!({
                "type": "stdio",
                "command": target.command.as_deref()?,
                "args": target.args,
                "env": expanded(&target.env),
            });
            if let Some(cwd) = target.cwd.as_deref() {
                server["cwd"] = cwd.into();
            }
            Some(server)
        }
        "http" => Some(serde_json::json!({
            "type": if target.transport.as_deref() == Some("sse") { "sse" } else { "http" },
            "url": probe::expand_env(target.url.as_deref()?),
            "headers": expanded(&target.headers),
        })),
        _ => None,
    }
}

pub(super) static WRITE_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpError {
    code: &'static str,
    message: String,
}

impl McpError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new("internal", message)
    }
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new("invalid_input", message)
    }
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new("not_found", message)
    }
    pub fn format(message: impl Into<String>) -> Self {
        Self::new("format", message)
    }
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new("conflict", message)
    }
    pub fn from_io(error: std::io::Error, path: &std::path::Path) -> Self {
        let code = match error.kind() {
            std::io::ErrorKind::NotFound => "not_found",
            std::io::ErrorKind::PermissionDenied => "permission",
            _ => "internal",
        };
        Self::new(code, format!("{}: {error}", path.display()))
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpConfigEntry {
    pub id: String,
    pub engine: String,
    pub name: String,
    pub source: String,
    pub scope: String,
    pub workspace_file: bool,
    pub path: String,
    pub format: String,
    pub enabled: bool,
    pub transport: Option<String>,
    pub command: Option<String>,
    pub args_count: usize,
    pub url: Option<String>,
    pub env_keys: Vec<String>,
    pub header_keys: Vec<String>,
    pub writable: bool,
    pub readonly_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub readonly_reason_code: Option<String>,
    pub version: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSourceError {
    pub source: String,
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSourceInfo {
    pub source: String,
    pub path: String,
    pub exists: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpConfigSection {
    pub entries: Vec<McpConfigEntry>,
    pub errors: Vec<McpSourceError>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpRuntimeEntry {
    pub name: String,
    pub status: Option<String>,
    pub builtin: bool,
    pub tool_names: Vec<String>,
    pub resources_count: usize,
    pub templates_count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpRuntimeSection {
    pub status: String,
    pub reason: Option<String>,
    pub workspace: Option<String>,
    pub session_id: Option<String>,
    pub collected_at: Option<i64>,
    pub entries: Vec<McpRuntimeEntry>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpEngineInventory {
    pub id: String,
    pub available: bool,
    pub support: String,
    pub sources: Vec<McpSourceInfo>,
    pub config: McpConfigSection,
    pub runtime: McpRuntimeSection,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpInventory {
    pub engines: Vec<McpEngineInventory>,
    pub collected_at: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSetEnabledRequest {
    pub entry_id: String,
    pub enabled: bool,
    pub version: String,
    #[serde(default)]
    pub workspace: Option<String>,
}

fn person_window(webview: &tauri::Webview) -> Result<(), McpError> {
    if (crate::config::host::host().is_person_window)(webview.label()) {
        Ok(())
    } else {
        Err(McpError::new(
            "permission",
            "Only a profile's window can do this.",
        ))
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, McpError> + Send + 'static,
) -> Result<T, McpError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| McpError::internal(format!("MCP worker failed: {error}")))?
}

#[tauri::command]
pub async fn engine_mcp_inventory(
    webview: tauri::Webview,
    workspace: Option<String>,
) -> Result<McpInventory, McpError> {
    person_window(&webview)?;
    blocking(move || {
        let workspace = validate_workspace(workspace.as_deref())?;
        Ok(inventory(workspace.as_deref()))
    })
    .await
}

fn inventory(workspace: Option<&str>) -> McpInventory {
    let mut config = read_config_entries(workspace);
    sources::append_entries(&mut config, workspace);
    let collected_at = now_ms();

    let by_engine = |engine: &str, available: bool, runtime: McpRuntimeSection| {
        let mut section = McpConfigSection {
            entries: config
                .entries
                .iter()
                .filter(|entry| entry.engine == engine)
                .cloned()
                .collect(),
            errors: config
                .errors
                .iter()
                .filter(|error| engine_of_source(&error.source) == Some(engine))
                .cloned()
                .collect(),
        };
        section.entries.sort_by(|a, b| {
            a.source
                .cmp(&b.source)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        let mut sources = config::engine_source_infos(engine, workspace);
        sources.extend(sources::engine_source_infos(engine, workspace));
        McpEngineInventory {
            id: engine.to_string(),
            available,
            support: "native".to_string(),
            sources,
            config: section,
            runtime,
        }
    };

    let engines = crate::config::engine_support::config::ENGINES
        .iter()
        .map(|engine| {
            let id = *engine;
            let runtime = if id == "claude" {
                runtime::claude_section(workspace)
            } else {
                McpRuntimeSection {
                    status: "unsupported".to_string(),
                    reason: None,
                    workspace: None,
                    session_id: None,
                    collected_at: None,
                    entries: Vec::new(),
                }
            };
            by_engine(id, (crate::config::host::host().installed)(id), runtime)
        })
        .collect();

    McpInventory {
        engines,
        collected_at,
    }
}

#[tauri::command]
pub async fn engine_mcp_set_enabled(
    webview: tauri::Webview,
    request: McpSetEnabledRequest,
) -> Result<McpConfigEntry, McpError> {
    person_window(&webview)?;
    if request.entry_id.ends_with(&format!(":{MISTY_SERVER_NAME}")) {
        return Err(McpError::invalid("Misty's own server is managed by Misty."));
    }
    blocking(move || {
        let workspace = validate_workspace(request.workspace.as_deref())?;
        write_enabled(
            &request.entry_id,
            request.enabled,
            &request.version,
            workspace.as_deref(),
        )
    })
    .await
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpRevealRequest {
    pub path: String,
    #[serde(default)]
    pub workspace: Option<String>,
}

#[tauri::command]
pub async fn engine_mcp_reveal(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    request: McpRevealRequest,
) -> Result<(), McpError> {
    person_window(&webview)?;
    let target = blocking(move || {
        let workspace = validate_workspace(request.workspace.as_deref())?;
        let workspace = workspace.as_deref();
        let wanted = request.path.trim();
        let mut entries = read_config_entries(workspace);
        sources::append_entries(&mut entries, workspace);
        let listed = crate::config::engine_support::config::ENGINES.iter().any(|engine| {
            config::engine_source_infos(engine, workspace)
                .into_iter()
                .chain(sources::engine_source_infos(engine, workspace))
                .any(|info| info.path == wanted)
        }) || entries.entries.iter().any(|entry| entry.path == wanted);
        if wanted.is_empty() || !listed {
            return Err(McpError::invalid("That file isn't one this page lists."));
        }
        let path = std::path::PathBuf::from(wanted);
        if ::files::fs::is_file(&path) {
            return Ok((path, true));
        }
        match path
            .parent()
            .filter(|parent| ::files::fs::is_dir(parent))
        {
            Some(parent) => Ok((parent.to_path_buf(), false)),
            None => Err(McpError::not_found(
                "Neither the file nor its folder exists yet.",
            )),
        }
    })
    .await?;
    use tauri_plugin_opener::OpenerExt;
    let opened = match target {
        (path, true) => app.opener().reveal_item_in_dir(path),
        (folder, false) => app
            .opener()
            .open_path(folder.to_string_lossy(), None::<&str>),
    };
    opened.map_err(|_| McpError::internal("The file manager couldn't be opened."))
}

pub fn now_ms() -> i64 {
    crate::config::support::now_ms()
}

fn validate_workspace(workspace: Option<&str>) -> Result<Option<String>, McpError> {
    let Some(raw) = workspace.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let resolved = crate::config::support::ensure_allowed(raw).map_err(McpError::invalid)?;
    Ok(Some(resolved.to_string_lossy().into_owned()))
}

pub fn parse_json(text: &str, path: &str) -> Result<Value, McpError> {
    serde_json::from_str::<Value>(text)
        .map_err(|error| McpError::format(format!("{path}: invalid JSON: {error}")))
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
