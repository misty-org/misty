//! The MCP servers a person added to Misty: checked, kept in the database, with their secrets sealed.

use super::*;

pub fn db_err(error: rusqlite::Error) -> String {
    error.to_string()
}

pub fn ensure_tables(conn: &rusqlite::Connection) -> Result<(), String> {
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

pub fn secret_entry_key(id: &str) -> String {
    format!("mcp-managed-secrets/{id}")
}

pub fn load_sealed_secrets(id: &str) -> Result<SealedServerSecrets, String> {
    let raw = crate::starts::kept::secret(SECRET_SERVICE, &secret_entry_key(id))
        .map_err(|_| "Couldn't read saved MCP credentials from the keychain.".to_owned())?;
    let Some(raw) = raw.map(Zeroizing::new) else {
        return Ok(SealedServerSecrets::default());
    };
    serde_json::from_str(&raw).map_err(|_| "Saved MCP credentials couldn't be parsed.".to_owned())
}

pub fn parse_string_vec(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
}

pub fn load_managed_rows(store: &Store) -> Result<Vec<ManagedServerRow>, String> {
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

pub fn load_all_disabled_rows(store: &Store) -> Result<Vec<DisabledToolRow>, String> {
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
