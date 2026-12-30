//! Adds and changes MCP servers in the agent CLIs' own configuration files.

use super::*;

pub(super) fn claude_user_config_path() -> PathBuf {
    if let Some(dir) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()) {
        let candidate = PathBuf::from(dir).join(".claude.json");
        if misty_core::files::fs::is_file(&candidate) {
            return candidate;
        }
    }
    crate::config::support::home_dir().join(".claude.json")
}

pub(super) fn codex_user_config_path() -> PathBuf {
    crate::config::support::codex_home().join("config.toml")
}

pub(super) fn grok_user_config_path() -> PathBuf {
    crate::config::support::engine_home(Some("GROK_HOME"), ".grok").join("config.toml")
}

pub(super) fn update_cli_server(entry_id: &str, request: &McpSaveRequest) -> Result<(), String> {
    let (source, old_name) = entry_id
        .split_once(':')
        .ok_or_else(|| "Invalid MCP server identifier.".to_owned())?;
    let old_name = old_name.trim();
    let new_name = request.name.trim();
    if !valid_server_name(new_name) {
        return Err("Use letters, numbers, - and _ for the name (up to 64 characters).".to_owned());
    }
    if new_name.eq_ignore_ascii_case(MISTY_SERVER_NAME)
        || old_name.eq_ignore_ascii_case(MISTY_SERVER_NAME)
    {
        return Err("Misty's own server is managed by Misty.".to_owned());
    }

    let transport = request.transport.trim().to_ascii_lowercase();
    if !matches!(transport.as_str(), "http" | "sse" | "stdio") {
        return Err("Transport must be http, sse, or stdio.".to_owned());
    }
    let validated_url = if transport != "stdio" {
        Some(validate_remote_url(request.url.as_deref().unwrap_or(""))?)
    } else {
        None
    };
    let validated_cmd = if transport == "stdio" {
        Some(validate_command(request.command.as_deref().unwrap_or(""))?)
    } else {
        None
    };
    let validated_args = if transport == "stdio" {
        validate_args(&request.args)?
    } else {
        Vec::new()
    };

    for pair in &request.env {
        if !valid_key(pair.key.trim()) {
            return Err(format!(
                "Invalid environment variable name \"{}\".",
                pair.key.trim()
            ));
        }
        if let Some(val) = pair.value.as_deref() {
            if val.contains('\0') {
                return Err("Environment variable values must not contain null bytes.".to_owned());
            }
        }
    }
    for pair in &request.headers {
        if !valid_key(pair.key.trim()) {
            return Err(format!("Invalid HTTP header name \"{}\".", pair.key.trim()));
        }
        if let Some(val) = pair.value.as_deref() {
            if val.contains('\0') || val.contains('\r') || val.contains('\n') {
                return Err("HTTP header values must not contain line breaks.".to_owned());
            }
        }
    }
    if let Some(token) = request.bearer_token.as_deref() {
        if token.contains('\0') || token.contains('\r') || token.contains('\n') {
            return Err("Bearer token must not contain line breaks.".to_owned());
        }
    }

    let _guard = CONFIG_WRITE_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner);

    match source {
        "claude_user" => {
            let path = claude_user_config_path();
            let raw = misty_core::files::fs::read_to_string(&path)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let mut root: Value = serde_json::from_str(&raw)
                .map_err(|e| format!("{}: invalid JSON: {e}", path.display()))?;
            let servers = root
                .get_mut("mcpServers")
                .and_then(Value::as_object_mut)
                .ok_or_else(|| "The Claude config file has no mcpServers object.".to_owned())?;
            let existing = servers
                .get(old_name)
                .and_then(Value::as_object)
                .cloned()
                .ok_or_else(|| format!("No MCP server named \"{old_name}\" was found in Claude config."))?;
            if new_name != old_name && servers.contains_key(new_name) {
                return Err(format!("Another server named \"{new_name}\" already exists in Claude config."));
            }

            let existing_env = json_string_map(existing.get("env"));
            let existing_headers = json_string_map(existing.get("headers"));

            let mut next = Map::new();
            if transport == "stdio" {
                next.insert("type".to_owned(), Value::String("stdio".to_owned()));
                next.insert("command".to_owned(), Value::String(validated_cmd.unwrap()));
                if !validated_args.is_empty() {
                    next.insert(
                        "args".to_owned(),
                        Value::Array(validated_args.into_iter().map(Value::String).collect()),
                    );
                }
                let merged_env = merge_kv_inputs(&request.env, &existing_env);
                if !merged_env.is_empty() {
                    next.insert("env".to_owned(), string_map_to_json(merged_env));
                }
            } else {
                next.insert("type".to_owned(), Value::String(transport));
                next.insert("url".to_owned(), Value::String(validated_url.unwrap()));
                let merged_headers = merge_headers_with_bearer(
                    request.auth_mode.as_deref(),
                    request.bearer_token.as_deref(),
                    request.keep_existing_bearer,
                    &request.headers,
                    &existing_headers,
                );
                if !merged_headers.is_empty() {
                    next.insert("headers".to_owned(), string_map_to_json(merged_headers));
                }
            }

            if new_name != old_name {
                servers.remove(old_name);
            }
            servers.insert(new_name.to_owned(), Value::Object(next));
            let formatted = serde_json::to_string_pretty(&root)
                .map_err(|e| format!("Serialize Claude config: {e}"))?;
            crate::config::support::atomic_write(&path, &formatted)
        }
        "codex_user" | "grok_user" => {
            let path = if source == "codex_user" {
                codex_user_config_path()
            } else {
                grok_user_config_path()
            };
            let raw = misty_core::files::fs::read_to_string(&path)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let mut document = raw
                .parse::<DocumentMut>()
                .map_err(|e| format!("{}: invalid TOML: {e}", path.display()))?;
            let servers = document
                .get_mut("mcp_servers")
                .and_then(|item| item.as_table_like_mut())
                .ok_or_else(|| "The config file has no mcp_servers table.".to_owned())?;
            let existing_table = servers
                .get(old_name)
                .and_then(|item| item.as_table_like())
                .ok_or_else(|| format!("No MCP server named \"{old_name}\" was found."))?;
            let existing_enabled = existing_table
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let existing_env = toml_string_map(existing_table.get("env"));
            let existing_headers = toml_string_map(existing_table.get("headers"));

            if new_name != old_name && servers.get(new_name).is_some() {
                return Err(format!("Another server named \"{new_name}\" already exists."));
            }

            let mut table = Table::new();
            table.insert("enabled", toml_value(request.enabled.unwrap_or(existing_enabled)));
            if transport == "stdio" {
                table.insert("command", toml_value(validated_cmd.unwrap()));
                let mut arr = Array::new();
                for arg in validated_args {
                    arr.push(arg);
                }
                table.insert("args", toml_value(arr));
                let merged_env = merge_kv_inputs(&request.env, &existing_env);
                if !merged_env.is_empty() {
                    let mut env_tbl = Table::new();
                    for (k, v) in merged_env {
                        env_tbl.insert(&k, toml_value(v));
                    }
                    table.insert("env", TomlItem::Table(env_tbl));
                }
            } else {
                if transport == "sse" {
                    table.insert("type", toml_value("sse"));
                }
                table.insert("url", toml_value(validated_url.unwrap()));
                let merged_headers = merge_headers_with_bearer(
                    request.auth_mode.as_deref(),
                    request.bearer_token.as_deref(),
                    request.keep_existing_bearer,
                    &request.headers,
                    &existing_headers,
                );
                if !merged_headers.is_empty() {
                    let mut hdr_tbl = Table::new();
                    for (k, v) in merged_headers {
                        hdr_tbl.insert(&k, toml_value(v));
                    }
                    table.insert("headers", TomlItem::Table(hdr_tbl));
                }
            }

            if new_name != old_name {
                servers.remove(old_name);
            }
            servers.insert(new_name, TomlItem::Table(table));
            crate::config::support::atomic_write(&path, &document.to_string())
        }
        _ => Err(
            "Only Misty-managed servers and user-level Claude, Codex, or Grok servers can be edited here."
                .to_owned(),
        ),
    }
}

pub(super) fn json_string_map(value: Option<&Value>) -> BTreeMap<String, String> {
    value
        .and_then(Value::as_object)
        .map(|obj| {
            obj.iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn toml_string_map(item: Option<&TomlItem>) -> BTreeMap<String, String> {
    item.and_then(|i| i.as_table_like())
        .map(|tbl| {
            tbl.iter()
                .filter_map(|(k, v)| Some((k.to_owned(), v.as_str()?.to_owned())))
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn string_map_to_json(map: BTreeMap<String, String>) -> Value {
    let mut obj = Map::new();
    for (k, v) in map {
        obj.insert(k, Value::String(v));
    }
    Value::Object(obj)
}

pub(super) fn merge_kv_inputs(
    inputs: &[McpKeyValueInput],
    existing: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for pair in inputs {
        let key = pair.key.trim();
        if key.is_empty() {
            continue;
        }
        match pair.value.as_deref() {
            Some(val) if !val.is_empty() => {
                out.insert(key.to_owned(), val.to_owned());
            }
            None => {
                if let Some(prev) = existing.get(key) {
                    out.insert(key.to_owned(), prev.clone());
                }
            }
            Some(_) => {}
        }
    }
    out
}

pub(super) fn merge_headers_with_bearer(
    auth_mode: Option<&str>,
    bearer_token: Option<&str>,
    keep_existing_bearer: bool,
    headers: &[McpKeyValueInput],
    existing_headers: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    match auth_mode.unwrap_or("none") {
        "bearer" => {
            if let Some(token) = bearer_token.map(str::trim).filter(|t| !t.is_empty()) {
                let value = if token.starts_with("Bearer ") {
                    token.to_owned()
                } else {
                    format!("Bearer {token}")
                };
                out.insert("Authorization".to_owned(), value);
            } else if keep_existing_bearer {
                if let Some((k, v)) = existing_headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
                {
                    out.insert(k.clone(), v.clone());
                }
            }
        }
        "headers" => {
            out = merge_kv_inputs(headers, existing_headers);
        }
        _ => {}
    }
    out
}
