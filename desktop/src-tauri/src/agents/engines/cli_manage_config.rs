//! Checks and keeps what the person set for each agent CLI, and applies it to a launch.

use super::*;
pub(crate) use misty_agents::starts::cli_manage::manage_config::*;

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

pub(super) fn write_store(store: &CliManageStore) -> Result<(), String> {
    support::save_value(STORE_KEY, store)
}

// ---------------------------------------------------------------------------
// Managed versions filesystem layout under ~/.misty/shared/engines/<engine>/versions/<ver>
// ---------------------------------------------------------------------------

pub(super) fn version_dir(engine: &str, version: &str) -> Result<PathBuf, String> {
    let checked = validate_version(version)?;
    if checked == "latest" {
        return Err("Concrete version required for directory lookup.".into());
    }
    Ok(versions_root(engine).join(checked))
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

// ---------------------------------------------------------------------------
// Public runtime helpers consumed by engines/mod.rs, ticket_start.rs, models/mod.rs
// ---------------------------------------------------------------------------
