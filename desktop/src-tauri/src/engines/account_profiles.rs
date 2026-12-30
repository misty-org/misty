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

#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "creates and removes 0700 isolated CLI profile directories under ~/.misty/profiles"
)]

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::provider_files::profile_launch_env;
use crate::config::support;

pub const PROFILE_ENGINES: [&str; 4] = ["claude", "codex", "grok", "agy"];
const STORE_KEY: &str = "account_profiles_v1";
const MAX_PROFILES_PER_ENGINE: usize = 16;

static PROFILES_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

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

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct AccountProfileStore {
    /// engine -> ordered list of managed profiles
    #[serde(default)]
    by_engine: BTreeMap<String, Vec<StoredAccountProfile>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountProfileView {
    pub id: String,
    pub engine: String,
    pub name: String,
    pub tone: ProfileTone,
    pub enabled: bool,
    pub share_local_extras: bool,
    pub config_dir: String,
    pub signed_in: Option<bool>,
    pub detail: Option<String>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateProfileInput {
    pub engine: String,
    pub name: String,
    #[serde(default)]
    pub tone: ProfileTone,
    #[serde(default)]
    pub share_local_extras: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProfileInput {
    pub name: Option<String>,
    pub tone: Option<ProfileTone>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSignInStatus {
    pub engine: String,
    pub profile_id: String,
    pub installed: bool,
    pub signed_in: Option<bool>,
    pub detail: Option<String>,
}

// ---------------------------------------------------------------------------
// Validation & directory helpers
// ---------------------------------------------------------------------------

pub fn is_profile_engine(engine: &str) -> bool {
    PROFILE_ENGINES.contains(&engine.trim())
}

fn checked_profile_engine(engine: &str) -> Result<String, String> {
    let trimmed = engine.trim();
    if is_profile_engine(trimmed) {
        Ok(trimmed.to_string())
    } else {
        Err(format!(
            "Managed account profiles are supported for Claude Code, Codex, Grok CLI, and Antigravity (not {trimmed})."
        ))
    }
}

fn validate_profile_id(raw: &str) -> Result<String, String> {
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

fn validate_profile_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a name for this account profile.".into());
    }
    if trimmed.chars().count() > 64 {
        return Err("Profile name must be 64 characters or fewer.".into());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("Profile name cannot contain control characters.".into());
    }
    Ok(trimmed.to_string())
}

fn profiles_root() -> PathBuf {
    #[cfg(test)]
    {
        if let Some(home) = std::env::var_os("MISTY_TEST_ENGINE_HOME").filter(|v| !v.is_empty()) {
            return PathBuf::from(home).join(".misty").join("profiles");
        }
    }
    misty_core::files::paths::misty_home_dir()
        .unwrap_or_else(|| support::home_dir().join(".misty"))
        .join("profiles")
}

pub fn profile_dir(engine: &str, profile_id: &str) -> Result<PathBuf, String> {
    let engine = checked_profile_engine(engine)?;
    let profile_id = validate_profile_id(profile_id)?;
    Ok(profiles_root().join(engine).join(profile_id))
}

fn create_private_dir(path: &Path) -> Result<(), String> {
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

/// Initializes a brand-new isolated profile folder while strictly keeping credentials separate.
fn seed_profile_dir(engine: &str, target: &Path, share_local_extras: bool) -> Result<(), String> {
    create_private_dir(target)?;
    match engine {
        "claude" => {
            let native = support::claude_home();
            if native.is_dir() {
                // Always safe to share non-credential instructions and workspace tools when opted in.
                // Never copy or symlink `.credentials.json`, `.claude.json`, or auth files.
                #[cfg(unix)]
                {
                    let mut items = vec!["CLAUDE.md", "agents", "commands", "hooks"];
                    if share_local_extras {
                        items.extend(["skills", "plugins"]);
                    }
                    for name in items {
                        let src = native.join(name);
                        let dst = target.join(name);
                        if src.exists() && !dst.exists() {
                            let _ = std::os::unix::fs::symlink(&src, &dst);
                        }
                    }
                }
                #[cfg(not(unix))]
                {
                    let _ = share_local_extras;
                }
            }
        }
        "codex" => {
            let native = support::codex_home();
            let src_config = native.join("config.toml");
            let dst_config = target.join("config.toml");
            if src_config.is_file() && !dst_config.exists() {
                if let Ok(raw) = std::fs::read_to_string(&src_config) {
                    // Copy base non-secret preferences only; strip inline bearer/header secrets.
                    let sanitized: String = raw
                        .lines()
                        .filter(|line| {
                            let lower = line.to_ascii_lowercase();
                            !lower.contains("experimental_bearer_token")
                                && !lower.contains("api_key")
                                && !lower.contains("http_headers")
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    let _ = support::atomic_write(&dst_config, &sanitized);
                }
            }
            #[cfg(unix)]
            if share_local_extras {
                let skills_src = native.join("skills");
                let skills_dst = target.join("skills");
                if skills_src.is_dir() && !skills_dst.exists() {
                    let _ = std::os::unix::fs::symlink(&skills_src, &skills_dst);
                }
            }
        }
        // Grok and Antigravity profiles start completely isolated with an empty private store.
        _ => {}
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Local SQLite persistence (profile catalog + per-chat profile bindings)
// ---------------------------------------------------------------------------

fn read_store() -> Result<AccountProfileStore, String> {
    Ok(support::load_value::<AccountProfileStore>(STORE_KEY)?.unwrap_or_default())
}

fn write_store(store: &AccountProfileStore) -> Result<(), String> {
    support::save_value(STORE_KEY, store)
}

fn connect_chat_profiles() -> Result<rusqlite::Connection, String> {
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

fn to_view(profile: &StoredAccountProfile) -> AccountProfileView {
    let dir = profile_dir(&profile.engine, &profile.id)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    AccountProfileView {
        id: profile.id.clone(),
        engine: profile.engine.clone(),
        name: profile.name.clone(),
        tone: profile.tone,
        enabled: profile.enabled,
        share_local_extras: profile.share_local_extras,
        config_dir: dir,
        signed_in: profile.signed_in,
        detail: profile.detail.clone(),
        created_at_ms: profile.created_at_ms,
    }
}

// ---------------------------------------------------------------------------
// Public runtime helpers for engines/mod.rs, runs.rs, ticket_start.rs, sign_in.rs
// ---------------------------------------------------------------------------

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

/// Prepares the isolated environment for guided interactive sign-in/sign-out (`engine_cli_sign_in`).
pub fn prepare_sign_in_env(
    engine: &str,
    profile_id: &str,
) -> Result<(Vec<(String, String)>, Vec<String>), String> {
    let engine = checked_profile_engine(engine)?;
    let profile_id = validate_profile_id(profile_id)?;
    let store = read_store()?;
    let exists = store
        .by_engine
        .get(&engine)
        .is_some_and(|list| list.iter().any(|p| p.id == profile_id));
    if !exists {
        return Err("That account profile no longer exists.".into());
    }
    let dir = profile_dir(&engine, &profile_id)?;
    create_private_dir(&dir)?;
    let (set_map, unset_static) = profile_launch_env(&engine, &dir)
        .ok_or_else(|| format!("No isolated config directory mapping for {engine}."))?;
    let set_vec = set_map.into_iter().collect();
    let unset_vec = unset_static.into_iter().map(str::to_string).collect();
    Ok((set_vec, unset_vec))
}

/// Records the outcome of an interactive sign-in or sign-out for a specific profile.
pub fn record_profile_sign_in(
    engine: &str,
    profile_id: &str,
    signed_in: bool,
    detail: Option<String>,
) -> Result<(), String> {
    let _guard = PROFILES_LOCK.lock();
    let mut store = read_store()?;
    if let Some(list) = store.by_engine.get_mut(engine) {
        if let Some(profile) = list.iter_mut().find(|p| p.id == profile_id) {
            profile.signed_in = Some(signed_in);
            if detail.is_some() || !signed_in {
                profile.detail = detail;
            }
            profile.updated_at_ms = support::now_ms();
            write_store(&store)?;
        }
    }
    Ok(())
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

fn sign_in_status_args(engine: &str) -> Option<&'static [&'static str]> {
    match engine {
        "claude" => Some(&["auth", "status"]),
        "codex" => Some(&["login", "status"]),
        "grok" => Some(&["models"]),
        _ => None,
    }
}

fn parse_status_output(ok: bool, stdout: &str, stderr: &str) -> (Option<bool>, Option<String>) {
    let text = format!("{stdout}\n{stderr}");
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('{'))
        .collect();
    let detail = lines
        .iter()
        .find(|line| {
            let lower = line.to_ascii_lowercase();
            ["account", "logged", "signed", "authenticated"]
                .iter()
                .any(|word| lower.contains(word))
        })
        .or(lines.first())
        .map(|line| line.chars().take(200).collect::<String>());
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(stdout.trim()) {
        if let Some(logged_in) = value.get("loggedIn").and_then(serde_json::Value::as_bool) {
            let detail = value
                .get("email")
                .or_else(|| value.get("authMethod"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
                .or(detail);
            return (Some(logged_in), detail);
        }
    }
    let lower = text.to_ascii_lowercase();
    if ["not logged in", "not signed in", "not authenticated"]
        .iter()
        .any(|marker| lower.contains(marker))
    {
        return (Some(false), detail);
    }
    (Some(ok), detail)
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn engine_account_profiles_list<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    engine: Option<String>,
) -> Result<Vec<AccountProfileView>, String> {
    super::commands::person_window(&webview)?;
    super::commands::blocking(move || {
        let store = read_store()?;
        if let Some(engine) = engine.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if !is_profile_engine(engine) {
                return Ok(Vec::new());
            }
            return Ok(store
                .by_engine
                .get(engine)
                .map(|list| list.iter().map(to_view).collect())
                .unwrap_or_default());
        }
        let mut out = Vec::new();
        for eng in PROFILE_ENGINES {
            if let Some(list) = store.by_engine.get(eng) {
                out.extend(list.iter().map(to_view));
            }
        }
        Ok(out)
    })
    .await
}

#[tauri::command]
pub async fn engine_account_profile_create<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    input: CreateProfileInput,
) -> Result<AccountProfileView, String> {
    super::commands::person_window(&webview)?;
    super::commands::blocking(move || {
        let engine = checked_profile_engine(&input.engine)?;
        let name = validate_profile_name(&input.name)?;
        let _guard = PROFILES_LOCK.lock();
        let mut store = read_store()?;
        let list = store.by_engine.entry(engine.clone()).or_default();
        if list.len() >= MAX_PROFILES_PER_ENGINE {
            return Err(format!(
                "You can create up to {MAX_PROFILES_PER_ENGINE} account profiles per agent."
            ));
        }
        if list.iter().any(|p| p.name.eq_ignore_ascii_case(&name)) {
            return Err(format!("An account named \"{name}\" already exists."));
        }
        let id = format!("prof_{}", uuid::Uuid::new_v4().simple());
        let dir = profile_dir(&engine, &id)?;
        seed_profile_dir(&engine, &dir, input.share_local_extras)?;
        let now = support::now_ms();
        let record = StoredAccountProfile {
            id,
            engine,
            name,
            tone: input.tone,
            enabled: true,
            share_local_extras: input.share_local_extras,
            signed_in: Some(false),
            detail: None,
            created_at_ms: now,
            updated_at_ms: now,
        };
        let view = to_view(&record);
        list.push(record);
        write_store(&store)?;
        Ok(view)
    })
    .await
}

#[tauri::command]
pub async fn engine_account_profile_update<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    engine: String,
    profile_id: String,
    patch: UpdateProfileInput,
) -> Result<AccountProfileView, String> {
    super::commands::person_window(&webview)?;
    super::commands::blocking(move || {
        let engine = checked_profile_engine(&engine)?;
        let profile_id = validate_profile_id(&profile_id)?;
        let _guard = PROFILES_LOCK.lock();
        let mut store = read_store()?;
        let list = store
            .by_engine
            .get_mut(&engine)
            .ok_or("Account profile not found.")?;
        if let Some(new_name) = patch.name.as_deref() {
            let cleaned = validate_profile_name(new_name)?;
            if list
                .iter()
                .any(|p| p.id != profile_id && p.name.eq_ignore_ascii_case(&cleaned))
            {
                return Err(format!("An account named \"{cleaned}\" already exists."));
            }
        }
        let profile = list
            .iter_mut()
            .find(|p| p.id == profile_id)
            .ok_or("Account profile not found.")?;
        if let Some(new_name) = patch.name {
            profile.name = validate_profile_name(&new_name)?;
        }
        if let Some(tone) = patch.tone {
            profile.tone = tone;
        }
        if let Some(enabled) = patch.enabled {
            profile.enabled = enabled;
        }
        profile.updated_at_ms = support::now_ms();
        let view = to_view(profile);
        write_store(&store)?;
        Ok(view)
    })
    .await
}

#[tauri::command]
pub async fn engine_account_profile_delete<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    engine: String,
    profile_id: String,
) -> Result<(), String> {
    super::commands::person_window(&webview)?;
    super::commands::blocking(move || {
        let engine = checked_profile_engine(&engine)?;
        let profile_id = validate_profile_id(&profile_id)?;
        let _guard = PROFILES_LOCK.lock();
        let mut store = read_store()?;
        let list = store
            .by_engine
            .get_mut(&engine)
            .ok_or("Account profile not found.")?;
        let before = list.len();
        list.retain(|p| p.id != profile_id);
        if list.len() == before {
            return Err("Account profile not found.".into());
        }
        write_store(&store)?;

        // Clear any per-chat bindings pointing at the deleted profile.
        if let Ok(conn) = connect_chat_profiles() {
            let _ = conn.execute(
                "DELETE FROM engine_chat_profiles WHERE engine = ?1 AND profile_id = ?2",
                rusqlite::params![&engine, &profile_id],
            );
        }

        // Remove isolated profile directory safely with canonical prefix containment check.
        let root = profiles_root().join(&engine);
        let dir = profile_dir(&engine, &profile_id)?;
        if dir.exists() {
            if let (Ok(canon_root), Ok(canon_dir)) =
                (std::fs::canonicalize(&root), std::fs::canonicalize(&dir))
            {
                if canon_dir.starts_with(&canon_root) && canon_dir != canon_root {
                    let _ = std::fs::remove_dir_all(&canon_dir);
                }
            }
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn engine_account_profile_check_sign_in<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    engine: String,
    profile_id: String,
) -> Result<ProfileSignInStatus, String> {
    super::commands::person_window(&webview)?;
    let engine = checked_profile_engine(&engine)?;
    let profile_id = validate_profile_id(&profile_id)?;
    let (set_env, unset_env) = prepare_sign_in_env(&engine, &profile_id)?;

    let bin = crate::config::cli_lifecycle::engine_bin(&engine);
    let probe = crate::config::cli_lifecycle::probe_local_version(&bin).await;
    if !probe.installed {
        return Ok(ProfileSignInStatus {
            engine,
            profile_id,
            installed: false,
            signed_in: None,
            detail: None,
        });
    }

    let (signed_in, detail) = if let Some(args) = sign_in_status_args(&engine) {
        let mut cmd = crate::config::cli_lifecycle::command_for_binary(&bin);
        for key in &unset_env {
            cmd.env_remove(key);
        }
        for (key, value) in &set_env {
            cmd.env(key, value);
        }
        cmd.args(args);
        match crate::config::cli_lifecycle::run_capture(
            &mut cmd,
            std::time::Duration::from_secs(15),
        )
        .await
        {
            Ok(out) if !out.timed_out => {
                let ok = out.status.is_some_and(|s| s.success());
                parse_status_output(ok, &out.stdout, &out.stderr)
            }
            _ => (None, None),
        }
    } else {
        // Antigravity tracks profile sign-in state via the recorded sign-in flow and presence of
        // files inside its isolated ANTIGRAVITY_HOME directory.
        let engine_c = engine.clone();
        let pid_c = profile_id.clone();
        super::commands::blocking(move || {
            let store = read_store()?;
            let remembered = store
                .by_engine
                .get(&engine_c)
                .and_then(|list| list.iter().find(|p| p.id == pid_c))
                .and_then(|p| p.signed_in);
            let dir = profile_dir(&engine_c, &pid_c)?;
            let has_files = std::fs::read_dir(&dir)
                .ok()
                .is_some_and(|mut iter| iter.next().is_some());
            Ok((Some(remembered.unwrap_or(false) || has_files), None))
        })
        .await?
    };

    if let Some(status) = signed_in {
        let _ = record_profile_sign_in(&engine, &profile_id, status, detail.clone());
    }

    Ok(ProfileSignInStatus {
        engine,
        profile_id,
        installed: true,
        signed_in,
        detail,
    })
}

#[tauri::command]
pub async fn engine_chat_profile_get<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    conversation_id: String,
    engine: String,
) -> Result<Option<String>, String> {
    super::commands::person_window(&webview)?;
    super::commands::blocking(move || Ok(chat_profile(&account, &conversation_id, &engine))).await
}

#[tauri::command]
pub async fn engine_chat_profile_set<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    conversation_id: String,
    engine: String,
    profile_id: Option<String>,
) -> Result<(), String> {
    super::commands::person_window(&webview)?;
    super::commands::blocking(move || {
        let engine = checked_profile_engine(&engine)?;
        let conv = conversation_id.trim();
        if conv.is_empty() || conv.len() > 256 || conv.chars().any(char::is_control) {
            return Err("Invalid conversation id.".into());
        }
        let conn = connect_chat_profiles()?;
        match profile_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            None => {
                conn.execute(
                    "DELETE FROM engine_chat_profiles
                     WHERE account = ?1 AND conversation_id = ?2 AND engine = ?3",
                    rusqlite::params![&account, conv, &engine],
                )
                .map_err(|e| e.to_string())?;
            }
            Some(pid) => {
                let pid = validate_profile_id(pid)?;
                let store = read_store()?;
                let valid = store
                    .by_engine
                    .get(&engine)
                    .is_some_and(|list| list.iter().any(|p| p.id == pid && p.enabled));
                if !valid {
                    return Err("Selected account profile was not found or is disabled.".into());
                }
                conn.execute(
                    "INSERT INTO engine_chat_profiles (account, conversation_id, engine, profile_id, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT (account, conversation_id, engine)
                     DO UPDATE SET profile_id = excluded.profile_id, updated_at = excluded.updated_at",
                    rusqlite::params![&account, conv, &engine, &pid, support::now_ms()],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_profile_ids_and_engines() {
        assert!(is_profile_engine("claude"));
        assert!(is_profile_engine("codex"));
        assert!(is_profile_engine("grok"));
        assert!(is_profile_engine("agy"));
        assert!(!is_profile_engine("gemini"));
        assert!(!is_profile_engine("opencode"));
        assert!(validate_profile_id("prof_abc123").is_ok());
        assert!(validate_profile_id("default").is_err());
        assert!(validate_profile_id("__local__").is_err());
        assert!(validate_profile_id("../escape").is_err());
        assert!(validate_profile_id("a/b").is_err());
    }

    #[test]
    fn profile_env_isolates_config_dir_and_strips_ambient_keys() {
        use crate::config::provider_files::profile_ambient_auth_keys;
        let dir = PathBuf::from("/Users/test/.misty/profiles/claude/prof_1");
        let (set, unset) = profile_launch_env("claude", &dir).unwrap();
        assert_eq!(
            set.get("CLAUDE_CONFIG_DIR").map(String::as_str),
            Some("/Users/test/.misty/profiles/claude/prof_1")
        );
        assert!(unset.contains(&"ANTHROPIC_API_KEY"));
        assert!(unset.contains(&"ANTHROPIC_AUTH_TOKEN"));
        assert!(profile_ambient_auth_keys("grok").contains(&"XAI_API_KEY"));
        assert!(profile_ambient_auth_keys("codex").contains(&"OPENAI_API_KEY"));
        assert!(profile_ambient_auth_keys("agy").contains(&"GEMINI_API_KEY"));
    }
}
