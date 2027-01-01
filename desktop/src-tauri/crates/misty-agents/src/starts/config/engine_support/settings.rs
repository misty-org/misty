use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub default_models: HashMap<String, String>,
    pub default_efforts: HashMap<String, String>,
    pub custom_models: HashMap<String, Vec<String>>,
    pub codex_service_tier: Option<String>,
    pub claude_fast_mode: Option<bool>,
    pub codex_home: Option<String>,
    pub bin_overrides: HashMap<String, Value>,
}

impl AppSettings {
    pub fn bin_override(&self, engine: &str) -> Option<&str> {
        self.bin_overrides
            .get(&bin_override_key(engine))
            .and_then(Value::as_str)
    }
}

pub fn bin_override_key(engine: &str) -> String {
    let mut key = String::with_capacity(engine.len() + 3);
    let mut uppercase_next = false;
    for ch in engine.chars() {
        if ch == '-' {
            uppercase_next = true;
        } else if std::mem::take(&mut uppercase_next) {
            key.extend(ch.to_uppercase());
        } else {
            key.push(ch);
        }
    }
    key.push_str("Bin");
    key
}

#[allow(
    clippy::disallowed_methods,
    reason = "resolves the engine program the person pointed Misty at, which lives outside the gate"
)]
pub fn validate_bin_override(value: &str) -> Result<std::path::PathBuf, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err("empty path".to_string());
    }
    let path = std::path::PathBuf::from(trimmed);
    if !path.is_absolute() {
        return Err(format!("{trimmed}: not an absolute path"));
    }
    let canonical = std::fs::canonicalize(&path)
        .map_err(|e| format!("{}: cannot resolve ({e})", path.display()))?;
    reject_temp_root(&canonical, "binaries")?;
    Ok(canonical)
}

pub const TEMP_ROOTS: &[&str] = &[
    "/tmp",
    "/var/folders",
    "/private/tmp",
    "/private/var/folders",
];

pub fn reject_temp_root(path: &std::path::Path, kind: &str) -> Result<(), String> {
    for root in TEMP_ROOTS {
        if path.starts_with(root) {
            return Err(format!(
                "{}: {kind} under {root} are not allowed",
                path.display()
            ));
        }
    }
    Ok(())
}

pub fn read_settings() -> Result<AppSettings, String> {
    let Some(db) = crate::starts::config::engine_support::db::global() else {
        return Ok(AppSettings::default());
    };
    let text: Option<String> = {
        let conn = db.read();
        conn.query_row(
            "SELECT document FROM cli_settings WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .ok()
    };
    match text {
        Some(text) if !text.trim().is_empty() => {
            serde_json::from_str(&text).map_err(|e| format!("engine settings: {e}"))
        }
        _ => Ok(AppSettings::default()),
    }
}
