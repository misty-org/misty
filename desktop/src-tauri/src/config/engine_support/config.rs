// The engine ids and the launch-time channel lookup. Misty keeps no config.json of its own: a
// third-party channel comes from the provider channel store through `engines::channels`, and an
// engine is never switched off here.

use serde_json::Value;

pub const ENGINES: [&str; 38] = [
    "claude",
    "grok",
    "codex",
    "agy",
    "gemini",
    "opencode",
    "cursor",
    "kiro",
    "pi",
    "muse",
    "fx",
    "copilot",
    "droid",
    "qwen-code",
    "kimi",
    "goose",
    "codebuddy",
    "omp",
    "cline",
    "kilo",
    "devin",
    "hermes",
    "aug",
    "mimo-code",
    "dsh",
    "qoder-cn",
    "opencode2",
    "crush",
    "minimax-code",
    "ante",
    "autohand",
    "command-code",
    "mistral-vibe",
    "qoder",
    "amp",
    "reasonix",
    "openrouter",
    "huggingface",
];

pub fn ensure_engine_enabled(engine: &str) -> Result<(), String> {
    if ENGINES.contains(&engine) {
        crate::config::engine_channels::ensure_enabled(engine)
    } else {
        Err(format!("unknown engine: {engine}"))
    }
}

pub fn resolve_provider(engine: &str, provider_id: Option<&str>) -> Result<Option<Value>, String> {
    ensure_engine_enabled(engine)?;
    if engine == "gemini" {
        return crate::config::channels::resolve_provider(engine, provider_id);
    }
    Ok(crate::config::engine_channels::channel_for_id(
        engine,
        provider_id,
    ))
}
