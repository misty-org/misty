//! Which MCP servers and tools a run gets.

use super::*;

/// Injects enabled Misty-managed MCP servers (with sealed keychain secrets or OAuth tokens
/// resolved in memory only) and attaches `disabled_tools` lists for runs targeting `engine`.
pub(crate) async fn apply_run_mcp_config(
    store: &Store,
    account: &str,
    engine: &str,
    mcp_servers: &mut Option<Value>,
) {
    let store_clone = store.clone();
    let engine_owned = engine.to_owned();
    let loaded = tokio::task::spawn_blocking(move || {
        let rows = load_managed_rows(&store_clone).unwrap_or_default();
        let disabled = load_all_disabled_rows(&store_clone).unwrap_or_default();
        let matching: Vec<(ManagedServerRow, SealedServerSecrets)> = rows
            .into_iter()
            .filter(|row| {
                row.enabled
                    && !row.name.eq_ignore_ascii_case(MISTY_SERVER_NAME)
                    && (row.engines.is_empty() || row.engines.iter().any(|e| e == &engine_owned))
            })
            .map(|row| {
                let secrets = load_sealed_secrets(&row.id).unwrap_or_default();
                (row, secrets)
            })
            .collect();
        (matching, disabled)
    })
    .await;

    let Ok((matching, disabled_rows)) = loaded else {
        return;
    };

    let mut disabled_by_name: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for row in &disabled_rows {
        if row.engine.is_empty() || row.engine == engine {
            disabled_by_name
                .entry(row.server_name.to_ascii_lowercase())
                .or_default()
                .insert(row.tool_name.clone());
        }
    }

    if !matching.is_empty() {
        let map = mcp_servers
            .get_or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut();
        if let Some(map) = map {
            for (row, secrets) in matching {
                if row.name.eq_ignore_ascii_case(MISTY_SERVER_NAME) || map.contains_key(&row.name) {
                    continue;
                }
                let mut spec = Map::new();
                if row.transport == "stdio" {
                    let Some(cmd) = row.command else { continue };
                    spec.insert("command".to_owned(), Value::String(cmd));
                    spec.insert(
                        "args".to_owned(),
                        Value::Array(row.args.into_iter().map(Value::String).collect()),
                    );
                    if !secrets.env.is_empty() {
                        spec.insert("env".to_owned(), string_map_to_json(secrets.env));
                    }
                } else {
                    let Some(url) = row.url else { continue };
                    spec.insert("type".to_owned(), Value::String(row.transport.clone()));
                    spec.insert("url".to_owned(), Value::String(url.clone()));
                    let mut headers = secrets.headers.clone();
                    if row.auth_mode == "bearer" {
                        if let Some(token) = secrets.bearer_token.filter(|t| !t.is_empty()) {
                            let val = if token.starts_with("Bearer ") {
                                token
                            } else {
                                format!("Bearer {token}")
                            };
                            headers.insert("Authorization".to_owned(), val);
                        }
                    } else if row.auth_mode == "oauth" {
                        if let Some(token) = oauth_bearer_for_url(account, &url).await {
                            headers.insert("Authorization".to_owned(), format!("Bearer {token}"));
                        }
                    }
                    if !headers.is_empty() {
                        spec.insert("headers".to_owned(), string_map_to_json(headers));
                    }
                }
                if let Some(disabled) = disabled_by_name.get(&row.name.to_ascii_lowercase()) {
                    if !disabled.is_empty() {
                        spec.insert(
                            "disabled_tools".to_owned(),
                            Value::Array(disabled.iter().cloned().map(Value::String).collect()),
                        );
                    }
                }
                map.insert(row.name, Value::Object(spec));
            }
        }
    }

    // Also attach `disabled_tools` to any already-present non-Misty servers in `mcp_servers`.
    if let Some(map) = mcp_servers.as_mut().and_then(Value::as_object_mut) {
        for (name, value) in map.iter_mut() {
            if name.eq_ignore_ascii_case(MISTY_SERVER_NAME) {
                continue;
            }
            if let Some(disabled) = disabled_by_name.get(&name.to_ascii_lowercase()) {
                if !disabled.is_empty() {
                    if let Some(obj) = value.as_object_mut() {
                        obj.insert(
                            "disabled_tools".to_owned(),
                            Value::Array(disabled.iter().cloned().map(Value::String).collect()),
                        );
                    }
                }
            }
        }
    }
}

pub(super) fn sanitize_mcp_segment(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Returns `mcp__<server>__<tool>` deny rules for Claude Code (`--disallowedTools` / `permissions.deny`).
pub(crate) fn claude_disallowed_mcp_tools(store: &Store) -> Vec<String> {
    let rows = load_all_disabled_rows(store).unwrap_or_default();
    let mut out = BTreeSet::new();
    for row in rows {
        if row.engine.is_empty() || row.engine == "claude" {
            out.insert(format!("mcp__{}__{}", row.server_name, row.tool_name));
            let clean_server = sanitize_mcp_segment(&row.server_name);
            let clean_tool = sanitize_mcp_segment(&row.tool_name);
            out.insert(format!("mcp__{clean_server}__{clean_tool}"));
        }
    }
    out.into_iter().collect()
}

/// Returns `-c mcp_servers.<server>.disabled_tools=[...]` overrides for Codex.
pub(crate) fn codex_disabled_mcp_tool_args(store: &Store) -> Vec<String> {
    let rows = load_all_disabled_rows(store).unwrap_or_default();
    let mut by_server: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for row in rows {
        if row.engine.is_empty() || row.engine == "codex" {
            let valid = !row.server_name.is_empty()
                && row
                    .server_name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
            if valid {
                by_server
                    .entry(row.server_name)
                    .or_default()
                    .insert(row.tool_name);
            }
        }
    }
    let mut args = Vec::new();
    for (server, tools) in by_server {
        let encoded: Vec<String> = tools
            .into_iter()
            .map(|t| serde_json::to_string(&t).unwrap_or_else(|_| format!("\"{t}\"")))
            .collect();
        args.push(format!(
            "mcp_servers.{server}.disabled_tools=[{}]",
            encoded.join(",")
        ));
    }
    args
}

/// Runtime tool-gate check across all engines (Claude, Codex, ACP).
/// Returns `Some(denial_reason)` if the requested MCP tool is turned off in Misty.
pub(crate) fn check_disabled_mcp_tool(
    store: &Store,
    engine: &str,
    tool_name: &str,
    server_hint: Option<&str>,
) -> Option<String> {
    let rows = load_all_disabled_rows(store).ok()?;
    if rows.is_empty() {
        return None;
    }
    let tool = tool_name.trim();
    if tool.is_empty() {
        return None;
    }
    let parsed_pair: Option<(&str, &str)> = if let Some(rest) = tool.strip_prefix("mcp__") {
        rest.split_once("__")
    } else if let Some(server) = server_hint.map(str::trim).filter(|s| !s.is_empty()) {
        Some((server, tool))
    } else {
        None
    };

    for row in rows {
        if !row.engine.is_empty() && !engine.is_empty() && row.engine != engine {
            continue;
        }
        let clean_server = sanitize_mcp_segment(&row.server_name);
        let clean_tool = sanitize_mcp_segment(&row.tool_name);
        let matches = match parsed_pair {
            Some((srv, t)) => {
                (srv.eq_ignore_ascii_case(&row.server_name)
                    || srv.eq_ignore_ascii_case(&clean_server))
                    && (t.eq_ignore_ascii_case(&row.tool_name)
                        || t.eq_ignore_ascii_case(&clean_tool))
            }
            None => {
                tool.eq_ignore_ascii_case(&format!("mcp__{}__{}", row.server_name, row.tool_name))
                    || tool.eq_ignore_ascii_case(&format!("mcp__{clean_server}__{clean_tool}"))
                    || tool
                        .eq_ignore_ascii_case(&format!("mcp_{}_{}", row.server_name, row.tool_name))
                    || tool.eq_ignore_ascii_case(&format!("{}.{}", row.server_name, row.tool_name))
            }
        };
        if matches {
            return Some(format!(
                "MCP tool \"{}\" on server \"{}\" is disabled in Misty's MCP settings.",
                row.tool_name, row.server_name
            ));
        }
    }
    None
}
