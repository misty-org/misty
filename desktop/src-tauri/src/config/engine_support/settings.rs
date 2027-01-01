// The engine settings the launch path reads (default model and effort per engine, Codex Fast, Codex
// home, program overrides). They belong to this device: one JSON document in misty.db
// (`cli_settings`), never synced.

pub(crate) use misty_agents::starts::config::engine_support::settings::*;

#[allow(
    clippy::disallowed_methods,
    reason = "checks the engine home the person chose, which may sit outside the engine folders the gate grants"
)]
fn validate_home_override(value: &str) -> Result<std::path::PathBuf, String> {
    let expanded = crate::config::engine_support::open_app::expand_user_path(value.trim())?;
    if !expanded.is_absolute() {
        return Err(format!("{}: not an absolute path", expanded.display()));
    }
    if expanded.exists() && !expanded.is_dir() {
        return Err(format!("{}: not a directory", expanded.display()));
    }
    let check = if expanded.exists() {
        std::fs::canonicalize(&expanded).unwrap_or_else(|_| expanded.clone())
    } else {
        expanded.clone()
    };
    reject_temp_root(&check, "homes")?;
    Ok(expanded)
}

pub fn write_settings(settings: &AppSettings) -> Result<(), String> {
    for value in settings.bin_overrides.values() {
        if let Some(path) = value.as_str().filter(|path| !path.trim().is_empty()) {
            validate_bin_override(path)?;
        }
    }
    if let Some(home) = settings
        .codex_home
        .as_deref()
        .filter(|home| !home.trim().is_empty())
    {
        validate_home_override(home)?;
    }
    let db = crate::config::engine_support::db::global().ok_or("The engine store isn't open.")?;
    let text = serde_json::to_string(settings).map_err(|e| e.to_string())?;
    let conn = db.0.lock();
    conn.execute(
        "INSERT INTO cli_settings (id, document) VALUES (1, ?1)
         ON CONFLICT(id) DO UPDATE SET document = excluded.document",
        [text],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn signed_in_here(engine: &str) -> bool {
    let Some(db) = crate::config::engine_support::db::global() else {
        return false;
    };
    let conn = db.read();
    conn.query_row(
        "SELECT 1 FROM cli_signed_in_here WHERE engine = ?1",
        [engine],
        |_| Ok(()),
    )
    .is_ok()
}

pub fn set_signed_in_here(engine: &str, signed_in: bool) -> Result<(), String> {
    let db = crate::config::engine_support::db::global().ok_or("The engine store isn't open.")?;
    let conn = db.0.lock();
    let statement = if signed_in {
        "INSERT OR IGNORE INTO cli_signed_in_here (engine) VALUES (?1)"
    } else {
        "DELETE FROM cli_signed_in_here WHERE engine = ?1"
    };
    conn.execute(statement, [engine])
        .map_err(|e| e.to_string())?;
    Ok(())
}
