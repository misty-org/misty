//! The MCP servers a person added to Misty: checked, kept in the database, with their secrets sealed.

use super::*;

pub(super) fn db_err(error: rusqlite::Error) -> String {
    error.to_string()
}

pub(super) fn mcp_err_text(error: McpError) -> String {
    serde_json::to_value(&error)
        .ok()
        .and_then(|value| value["message"].as_str().map(str::to_owned))
        .unwrap_or_else(|| "MCP operation failed.".to_owned())
}

pub(super) fn ensure_tables(conn: &rusqlite::Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS mcp_managed_servers (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            transport TEXT NOT NULL,
            url TEXT,
            command TEXT,
            args_json TEXT NOT NULL DEFAULT '[]',
            env_keys_json TEXT NOT NULL DEFAULT '[]',
            header_keys_json TEXT NOT NULL DEFAULT '[]',
            auth_mode TEXT NOT NULL DEFAULT 'none',
            engines_json TEXT NOT NULL DEFAULT '[]',
            enabled INTEGER NOT NULL DEFAULT 1,
            updated_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS mcp_disabled_tools (
            server_key TEXT NOT NULL,
            server_name TEXT NOT NULL,
            engine TEXT NOT NULL DEFAULT '',
            tool_name TEXT NOT NULL,
            disabled_at INTEGER NOT NULL,
            PRIMARY KEY (server_key, tool_name)
        );",
    )
    .map_err(db_err)
}

pub(super) fn secret_entry_key(id: &str) -> String {
    format!("mcp-managed-secrets/{id}")
}

pub(super) fn load_sealed_secrets(id: &str) -> Result<SealedServerSecrets, String> {
    let raw = crate::account::credential_store::load(SECRET_SERVICE, &secret_entry_key(id))
        .map_err(|_| "Couldn't read saved MCP credentials from the keychain.".to_owned())?;
    let Some(raw) = raw.map(Zeroizing::new) else {
        return Ok(SealedServerSecrets::default());
    };
    serde_json::from_str(&raw).map_err(|_| "Saved MCP credentials couldn't be parsed.".to_owned())
}

pub(super) fn save_sealed_secrets(id: &str, secrets: &SealedServerSecrets) -> Result<(), String> {
    let empty = secrets.bearer_token.as_deref().unwrap_or("").is_empty()
        && secrets.headers.is_empty()
        && secrets.env.is_empty();
    if empty {
        return delete_sealed_secrets(id);
    }
    let payload = Zeroizing::new(
        serde_json::to_string(secrets)
            .map_err(|_| "Couldn't serialize MCP credentials.".to_owned())?,
    );
    crate::account::credential_store::store(SECRET_SERVICE, &secret_entry_key(id), &payload)
        .map_err(|_| "Couldn't save MCP credentials to the keychain.".to_owned())
}

pub(super) fn delete_sealed_secrets(id: &str) -> Result<(), String> {
    crate::account::credential_store::delete(SECRET_SERVICE, &secret_entry_key(id))
        .map_err(|_| "Couldn't remove MCP credentials from the keychain.".to_owned())
}

pub(super) fn parse_string_vec(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
}

pub(super) fn load_managed_rows(store: &Store) -> Result<Vec<ManagedServerRow>, String> {
    let conn = store.connect().map_err(db_err)?;
    ensure_tables(&conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, name, transport, url, command, args_json, env_keys_json,
                    header_keys_json, auth_mode, engines_json, enabled, updated_at
             FROM mcp_managed_servers
             ORDER BY name COLLATE NOCASE ASC",
        )
        .map_err(db_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok(ManagedServerRow {
                id: row.get(0)?,
                name: row.get(1)?,
                transport: row.get(2)?,
                url: row.get(3)?,
                command: row.get(4)?,
                args: parse_string_vec(&row.get::<_, String>(5)?),
                env_keys: parse_string_vec(&row.get::<_, String>(6)?),
                header_keys: parse_string_vec(&row.get::<_, String>(7)?),
                auth_mode: row.get(8)?,
                engines: parse_string_vec(&row.get::<_, String>(9)?),
                enabled: row.get::<_, i64>(10)? != 0,
                updated_at: row.get(11)?,
            })
        })
        .map_err(db_err)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(db_err)?);
    }
    Ok(out)
}

pub(super) fn load_managed_row(
    store: &Store,
    id: &str,
) -> Result<Option<ManagedServerRow>, String> {
    let conn = store.connect().map_err(db_err)?;
    ensure_tables(&conn)?;
    conn.query_row(
        "SELECT id, name, transport, url, command, args_json, env_keys_json,
                header_keys_json, auth_mode, engines_json, enabled, updated_at
         FROM mcp_managed_servers
         WHERE id = ?1",
        [id],
        |row| {
            Ok(ManagedServerRow {
                id: row.get(0)?,
                name: row.get(1)?,
                transport: row.get(2)?,
                url: row.get(3)?,
                command: row.get(4)?,
                args: parse_string_vec(&row.get::<_, String>(5)?),
                env_keys: parse_string_vec(&row.get::<_, String>(6)?),
                header_keys: parse_string_vec(&row.get::<_, String>(7)?),
                auth_mode: row.get(8)?,
                engines: parse_string_vec(&row.get::<_, String>(9)?),
                enabled: row.get::<_, i64>(10)? != 0,
                updated_at: row.get(11)?,
            })
        },
    )
    .optional()
    .map_err(db_err)
}

pub(super) fn load_all_disabled_rows(store: &Store) -> Result<Vec<DisabledToolRow>, String> {
    let conn = store.connect().map_err(db_err)?;
    ensure_tables(&conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT server_key, server_name, engine, tool_name
             FROM mcp_disabled_tools
             ORDER BY server_key ASC, tool_name ASC",
        )
        .map_err(db_err)?;
    let rows = stmt
        .query_map([], |row| {
            Ok(DisabledToolRow {
                server_key: row.get(0)?,
                server_name: row.get(1)?,
                engine: row.get(2)?,
                tool_name: row.get(3)?,
            })
        })
        .map_err(db_err)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(db_err)?);
    }
    Ok(out)
}

pub(super) fn disabled_tools_for_key(
    store: &Store,
    server_key: &str,
) -> Result<BTreeSet<String>, String> {
    let conn = store.connect().map_err(db_err)?;
    ensure_tables(&conn)?;
    let mut stmt = conn
        .prepare("SELECT tool_name FROM mcp_disabled_tools WHERE server_key = ?1")
        .map_err(db_err)?;
    let rows = stmt
        .query_map([server_key], |row| row.get::<_, String>(0))
        .map_err(db_err)?;
    let mut out = BTreeSet::new();
    for row in rows {
        out.insert(row.map_err(db_err)?);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Validation & redaction
// ---------------------------------------------------------------------------

pub(super) fn valid_server_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub(super) fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 128
        && !key.starts_with('-')
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub(super) fn is_loopback_host(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") || host.ends_with(".localhost") {
        return true;
    }
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    bare.parse::<std::net::IpAddr>()
        .map(|ip| ip.is_loopback())
        .unwrap_or(false)
}

pub(super) fn is_loopback_url(raw: &str) -> bool {
    url::Url::parse(raw)
        .ok()
        .and_then(|parsed| parsed.host_str().map(is_loopback_host))
        .unwrap_or(false)
}

pub(super) fn validate_remote_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 || trimmed.chars().any(char::is_control) {
        return Err("Enter a valid HTTPS server URL.".to_owned());
    }
    let parsed = url::Url::parse(trimmed).map_err(|_| {
        "Enter a valid HTTPS server URL (for example, https://mcp.example.com/mcp).".to_owned()
    })?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(
            "Do not embed credentials in the URL. Use Bearer token, Custom headers, or OAuth instead."
                .to_owned(),
        );
    }
    let host = parsed
        .host_str()
        .filter(|h| !h.is_empty())
        .ok_or_else(|| "The server URL must include a host.".to_owned())?;
    let allowed =
        parsed.scheme() == "https" || (parsed.scheme() == "http" && is_loopback_host(host));
    if !allowed {
        return Err(
            "Remote MCP servers must use https:// (or http://localhost for local development)."
                .to_owned(),
        );
    }
    Ok(parsed.to_string())
}

pub(super) fn validate_command(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 512
        || trimmed.contains('\0')
        || trimmed.contains('\n')
        || trimmed.contains('\r')
    {
        return Err("Enter a valid executable command for the stdio MCP server.".to_owned());
    }
    Ok(trimmed.to_owned())
}

pub(super) fn validate_args(args: &[String]) -> Result<Vec<String>, String> {
    if args.len() > 128 {
        return Err("Too many command arguments (maximum 128).".to_owned());
    }
    let mut clean = Vec::with_capacity(args.len());
    for arg in args {
        if arg.contains('\0') {
            return Err("Command arguments must not contain null bytes.".to_owned());
        }
        if !arg.is_empty() {
            clean.push(arg.clone());
        }
    }
    Ok(clean)
}

pub(super) fn validate_engines(engines: &[String]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for raw in engines {
        let id = raw.trim();
        if id.is_empty() {
            continue;
        }
        if !crate::config::engine_support::config::ENGINES.contains(&id) {
            return Err(format!("Unknown target engine \"{id}\"."));
        }
        if !out.iter().any(|existing| existing == id) {
            out.push(id.to_owned());
        }
    }
    if out.is_empty() {
        return Err("Select at least one target engine.".to_owned());
    }
    Ok(out)
}

pub(super) fn redact_url(raw: &str) -> String {
    const SENSITIVE: &[&str] = &[
        "key",
        "apikey",
        "api_key",
        "api-key",
        "token",
        "access_token",
        "auth",
        "authorization",
        "password",
        "passwd",
        "secret",
        "client_secret",
        "credential",
        "credentials",
        "signature",
        "sig",
    ];
    let is_sensitive = |key: &str| {
        let lowered = key.to_ascii_lowercase();
        SENSITIVE.contains(&lowered.as_str())
            || SENSITIVE.iter().any(|needle| {
                lowered
                    .strip_suffix(needle)
                    .is_some_and(|p| p.ends_with('_') || p.ends_with('-') || p.ends_with('.'))
            })
    };
    let Ok(mut parsed) = url::Url::parse(raw) else {
        return match raw.split_once('?') {
            Some((head, _)) => format!("{head}?***"),
            None => raw.to_owned(),
        };
    };
    if !parsed.username().is_empty() {
        let _ = parsed.set_username("***");
    }
    if parsed.password().is_some() {
        let _ = parsed.set_password(Some("***"));
    }
    let pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .map(|(k, v)| {
            if is_sensitive(&k) {
                (k.into_owned(), "***".to_owned())
            } else {
                (k.into_owned(), v.into_owned())
            }
        })
        .collect();
    if !pairs.is_empty() {
        let mut ser = parsed.query_pairs_mut();
        ser.clear();
        for (k, v) in pairs {
            ser.append_pair(&k, &v);
        }
    }
    parsed.to_string()
}

pub(super) fn probe_fingerprint(target: &ProbeTarget) -> String {
    let canonical = json!([
        target.kind(),
        target.transport,
        target.command,
        target.args,
        target.cwd,
        target.env,
        target.url,
        target.headers,
    ]);
    let digest = Sha256::digest(canonical.to_string().as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub(super) fn validate_workspace_opt(workspace: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = workspace.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let resolved = crate::config::support::ensure_allowed(raw)?;
    Ok(Some(resolved.to_string_lossy().into_owned()))
}

pub(super) fn save_managed_server(
    store: &Store,
    existing_id: Option<&str>,
    request: &McpSaveRequest,
) -> Result<McpManagedServerView, String> {
    let name = request.name.trim();
    if !valid_server_name(name) {
        return Err("Use letters, numbers, - and _ for the name (up to 64 characters).".to_owned());
    }
    if name.eq_ignore_ascii_case(MISTY_SERVER_NAME) {
        return Err("Misty's own server is managed by Misty.".to_owned());
    }
    let transport = request.transport.trim().to_ascii_lowercase();
    if !matches!(transport.as_str(), "http" | "sse" | "stdio") {
        return Err("Choose Remote (HTTP or SSE) or Local (stdio).".to_owned());
    }
    let engines = validate_engines(&request.engines)?;

    let (url, command, args) = if transport == "stdio" {
        let cmd = validate_command(request.command.as_deref().unwrap_or(""))?;
        let args = validate_args(&request.args)?;
        (None, Some(cmd), args)
    } else {
        let url = validate_remote_url(request.url.as_deref().unwrap_or(""))?;
        (Some(url), None, Vec::new())
    };

    let auth_mode = if transport == "stdio" {
        "none".to_owned()
    } else {
        match request.auth_mode.as_deref().unwrap_or("none") {
            "bearer" => "bearer".to_owned(),
            "headers" => "headers".to_owned(),
            "oauth" => "oauth".to_owned(),
            _ => "none".to_owned(),
        }
    };

    for pair in &request.env {
        let key = pair.key.trim();
        if key.is_empty() {
            continue;
        }
        if !valid_key(key) {
            return Err(format!("Invalid environment variable name \"{key}\"."));
        }
        if let Some(val) = pair.value.as_deref() {
            if val.contains('\0') {
                return Err("Environment variable values must not contain null bytes.".to_owned());
            }
        }
    }
    for pair in &request.headers {
        let key = pair.key.trim();
        if key.is_empty() {
            continue;
        }
        if !valid_key(key) {
            return Err(format!("Invalid HTTP header name \"{key}\"."));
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

    let id = match existing_id {
        Some(id) if !id.trim().is_empty() => id.trim().to_owned(),
        _ => format!("srv_{}", uuid::Uuid::new_v4().simple()),
    };

    let existing_row = load_managed_row(store, &id)?;
    let existing_secrets = if existing_row.is_some() {
        load_sealed_secrets(&id).unwrap_or_default()
    } else {
        SealedServerSecrets::default()
    };

    // Ensure unique name across managed servers.
    let all_rows = load_managed_rows(store)?;
    if all_rows
        .iter()
        .any(|row| row.id != id && row.name.eq_ignore_ascii_case(name))
    {
        return Err(format!("A server named \"{name}\" already exists."));
    }

    let mut next_secrets = SealedServerSecrets::default();
    if transport == "stdio" {
        next_secrets.env = merge_kv_inputs(&request.env, &existing_secrets.env);
    } else if auth_mode == "bearer" {
        if let Some(token) = request
            .bearer_token
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            next_secrets.bearer_token = Some(token.to_owned());
        } else if request.keep_existing_bearer {
            next_secrets.bearer_token = existing_secrets.bearer_token.clone();
        }
    } else if auth_mode == "headers" {
        next_secrets.headers = merge_kv_inputs(&request.headers, &existing_secrets.headers);
    }

    // Seal credentials in OS keychain first; abort DB write if keychain fails.
    save_sealed_secrets(&id, &next_secrets)?;

    let env_keys: Vec<String> = next_secrets.env.keys().cloned().collect();
    let header_keys: Vec<String> = next_secrets.headers.keys().cloned().collect();
    let enabled = request
        .enabled
        .unwrap_or_else(|| existing_row.as_ref().map_or(true, |r| r.enabled));
    let updated_at = now_ms();

    let conn = store.connect().map_err(db_err)?;
    ensure_tables(&conn)?;
    conn.execute(
        "INSERT INTO mcp_managed_servers (
            id, name, transport, url, command, args_json, env_keys_json,
            header_keys_json, auth_mode, engines_json, enabled, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT (id) DO UPDATE SET
            name = excluded.name,
            transport = excluded.transport,
            url = excluded.url,
            command = excluded.command,
            args_json = excluded.args_json,
            env_keys_json = excluded.env_keys_json,
            header_keys_json = excluded.header_keys_json,
            auth_mode = excluded.auth_mode,
            engines_json = excluded.engines_json,
            enabled = excluded.enabled,
            updated_at = excluded.updated_at",
        params![
            id,
            name,
            transport,
            url,
            command,
            serde_json::to_string(&args).unwrap_or_else(|_| "[]".to_owned()),
            serde_json::to_string(&env_keys).unwrap_or_else(|_| "[]".to_owned()),
            serde_json::to_string(&header_keys).unwrap_or_else(|_| "[]".to_owned()),
            auth_mode,
            serde_json::to_string(&engines).unwrap_or_else(|_| "[]".to_owned()),
            if enabled { 1_i64 } else { 0_i64 },
            updated_at,
        ],
    )
    .map_err(db_err)?;

    let entry_id = format!("{MANAGED_PREFIX}{id}");
    // Keep server_name in mcp_disabled_tools aligned if renamed.
    let _ = conn.execute(
        "UPDATE mcp_disabled_tools SET server_name = ?1 WHERE server_key = ?2",
        params![name, entry_id],
    );

    let disabled_tools: Vec<String> = disabled_tools_for_key(store, &entry_id)?
        .into_iter()
        .collect();
    Ok(McpManagedServerView {
        id,
        entry_id,
        name: name.to_owned(),
        transport,
        url: url.as_deref().map(redact_url),
        command,
        args,
        env_keys,
        header_keys,
        has_bearer: next_secrets.bearer_token.is_some(),
        auth_mode,
        engines,
        enabled,
        updated_at,
        disabled_tools,
    })
}

pub(super) fn managed_to_probe_target(
    row: &ManagedServerRow,
    secrets: &SealedServerSecrets,
    oauth_token: Option<String>,
) -> ResolvedMcpTarget {
    let mut headers: Vec<(String, String)> = secrets
        .headers
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if row.auth_mode == "bearer" {
        if let Some(token) = secrets.bearer_token.as_deref().filter(|t| !t.is_empty()) {
            let value = if token.starts_with("Bearer ") {
                token.to_owned()
            } else {
                format!("Bearer {token}")
            };
            headers.push(("Authorization".to_owned(), value));
        }
    } else if row.auth_mode == "oauth" {
        if let Some(token) = oauth_token.filter(|t| !t.is_empty()) {
            headers.push(("Authorization".to_owned(), format!("Bearer {token}")));
        }
    }
    let env: Vec<(String, String)> = secrets
        .env
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let supports_oauth = row.transport != "stdio"
        && row
            .url
            .as_deref()
            .is_some_and(|u| u.starts_with("https://"));
    ResolvedMcpTarget {
        server_key: format!("{MANAGED_PREFIX}{}", row.id),
        server_name: row.name.clone(),
        is_sse: row.transport == "sse",
        supports_oauth,
        target: ProbeTarget {
            command: row.command.clone(),
            args: row.args.clone(),
            env,
            cwd: None,
            url: row.url.clone(),
            headers,
            transport: Some(row.transport.clone()),
            from_workspace: false,
        },
    }
}
