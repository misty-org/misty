//! Checks and keeps what the person set for each agent CLI, and applies it to a launch.

use super::*;

pub fn validate_version(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("Version must be between 1 and 64 characters.".into());
    }
    if trimmed == "latest" {
        return Ok("latest".to_string());
    }
    if trimmed.starts_with('-') || trimmed.starts_with('.') || trimmed.contains("..") {
        return Err(format!("Invalid version string: {trimmed}"));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
    {
        return Err(format!("Version contains disallowed characters: {trimmed}"));
    }
    Ok(trimmed.to_string())
}

pub fn validate_env_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err("Environment variable name must be 1 to 128 characters.".into());
    }
    let mut chars = trimmed.chars();
    let first = chars.next().expect("non-empty");
    if !(first.is_ascii_alphabetic() || first == '_')
        || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(format!("Invalid environment variable name: {trimmed}"));
    }
    if is_blocked_env_key(trimmed) {
        return Err(format!(
            "Environment variable {trimmed} cannot be overridden for security reasons."
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_extra_args(args: &[String]) -> Result<Vec<String>, String> {
    if args.len() > MAX_EXTRA_ARGS {
        return Err(format!(
            "At most {MAX_EXTRA_ARGS} extra arguments are allowed."
        ));
    }
    let mut cleaned = Vec::with_capacity(args.len());
    for raw in args {
        let arg = raw.trim();
        if arg.is_empty() {
            continue;
        }
        if arg.len() > MAX_EXTRA_ARG_LEN {
            return Err(format!(
                "Extra argument exceeds {MAX_EXTRA_ARG_LEN} characters."
            ));
        }
        if arg.chars().any(|c| c == '\0' || c == '\r' || c == '\n') {
            return Err("Extra arguments cannot contain newlines or NUL bytes.".into());
        }
        cleaned.push(arg.to_string());
    }
    Ok(cleaned)
}

pub(super) fn validate_timeout_secs(secs: u64) -> Result<u64, String> {
    if ALLOWED_MODEL_LIST_TIMEOUTS.contains(&secs) {
        Ok(secs)
    } else {
        Err(format!(
            "Model list timeout must be one of {:?} seconds.",
            ALLOWED_MODEL_LIST_TIMEOUTS
        ))
    }
}

pub(super) fn validate_binary_source(raw: &str) -> Result<String, String> {
    match raw.trim() {
        "managed" => Ok("managed".to_string()),
        "system" => Ok("system".to_string()),
        "custom" => Ok("custom".to_string()),
        other => Err(format!("Invalid binary source: {other}")),
    }
}

// ---------------------------------------------------------------------------
// Local config persistence in misty.db
// ---------------------------------------------------------------------------

pub(super) fn read_store() -> Result<CliManageStore, String> {
    Ok(support::load_value::<CliManageStore>(STORE_KEY)?.unwrap_or_default())
}

pub(super) fn write_store(store: &CliManageStore) -> Result<(), String> {
    support::save_value(STORE_KEY, store)
}

// ---------------------------------------------------------------------------
// Managed versions filesystem layout under ~/.misty/shared/engines/<engine>/versions/<ver>
// ---------------------------------------------------------------------------

pub(super) fn versions_root(engine: &str) -> PathBuf {
    let storage = managed_package(engine)
        .map(|pkg| pkg.storage_engine)
        .unwrap_or(engine);
    InstallRoot::here().engine_dir(storage).join("versions")
}

pub(super) fn version_dir(engine: &str, version: &str) -> Result<PathBuf, String> {
    let checked = validate_version(version)?;
    if checked == "latest" {
        return Err("Concrete version required for directory lookup.".into());
    }
    Ok(versions_root(engine).join(checked))
}

pub(super) fn binary_in_prefix(prefix: &Path, binary: &str) -> Option<PathBuf> {
    let bin_dir = prefix.join("node_modules").join(".bin");
    #[cfg(windows)]
    {
        for ext in ["cmd", "exe", "bat", "ps1"] {
            let candidate = bin_dir.join(format!("{binary}.{ext}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let direct = bin_dir.join(binary);
    if direct.is_file() {
        return Some(direct);
    }
    let alt = prefix.join("bin").join(binary);
    if alt.is_file() {
        return Some(alt);
    }
    None
}

pub(super) fn read_installed_package_version(prefix: &Path, package: &str) -> Option<String> {
    let mut path = prefix.join("node_modules");
    for segment in package.split('/') {
        path.push(segment);
    }
    path.push("package.json");
    let raw = std::fs::read_to_string(path).ok()?;
    let doc: Value = serde_json::from_str(&raw).ok()?;
    doc.get("version")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

pub(super) fn compare_semver_desc(a: &str, b: &str) -> std::cmp::Ordering {
    let parse = |s: &str| -> Vec<u64> {
        s.split(['.', '-', '+'])
            .take(4)
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect()
    };
    parse(b).cmp(&parse(a)).then_with(|| b.cmp(a))
}

pub(super) fn scan_installed_versions(engine: &str, selected: &str) -> Vec<InstalledVersion> {
    let Some(pkg) = managed_package(engine) else {
        return Vec::new();
    };
    let root = versions_root(engine);
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if name.starts_with('.') || validate_version(&name).is_err() {
            continue;
        }
        let Some(bin_path) = binary_in_prefix(&path, pkg.binary) else {
            continue;
        };
        let meta_path = path.join(".misty-version.json");
        let installed_at_ms = std::fs::read_to_string(&meta_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<VersionMeta>(&raw).ok())
            .map(|meta| meta.installed_at_ms)
            .or_else(|| {
                std::fs::metadata(&bin_path)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
            })
            .unwrap_or(0);
        items.push(InstalledVersion {
            version: name,
            binary_path: bin_path.to_string_lossy().into_owned(),
            active: false,
            installed_at_ms,
        });
    }
    items.sort_by(|a, b| compare_semver_desc(&a.version, &b.version));
    let active_version = if selected == "latest" {
        items.first().map(|item| item.version.clone())
    } else if items.iter().any(|item| item.version == selected) {
        Some(selected.to_string())
    } else {
        items.first().map(|item| item.version.clone())
    };
    if let Some(active) = active_version {
        for item in &mut items {
            item.active = item.version == active;
        }
    }
    items
}

// ---------------------------------------------------------------------------
// Public runtime helpers consumed by engines/mod.rs, ticket_start.rs, models/mod.rs
// ---------------------------------------------------------------------------

/// Returns the explicitly configured binary source (`"managed"`, `"system"`, or `"custom"`), if set.
pub fn binary_source_for(engine: &str) -> Option<String> {
    read_store()
        .ok()
        .and_then(|store| store.providers.get(engine)?.binary_source.clone())
}

/// Resolves Misty's managed binary for `engine` when managed mode is active (or default and present).
pub fn managed_binary_path(engine: &str) -> Option<PathBuf> {
    let store = read_store().unwrap_or_default();
    let cfg = store.providers.get(engine);
    let source = cfg
        .and_then(|c| c.binary_source.as_deref())
        .unwrap_or("managed");
    if source == "system" || source == "custom" {
        return None;
    }
    let selected = cfg
        .and_then(|c| c.selected_version.as_deref())
        .unwrap_or("latest");
    let versions = scan_installed_versions(engine, selected);
    versions
        .into_iter()
        .find(|item| item.active)
        .map(|item| PathBuf::from(item.binary_path))
}

/// Returns validated per-provider extra CLI arguments (as individual argv entries, never shell-parsed).
pub fn extra_args_for(engine: &str) -> Vec<OsString> {
    let store = read_store().unwrap_or_default();
    store
        .providers
        .get(engine)
        .map(|cfg| {
            cfg.extra_args
                .iter()
                .filter(|arg| !arg.trim().is_empty())
                .map(OsString::from)
                .collect()
        })
        .unwrap_or_default()
}

/// Returns `(set_pairs, unset_keys)` for `engine`, resolving secret values from the OS keychain.
pub fn resolved_env_overrides(
    engine: &str,
) -> Result<(Vec<(String, String)>, Vec<String>), String> {
    let store = read_store().unwrap_or_default();
    let Some(cfg) = store.providers.get(engine) else {
        return Ok((Vec::new(), Vec::new()));
    };
    if cfg.env_vars.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let secrets = load_env_secrets(engine)?;
    let mut set_pairs = Vec::new();
    let mut unset_keys = Vec::new();
    for entry in &cfg.env_vars {
        if is_blocked_env_key(&entry.name) {
            continue;
        }
        match entry.mode {
            EnvEntryMode::Unset => unset_keys.push(entry.name.clone()),
            EnvEntryMode::Set => {
                let resolved = if entry.is_secret || is_secret_env_name(&entry.name) {
                    secrets.get(&entry.name).cloned()
                } else {
                    entry.value.clone()
                };
                if let Some(val) = resolved {
                    set_pairs.push((entry.name.clone(), val));
                }
            }
        }
    }
    Ok((set_pairs, unset_keys))
}

/// Applies per-provider extra arguments, Set/Unset environment overrides, and (when provided)
/// managed account profile isolation to a prepared launch `args` and `env` vector.
pub fn apply_launch_overrides(
    engine: &str,
    profile_id: Option<&str>,
    args: &mut Vec<String>,
    env: &mut Vec<(String, String)>,
) -> Result<(), String> {
    // 1. Extra CLI arguments
    for arg in extra_args_for(engine) {
        let text = arg.to_string_lossy().into_owned();
        if !text.is_empty() {
            args.push(text);
        }
    }
    // 2. Per-provider Set/Unset environment variables
    let (set_pairs, unset_keys) = resolved_env_overrides(engine)?;
    for key in &unset_keys {
        env.retain(|(k, _)| k != key);
    }
    for (key, value) in set_pairs {
        env.retain(|(k, _)| k != &key);
        env.push((key, value));
    }
    // 3. Managed account profile isolation (takes precedence over ambient shell credentials)
    if let Some(pid) = profile_id.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some((profile_set, profile_unset)) =
            crate::engines::account_profiles::resolve_profile_env(engine, pid)?
        {
            for key in profile_unset {
                env.retain(|(k, _)| k != key);
            }
            for (key, value) in profile_set {
                env.retain(|(k, _)| k != &key);
                env.push((key, value));
            }
        }
    }
    Ok(())
}

/// Non-secret fingerprint fragment so changing extra args, env overrides, or managed version
/// causes warm sessions to restart cleanly without leaking secret values.
pub fn fingerprint_fragment(engine: &str) -> Value {
    let store = read_store().unwrap_or_default();
    let Some(cfg) = store.providers.get(engine) else {
        return Value::Null;
    };
    let mut env_hasher = blake3::Hasher::new();
    if let Ok((set_pairs, unset_keys)) = resolved_env_overrides(engine) {
        for (k, v) in set_pairs {
            env_hasher.update(k.as_bytes());
            env_hasher.update(b"=");
            env_hasher.update(v.as_bytes());
            env_hasher.update(b"\0");
        }
        for k in unset_keys {
            env_hasher.update(b"!");
            env_hasher.update(k.as_bytes());
            env_hasher.update(b"\0");
        }
    }
    json!({
        "source": cfg.binary_source,
        "version": cfg.selected_version,
        "args": cfg.extra_args,
        "envHash": env_hasher.finalize().to_hex().to_string(),
    })
}

/// Returns the effective model-list timeout for `engine` (60s, 90s, 120s, or 180s).
pub fn model_list_timeout(engine: &str) -> Duration {
    let store = read_store().unwrap_or_default();
    let secs = store
        .providers
        .get(engine)
        .and_then(|cfg| cfg.model_list_timeout_secs)
        .unwrap_or(store.shared_model_list_timeout_secs);
    let bounded = if ALLOWED_MODEL_LIST_TIMEOUTS.contains(&secs) {
        secs
    } else {
        DEFAULT_MODEL_LIST_TIMEOUT_SECS
    };
    Duration::from_secs(bounded)
}
