use super::support;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub fn is_blocked_env_key(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    if upper.starts_with("DYLD_")
        || upper.starts_with("LD_")
        || upper.starts_with("GIT_CONFIG_KEY_")
        || upper.starts_with("GIT_CONFIG_VALUE_")
    {
        return true;
    }
    matches!(
        upper.as_str(),
        "NODE_OPTIONS"
            | "NODE_REPL_EXTERNAL_MODULE"
            | "NODE_EXTRA_CA_CERTS"
            | "BASH_ENV"
            | "ENV"
            | "SHELLOPTS"
            | "PYTHONSTARTUP"
            | "PYTHONINSPECT"
            | "PYTHONPATH"
            | "RUBYOPT"
            | "PERL5OPT"
            | "PATH"
            | "HTTP_PROXY"
            | "HTTPS_PROXY"
            | "ALL_PROXY"
            | "GIT_SSH"
            | "GIT_SSH_COMMAND"
            | "GIT_CONFIG_GLOBAL"
            | "GIT_CONFIG_SYSTEM"
            | "GIT_CONFIG_COUNT"
            | "GIT_TEMPLATE_DIR"
            | "GIT_EXEC_PATH"
            | "SSH_ASKPASS"
            | "PROMPT_COMMAND"
            | "EDITOR"
            | "GIT_PAGER"
            | "PAGER"
            | "IFS"
    )
}

pub fn env_mapping(engine: &str) -> [(&'static str, &'static str); 4] {
    match engine {
        "claude" => [
            ("baseUrl", "ANTHROPIC_BASE_URL"),
            ("apiKey", "ANTHROPIC_AUTH_TOKEN"),
            ("model", "ANTHROPIC_MODEL"),
            ("configDir", "CLAUDE_CONFIG_DIR"),
        ],
        "grok" => [
            ("baseUrl", "GROK_BASE_URL"),
            ("apiKey", "GROK_API_KEY"),
            ("model", "GROK_MODEL"),
            ("configDir", "GROK_HOME"),
        ],
        "codex" => [
            ("baseUrl", "OPENAI_BASE_URL"),
            ("apiKey", "OPENAI_API_KEY"),
            ("model", ""),
            ("configDir", "CODEX_HOME"),
        ],
        "agy" => [
            ("baseUrl", "ANTIGRAVITY_BASE_URL"),
            ("apiKey", "ANTIGRAVITY_API_KEY"),
            ("model", "ANTIGRAVITY_MODEL"),
            ("configDir", "ANTIGRAVITY_HOME"),
        ],
        "opencode" => [
            ("baseUrl", "OPENCODE_BASE_URL"),
            ("apiKey", "OPENCODE_API_KEY"),
            ("model", "OPENCODE_MODEL"),
            ("configDir", "OPENCODE_CONFIG_DIR"),
        ],
        "cursor" => [
            ("baseUrl", "CURSOR_BASE_URL"),
            ("apiKey", "CURSOR_API_KEY"),
            ("model", "CURSOR_MODEL"),
            ("configDir", "CURSOR_CONFIG_DIR"),
        ],
        "kiro" => [
            ("baseUrl", "KIRO_BASE_URL"),
            ("apiKey", "KIRO_API_KEY"),
            ("model", "KIRO_MODEL"),
            ("configDir", "KIRO_HOME"),
        ],
        "pi" => [
            ("baseUrl", "PI_BASE_URL"),
            ("apiKey", "PI_API_KEY"),
            ("model", "PI_MODEL"),
            ("configDir", "PI_CODING_AGENT_DIR"),
        ],
        "muse" => [
            ("baseUrl", "MUSE_BASE_URL"),
            ("apiKey", "MUSE_API_KEY"),
            ("model", "MUSE_MODEL"),
            ("configDir", "MUSE_HOME"),
        ],
        "fx" => [
            ("baseUrl", "FX_BASE_URL"),
            ("apiKey", "FX_API_KEY"),
            ("model", "FX_MODEL"),
            ("configDir", "FX_HOME"),
        ],
        "amp" => [
            ("baseUrl", "AMP_BASE_URL"),
            ("apiKey", "AMP_API_KEY"),
            ("model", "AMP_MODEL"),
            ("configDir", "AMP_HOME"),
        ],
        "reasonix" => [
            ("baseUrl", "REASONIX_BASE_URL"),
            ("apiKey", "REASONIX_API_KEY"),
            ("model", "REASONIX_MODEL"),
            ("configDir", "REASONIX_HOME"),
        ],
        "openrouter" => [
            ("baseUrl", "OPENROUTER_BASE_URL"),
            ("apiKey", "OPENROUTER_API_KEY"),
            ("model", "OPENROUTER_MODEL"),
            ("configDir", "OPENCODE_CONFIG_DIR"),
        ],
        "huggingface" => [
            ("baseUrl", "HF_BASE_URL"),
            ("apiKey", "HF_TOKEN"),
            ("model", "HF_MODEL"),
            ("configDir", "OPENCODE_CONFIG_DIR"),
        ],
        _ => [
            ("baseUrl", ""),
            ("apiKey", ""),
            ("model", ""),
            ("configDir", ""),
        ],
    }
}

pub fn field_aliases(field: &str) -> &'static [&'static str] {
    match field {
        "baseUrl" => &["baseUrl", "endpointUrl"],
        "model" => &["model", "customModel"],
        "apiKey" => &["apiKey", "apiKeyRef"],
        "configDir" => &["configDir"],
        _ => &[],
    }
}

pub fn resolve_maybe_op(raw: String) -> String {
    if !raw.contains("op://") {
        return raw;
    }
    let (resolved, warnings) = crate::starts::skills_secrets::resolve_op_string_with(
        &raw,
        crate::starts::skills_secrets::resolve_op_reference,
    );
    for warning in warnings {
        eprintln!("[engine channels] 1Password secret resolution skipped ({warning})");
    }
    resolved
}

pub fn non_empty_str(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn channel_env_maps(
    provider: &Value,
) -> impl Iterator<Item = &serde_json::Map<String, Value>> + '_ {
    [
        provider.get("settingsConfig").and_then(|s| s.get("env")),
        provider.get("env"),
    ]
    .into_iter()
    .flatten()
    .filter_map(Value::as_object)
}

pub fn channel_field(engine: &str, provider: &Value, field: &str) -> Option<String> {
    for alias in field_aliases(field) {
        if let Some(v) = non_empty_str(provider.get(*alias)) {
            return Some(v);
        }
    }
    if let Some(v) = non_empty_str(provider.get(field)) {
        return Some(v);
    }
    let (_, var) = env_mapping(engine).into_iter().find(|(f, _)| *f == field)?;
    if var.is_empty() {
        return None;
    }
    channel_env_maps(provider).find_map(|map| non_empty_str(map.get(var)))
}

pub fn channel_env(engine: &str, provider: &Value) -> Result<HashMap<String, String>, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    let mut seen = HashSet::new();
    for map in channel_env_maps(provider) {
        for (key, val) in map {
            if is_blocked_env_key(key) {
                eprintln!("[engine channels] refusing to pass a blocked variable: {key}");
                continue;
            }
            if seen.contains(key) {
                continue;
            }
            let scalar = match val {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => b.to_string(),
                _ => continue,
            };
            if scalar.trim().is_empty() {
                continue;
            }
            seen.insert(key.clone());
            out.insert(key.clone(), scalar);
        }
    }
    for (field, var) in env_mapping(engine) {
        if var.is_empty() || seen.contains(var) {
            continue;
        }
        if let Some(v) = channel_field(engine, provider, field) {
            let value = if field == "configDir" {
                support::expand_user_path(&v).to_string_lossy().into_owned()
            } else if field == "apiKey" {
                resolve_maybe_op(v)
            } else {
                v
            };
            seen.insert(var.to_string());
            out.insert(var.to_string(), value);
        }
    }
    // Resolve any op:// references embedded in arbitrary env values.
    for val in out.values_mut() {
        if val.contains("op://") {
            *val = resolve_maybe_op(std::mem::take(val));
        }
    }
    if engine == "codex" && !seen.contains("OPENAI_API_KEY") {
        if let Some(key) = non_empty_str(
            provider
                .get("settingsConfig")
                .and_then(|s| s.get("auth"))
                .and_then(|a| a.get("OPENAI_API_KEY")),
        ) {
            out.insert("OPENAI_API_KEY".to_string(), key);
        }
    }
    if engine == "grok" {
        if let Some(base) = out.remove("GROK_BASE_URL") {
            let base = base.trim_end_matches('/');
            for key in [
                "GROK_MODELS_BASE_URL",
                "GROK_XAI_API_BASE_URL",
                "GROK_CLI_CHAT_PROXY_BASE_URL",
            ] {
                out.entry(key.into()).or_insert_with(|| base.to_string());
            }
            out.entry("GROK_MODELS_LIST_URL".into())
                .or_insert_with(|| format!("{base}/models"));
        }
        if let Some(key) = out.remove("GROK_API_KEY") {
            out.entry("XAI_API_KEY".into()).or_insert(key);
        }
    }
    Ok(out)
}

pub fn profile_config_dir_env_key(engine: &str) -> Option<&'static str> {
    match engine {
        "claude" => Some("CLAUDE_CONFIG_DIR"),
        "codex" => Some("CODEX_HOME"),
        "grok" => Some("GROK_HOME"),
        "agy" => Some("ANTIGRAVITY_HOME"),
        _ => None,
    }
}

/// Ambient credential env variables that must be stripped when launching an isolated managed
/// account profile so the profile never silently inherits shell keys or another account's login.
pub fn profile_ambient_auth_keys(engine: &str) -> &'static [&'static str] {
    match engine {
        "claude" => &[
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "CLAUDE_CODE_OAUTH_TOKEN",
        ],
        "codex" => &["OPENAI_API_KEY"],
        "grok" => &[
            "XAI_API_KEY",
            "GROK_API_KEY",
            "GROK_CODE_XAI_API_KEY",
            "GROK_CONFIG",
            "GROK_CONFIG_PATH",
        ],
        "agy" => &["GEMINI_API_KEY", "GOOGLE_API_KEY", "ANTIGRAVITY_API_KEY"],
        _ => &[],
    }
}

/// Returns `(set_vars, unset_keys)` to launch `engine` strictly inside an isolated `config_dir`.
pub fn profile_launch_env(
    engine: &str,
    config_dir: &Path,
) -> Option<(HashMap<String, String>, Vec<&'static str>)> {
    let dir_key = profile_config_dir_env_key(engine)?;
    let mut set_vars = HashMap::new();
    set_vars.insert(
        dir_key.to_string(),
        config_dir.to_string_lossy().into_owned(),
    );
    let unset_keys = profile_ambient_auth_keys(engine).to_vec();
    Some((set_vars, unset_keys))
}
