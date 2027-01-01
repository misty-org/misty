//! Claude applies settings.json env after inheriting the process environment.
//! A private --settings overlay makes a selected channel win at that same layer.

use super::{BuiltCommand, SendRequest};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;

pub const ROUTING_KEYS: &[&str] = &[
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_MODEL",
    "ANTHROPIC_DEFAULT_OPUS_MODEL",
    "ANTHROPIC_DEFAULT_SONNET_MODEL",
    "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    "ANTHROPIC_DEFAULT_FABLE_MODEL",
    "ANTHROPIC_SMALL_FAST_MODEL",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CODE_API_KEY_FILE_DESCRIPTOR",
    "CLAUDE_CODE_OAUTH_TOKEN_FILE_DESCRIPTOR",
];

pub fn resolve_model(
    selected: Option<&str>,
    provider: Option<&Value>,
    env: &HashMap<String, String>,
) -> Option<String> {
    let Some(provider) = provider else {
        return selected.map(super::models::resolve_claude_launch_model);
    };
    let configured = env
        .get("ANTHROPIC_MODEL")
        .map(String::as_str)
        .or_else(|| {
            provider
                .pointer("/settingsConfig/model")
                .and_then(Value::as_str)
        })
        .filter(|model| !model.trim().is_empty());
    let selected = match selected.filter(|s| !s.trim().is_empty()) {
        None | Some("default") => configured?,
        Some(s) => s,
    };
    let wants_1m = selected.ends_with("[1m]");
    let raw = selected.strip_suffix("[1m]").unwrap_or(selected);
    let resolved = match raw {
        "opus" | "sonnet" | "haiku" | "fable" => env
            .get(&format!("ANTHROPIC_DEFAULT_{}_MODEL", raw.to_uppercase()))
            .map(String::as_str)
            .unwrap_or(raw),
        _ => raw,
    };
    Some(if wants_1m && !resolved.ends_with("[1m]") {
        format!("{resolved}[1m]")
    } else {
        resolved.to_string()
    })
}

pub fn apply(
    built: &mut BuiltCommand,
    provider: &Value,
    env: &HashMap<String, String>,
    req: &SendRequest,
) -> Result<(), String> {
    stage(
        built,
        provider,
        env,
        req.model.as_deref(),
        &crate::starts::config::engine_support::paths::app_home().join("claude-staging"),
    )
}

pub const PASSTHROUGH_SETTINGS_KEYS: &[&str] = &["model", "alwaysThinkingEnabled"];

pub fn stage(
    built: &mut BuiltCommand,
    provider: &Value,
    env: &HashMap<String, String>,
    model: Option<&str>,
    directory: &Path,
) -> Result<(), String> {
    let mut settings = Map::new();
    let args: Vec<String> = built
        .command
        .as_std()
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    for pair in args.windows(2) {
        if pair[0] != "--settings" {
            continue;
        }
        if let Ok(Value::Object(inline)) = serde_json::from_str::<Value>(&pair[1]) {
            settings.extend(inline);
        }
    }
    if let Some(source) = provider.get("settingsConfig").and_then(Value::as_object) {
        for &key in PASSTHROUGH_SETTINGS_KEYS {
            if let Some(value) = source.get(key) {
                settings.insert(key.to_string(), value.clone());
            }
        }
    }
    let mut overlay: Map<String, Value> = ROUTING_KEYS
        .iter()
        .map(|key| (key.to_string(), Value::String(String::new())))
        .collect();
    overlay.extend(
        env.iter()
            .map(|(key, value)| (key.clone(), Value::String(value.clone()))),
    );
    settings.insert("env".into(), Value::Object(overlay));
    settings.insert(
        "model".into(),
        Value::String(
            model
                .filter(|m| !m.trim().is_empty())
                .unwrap_or("default")
                .to_string(),
        ),
    );
    settings.insert("apiKeyHelper".into(), Value::String(String::new()));
    let content =
        serde_json::to_vec(&settings).map_err(|_| "Cannot serialize Claude channel settings")?;
    misty_core::files::fs::create_dir_all(directory)
        .map_err(|e| format!("create Claude staging directory: {e}"))?;
    let path = directory.join(format!("channel-{}.json", uuid::Uuid::new_v4()));
    let mut options = misty_core::files::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        options.mode(0o600);
    }
    let mut file = options
        .open(&path)
        .map_err(|e| format!("create private Claude settings: {e}"))?;
    built.cleanup_files.push(path.clone());
    file.write_all(&content)
        .map_err(|e| format!("write private Claude settings: {e}"))?;
    built.command.arg("--settings").arg(path);
    Ok(())
}

#[cfg(test)]
#[path = "claude_channel_tests.rs"]
mod tests;
