//! Managed multi-account sign-in profiles for Claude Code, Codex, Grok CLI, and Antigravity,
//! plus per-chat profile bindings persisted strictly on this computer.
//!
//! Security invariants (`SECURITY.md`):
//! - **No credentials in sync:** profiles, isolated config directories
//!   (`~/.misty/profiles/<engine>/<profile_id>/`), sign-in status, and per-chat bindings live
//!   strictly on this device in `misty.db` and `0o700` local directories.
//! - Isolated directories are validated strictly under `~/.misty/profiles/<engine>/` with no
//!   path traversal or symlink escape.
//! - Guided second sign-in launches the CLI's own login inside the profile's isolated config
//!   directory with ambient shell credentials stripped, so the default account is never touched.

use crate::starts::config::provider_files::profile_launch_env;
use crate::starts::config::support;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub const PROFILE_ENGINES: [&str; 4] = ["claude", "codex", "grok", "agy"];

pub const STORE_KEY: &str = "account_profiles_v1";

/// Semantic Misty color tokens for account profiles (never raw hex).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProfileTone {
    Blue,
    Green,
    Violet,
    Amber,
    Orange,
    Red,
    Gray,
}

impl Default for ProfileTone {
    fn default() -> Self {
        Self::Blue
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StoredAccountProfile {
    pub id: String,
    pub engine: String,
    pub name: String,
    #[serde(default)]
    pub tone: ProfileTone,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub share_local_extras: bool,
    #[serde(default)]
    pub signed_in: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

pub fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountProfileStore {
    /// engine -> ordered list of managed profiles
    #[serde(default)]
    pub by_engine: BTreeMap<String, Vec<StoredAccountProfile>>,
}

pub fn is_profile_engine(engine: &str) -> bool {
    PROFILE_ENGINES.contains(&engine.trim())
}

pub fn checked_profile_engine(engine: &str) -> Result<String, String> {
    let trimmed = engine.trim();
    if is_profile_engine(trimmed) {
        Ok(trimmed.to_string())
    } else {
        Err(format!(
            "Managed account profiles are supported for Claude Code, Codex, Grok CLI, and Antigravity (not {trimmed})."
        ))
    }
}

pub fn validate_profile_id(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || trimmed == "default"
        || trimmed.starts_with("__")
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return Err("Invalid profile identifier.".into());
    }
    Ok(trimmed.to_string())
}

pub fn profiles_root() -> PathBuf {
    #[cfg(any(test, feature = "test-fixtures"))]
    {
        if let Some(home) = std::env::var_os("MISTY_TEST_ENGINE_HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home).join(".misty").join("profiles");
        }
    }
    super::kept::home()
        .unwrap_or_else(|| support::home_dir().join(".misty"))
        .join("profiles")
}

pub fn profile_dir(engine: &str, profile_id: &str) -> Result<PathBuf, String> {
    let engine = checked_profile_engine(engine)?;
    let profile_id = validate_profile_id(profile_id)?;
    Ok(profiles_root().join(engine).join(profile_id))
}

pub fn create_private_dir(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Couldn't create profile parent directory: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
    }
    if !path.exists() {
        #[allow(unused_mut)]
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder
            .create(path)
            .map_err(|e| format!("Couldn't create isolated profile folder: {e}"))?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("Couldn't secure isolated profile folder permissions: {e}"))?;
    }
    Ok(())
}

pub fn read_store() -> Result<AccountProfileStore, String> {
    Ok(support::load_value::<AccountProfileStore>(STORE_KEY)?.unwrap_or_default())
}

pub fn connect_chat_profiles() -> Result<rusqlite::Connection, String> {
    let conn = support::connect()?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS engine_chat_profiles (
             account TEXT NOT NULL,
             conversation_id TEXT NOT NULL,
             engine TEXT NOT NULL,
             profile_id TEXT NOT NULL,
             updated_at INTEGER NOT NULL,
             PRIMARY KEY (account, conversation_id, engine)
         ) WITHOUT ROWID;",
    )
    .map_err(|e| e.to_string())?;
    Ok(conn)
}

/// Looks up an enabled managed account profile for `(engine, profile_id)` and returns
/// `(set_env, unset_keys)` if `profile_id` refers to an account profile (or `Ok(None)` if
/// `profile_id` is not an account profile, e.g., a third-party API channel id).
pub fn resolve_profile_env(
    engine: &str,
    profile_id: &str,
) -> Result<Option<(HashMap<String, String>, Vec<&'static str>)>, String> {
    if !is_profile_engine(engine) {
        return Ok(None);
    }
    let store = read_store()?;
    let Some(profile) = store
        .by_engine
        .get(engine)
        .and_then(|list| list.iter().find(|p| p.id == profile_id))
    else {
        return Ok(None);
    };
    if !profile.enabled {
        return Err(format!(
            "Account profile \"{}\" is turned off in Hub.",
            profile.name
        ));
    }
    let dir = profile_dir(engine, &profile.id)?;
    create_private_dir(&dir)?;
    Ok(profile_launch_env(engine, &dir))
}

/// Reads the persisted per-chat account profile binding for `(account, conversation_id, engine)`.
pub fn chat_profile(account: &str, conversation_id: &str, engine: &str) -> Option<String> {
    if conversation_id.trim().is_empty() || !is_profile_engine(engine) {
        return None;
    }
    use rusqlite::OptionalExtension;
    let conn = connect_chat_profiles().ok()?;
    let bound: Option<String> = conn
        .query_row(
            "SELECT profile_id FROM engine_chat_profiles
             WHERE account = ?1 AND conversation_id = ?2 AND engine = ?3",
            rusqlite::params![account, conversation_id, engine],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let pid = bound.filter(|id| !id.trim().is_empty())?;
    // Only return the binding if the profile still exists and is enabled.
    let store = read_store().ok()?;
    let valid = store
        .by_engine
        .get(engine)
        .is_some_and(|list| list.iter().any(|p| p.id == pid && p.enabled));
    valid.then_some(pid)
}
