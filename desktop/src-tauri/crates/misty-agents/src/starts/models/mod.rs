//! Per-engine model catalog for the composer's model picker.
//!
//! Codex ships its catalog inside the binary: `codex debug models` renders
//! it as JSON (the picker's entries are the ones with `visibility: "list"`).
//! Fallback when the probe fails (old binary): the CLI's own config names
//! the active model — top-level `model = "…"` in $CODEX_HOME/config.toml.
//! Claude runs entirely on the CLI's own configuration: the catalog is
//! the built-in aliases `claude --model` resolves (the /model menu's
//! entries) in menu order; the configured default from ~/.claude/settings.json is named
//! in the "default" row's subtitle, and each alias names the concrete model
//! id the CLI binary's embedded registry resolves it to. No
//! relay probe: the /model menu is built into the CLI binary. The app's
//! provider channels never feed
//! it. Grok's `-m` resolves `[model.<alias>]` sections (or
//! built-in names), never relay API ids, so its catalog is the `[model.*]`
//! tables in $GROK_HOME/config.toml with `[models].default` leading — the
//! same entries the CLI's own /model menu lists. The CLI-maintained
//! models_cache.json holds the relay's /v1/models ids, which `-m` cannot
//! resolve, so it is deliberately not a source. agy is `agy models` TSV
//! (`id<TAB>name`).

pub mod agy;
pub mod claude;
pub mod codex;
pub mod grok;
pub mod usable;

/// Where the main models are listed.
pub const MAIN_MODEL_SECTION: &str = "main";

use serde::Serialize;

pub fn resolve_claude_launch_model(selector: &str) -> String {
    claude::resolve_launch_model(selector)
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EffortLevel {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
}

impl EffortLevel {
    pub fn bare(id: &str) -> Self {
        Self {
            id: id.to_string(),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FastMode {
    pub label: String,
    pub tier: String,
}

pub fn claude_fast_offered(model: Option<&str>) -> bool {
    let Some((_, details)) = claude::account_catalog(None) else {
        return false;
    };
    match model.filter(|model| !model.trim().is_empty()) {
        Some(id) => details.get(id).is_some_and(|facts| facts.fast.is_some()),
        None => details
            .values()
            .any(|facts| facts.current && facts.fast.is_some()),
    }
}

#[derive(Debug, Clone, Default)]
pub struct ModelDetails {
    pub name: Option<String>,
    pub detail: Option<String>,
    pub efforts: Option<Vec<EffortLevel>>,
    pub default_effort: Option<String>,
    pub context_window: Option<u64>,
    pub section: Option<String>,
    pub fast: Option<FastMode>,
    pub notice: Option<String>,
    pub current: bool,
}

pub const PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

pub async fn run_probe(bin: &str, args: &[&str], probe: &str) -> Result<String, String> {
    run_probe_with_timeout(bin, args, probe, PROBE_TIMEOUT).await
}

pub async fn run_probe_for(
    engine: &str,
    bin: &str,
    args: &[&str],
    probe: &str,
) -> Result<String, String> {
    let limit = crate::starts::cli_manage::model_list_timeout(engine);
    run_probe_with_timeout(bin, args, probe, limit).await
}

pub async fn run_probe_with_timeout(
    bin: &str,
    args: &[&str],
    probe: &str,
    limit: std::time::Duration,
) -> Result<String, String> {
    let mut cmd = super::command_for_binary(bin);
    for arg in args {
        cmd.arg(arg);
    }
    cmd.kill_on_drop(true);
    #[cfg(windows)]
    super::hide_console(&mut cmd);
    let output = tokio::time::timeout(limit, cmd.output())
        .await
        .map_err(|_| format!("{bin} {probe} timed out after {} s", limit.as_secs()))?
        .map_err(|e| format!("failed to run {bin}: {e}"))?;
    if !output.status.success() {
        return Err(format!("{bin} {probe} exited with {}", output.status));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineModel {
    pub id: String,
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub provider: String,
    pub context_window: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineCatalog {
    pub models: Vec<EngineModel>,
    #[serde(skip)]
    pub details: std::collections::HashMap<String, ModelDetails>,
    pub authoritative: bool,
}

impl EngineCatalog {
    pub fn authoritative(models: Vec<EngineModel>) -> Self {
        Self {
            models,
            details: std::collections::HashMap::new(),
            authoritative: true,
        }
    }

    pub fn with_details(
        mut self,
        details: std::collections::HashMap<String, ModelDetails>,
    ) -> Self {
        self.details = details;
        self
    }
}

pub async fn list_engine_models(engine: String) -> Result<EngineCatalog, String> {
    crate::starts::config::engine_support::config::ensure_engine_enabled(&engine)?;
    match engine.as_str() {
        "codex" => Ok(codex_catalog().await),
        "grok" => Ok(grok_catalog()),
        "claude" => Ok(claude_catalog()),
        "agy" => Ok(agy_catalog().await),
        "muse" => Ok(muse_catalog().await),
        "gemini" => Ok(EngineCatalog::authoritative(Vec::new())),
        _ => Ok(acp_engine_catalog(&engine).await),
    }
}

pub fn default_models_for(engine: &str) -> Vec<EngineModel> {
    let entry = |id: &str, name: &str, provider: &str| EngineModel {
        id: id.to_owned(),
        name: Some(name.to_owned()),
        description: None,
        provider: provider.to_owned(),
        context_window: None,
    };
    match engine {
        "codex" => vec![
            entry("gpt-6.3-astra", "GPT-6.3 Astra", "codex"),
            entry("gpt-6.1-sol", "GPT-6.1 Sol", "codex"),
            entry("gpt-6-astra", "GPT-6 Astra", "codex"),
            entry("gpt-6-luna", "GPT-6 Luna", "codex"),
        ],
        "grok" => vec![
            entry("grok-4.6", "Grok 4.6", "grok"),
            entry("grok-4.5", "Grok 4.5", "grok"),
        ],
        "opencode" => vec![
            entry("default", "Default", "opencode"),
            entry("anthropic/claude-opus-5-5", "Claude Opus 5.5", "anthropic"),
            entry(
                "anthropic/claude-sonnet-5-5",
                "Claude Sonnet 5.5",
                "anthropic",
            ),
            entry(
                "anthropic/claude-fable-5-2",
                "Claude Fable 5.2",
                "anthropic",
            ),
            entry("openai/gpt-6.3-astra", "GPT-6.3 Astra", "openai"),
            entry("google/gemini-4-carbon", "Gemini 4 Carbon", "google"),
        ],
        "cursor" => vec![
            entry("default", "Auto", "cursor"),
            entry("claude-opus-5-5", "Claude Opus 5.5", "anthropic"),
            entry("claude-sonnet-5-5", "Claude Sonnet 5.5", "anthropic"),
            entry("gpt-6.3-astra", "GPT-6.3 Astra", "openai"),
        ],
        "kiro" => vec![
            entry("default", "Auto", "kiro"),
            entry("claude-opus-5-5", "Claude Opus 5.5", "anthropic"),
            entry("claude-sonnet-5-5", "Claude Sonnet 5.5", "anthropic"),
        ],
        "pi" => vec![
            entry("default", "Default", "pi"),
            entry("claude-opus-5-5", "Claude Opus 5.5", "anthropic"),
            entry("claude-sonnet-5-5", "Claude Sonnet 5.5", "anthropic"),
            entry("gpt-6.3-astra", "GPT-6.3 Astra", "openai"),
            entry("gemini-4-carbon", "Gemini 4 Carbon", "google"),
        ],
        "muse" => vec![entry("default", "Default", "muse")],
        "amp" => vec![
            entry("default", "Default", "amp"),
            entry("smart", "Smart", "amp"),
            entry("rush", "Rush", "amp"),
        ],
        "reasonix" => vec![
            entry("default", "Default", "reasonix"),
            entry("deepseek-reasoner", "DeepSeek Reasoner", "deepseek"),
            entry("deepseek-chat", "DeepSeek Chat", "deepseek"),
        ],
        "openrouter" => vec![
            entry("default", "Default", "openrouter"),
            entry(
                "anthropic/claude-sonnet-4.5",
                "Claude Sonnet 4.5",
                "openrouter",
            ),
            entry("anthropic/claude-opus-4.5", "Claude Opus 4.5", "openrouter"),
            entry("openai/gpt-5", "GPT-5", "openrouter"),
            entry("google/gemini-2.5-pro", "Gemini 2.5 Pro", "openrouter"),
        ],
        "huggingface" => vec![
            entry("default", "Default", "huggingface"),
            entry(
                "Qwen/Qwen3-Coder-480B-A35B-Instruct",
                "Qwen3 Coder 480B",
                "huggingface",
            ),
            entry("deepseek-ai/DeepSeek-R1", "DeepSeek R1", "huggingface"),
            entry("deepseek-ai/DeepSeek-V3", "DeepSeek V3", "huggingface"),
        ],
        // They list their models only inside a chat, so this one keeps the agent's own choice.
        _ => vec![entry("default", "Default", engine)],
    }
}

pub fn parse_line_models(engine: &str, output: &str) -> Vec<EngineModel> {
    let mut models = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('-') {
            continue;
        }
        let (id, name) = if let Some((left, right)) = trimmed.split_once('\t') {
            (left.trim(), Some(right.trim().to_owned()))
        } else {
            let first = trimmed.split_whitespace().next().unwrap_or("");
            (first, None)
        };
        if id.is_empty() || id.len() > 160 || !crate::starts::plain_choice(id) {
            continue;
        }
        if !models.iter().any(|m: &EngineModel| m.id == id) {
            models.push(EngineModel {
                id: id.to_owned(),
                name: name.filter(|n| !n.is_empty() && n != id),
                description: None,
                provider: engine.to_owned(),
                context_window: None,
            });
        }
    }
    models
}

pub async fn acp_engine_catalog(engine: &str) -> EngineCatalog {
    let settings =
        crate::starts::config::engine_support::settings::read_settings().unwrap_or_default();
    let bin = super::engine_bin(&settings, engine);
    let probe_args: &[&str] = match engine {
        "opencode" | "openrouter" | "huggingface" | "cursor" | "kiro" => &["models"],
        "pi" => &["--list-models"],
        _ => &[],
    };
    if !probe_args.is_empty() {
        if let Ok(output) = run_probe_for(engine, &bin, probe_args, "models").await {
            let parsed = parse_line_models(engine, &output);
            if !parsed.is_empty() {
                return EngineCatalog::authoritative(parsed);
            }
        }
    }
    EngineCatalog::authoritative(default_models_for(engine))
}

pub async fn agy_catalog() -> EngineCatalog {
    let settings =
        crate::starts::config::engine_support::settings::read_settings().unwrap_or_default();
    let bin = super::engine_bin(&settings, "agy");
    agy::agy_catalog(&bin).await
}

pub async fn muse_catalog() -> EngineCatalog {
    let settings =
        crate::starts::config::engine_support::settings::read_settings().unwrap_or_default();
    let bin = super::engine_bin(&settings, "muse");
    let program = super::resolve::find_cli_binary("muse", Some(&bin))
        .unwrap_or_else(|| std::path::PathBuf::from(&bin));
    let mut raw_env: Vec<(std::ffi::OsString, std::ffi::OsString)> = Vec::new();
    if let Some(provider) = crate::starts::channels::channel_for_id("muse", None) {
        if let Ok(channel_env) =
            crate::starts::config::engine_support::provider_files::channel_env("muse", &provider)
        {
            for (key, value) in channel_env {
                raw_env.push((key.into(), value.into()));
            }
        }
    }
    for (key, value) in crate::starts::channels::env_for("muse") {
        raw_env.push((key.into(), value.into()));
    }
    let mut env = crate::engine::run_env::run_env(&raw_env, super::resolve::cli_search_path());
    let mut ignored_args: Vec<String> = Vec::new();
    let _ = crate::starts::cli_manage::apply_launch_overrides(
        "muse",
        None,
        &mut ignored_args,
        &mut env,
    );
    let env: Vec<(std::ffi::OsString, std::ffi::OsString)> = env
        .into_iter()
        .map(|(key, value)| (key.into(), value.into()))
        .collect();
    let limit = crate::starts::cli_manage::model_list_timeout("muse");
    if let Ok(listed) =
        crate::engine::providers::muse::models::list(program, env, std::env::temp_dir(), limit)
            .await
    {
        if !listed.is_empty() {
            let mut models = Vec::with_capacity(listed.len());
            let mut details = std::collections::HashMap::new();
            let mut default_id = None;
            for item in listed {
                if item.is_default && default_id.is_none() {
                    default_id = Some(item.id.clone());
                }
                let efforts: Vec<EffortLevel> = item
                    .efforts
                    .into_iter()
                    .map(|effort| EffortLevel {
                        id: effort.id,
                        name: Some(effort.name),
                        description: effort.about,
                        badge: None,
                    })
                    .collect();
                details.insert(
                    item.id.clone(),
                    ModelDetails {
                        name: Some(item.name.clone()),
                        efforts: (!efforts.is_empty()).then_some(efforts),
                        default_effort: item.default_effort,
                        current: item.is_default,
                        ..ModelDetails::default()
                    },
                );
                models.push(EngineModel {
                    id: item.id,
                    name: Some(item.name),
                    description: None,
                    provider: "muse".to_owned(),
                    context_window: None,
                });
            }
            promote_default(&mut models, default_id.as_deref());
            return EngineCatalog::authoritative(models).with_details(details);
        }
    }
    EngineCatalog::authoritative(default_models_for("muse"))
}

pub async fn codex_catalog() -> EngineCatalog {
    let settings =
        crate::starts::config::engine_support::settings::read_settings().unwrap_or_default();
    let bin = super::engine_bin(&settings, "codex");
    if let Ok((mut models, details)) = codex::run_codex_debug_models(&bin).await {
        if !models.is_empty() {
            let configured = codex::codex_config_model();
            if let Some(window) = configured.as_ref().and_then(|model| model.context_window) {
                for model in &mut models {
                    model.context_window = Some(window);
                }
            }
            let own_provider =
                configured.is_some() && usable::configured_default("codex").is_none();
            let models = if own_provider {
                with_default_first(models, configured)
            } else {
                models
            };
            return usable::settle(
                "codex",
                EngineCatalog::authoritative(models).with_details(details),
            );
        }
    }
    let configured: Vec<EngineModel> = codex::codex_config_model().into_iter().collect();
    if !configured.is_empty() {
        return EngineCatalog::authoritative(configured);
    }
    EngineCatalog::authoritative(default_models_for("codex"))
}

pub fn grok_catalog() -> EngineCatalog {
    let local = grok::grok_local_models();
    if !local.is_empty() {
        return EngineCatalog::authoritative(local);
    }
    EngineCatalog::authoritative(default_models_for("grok"))
}

pub fn claude_catalog() -> EngineCatalog {
    let settings =
        crate::starts::config::engine_support::settings::read_settings().unwrap_or_default();
    let bin = super::engine_bin(&settings, "claude");
    let bin_path = super::resolve::find_cli_binary("claude", Some(&bin));
    if let Some((models, details)) = claude::account_catalog(bin_path.as_deref()) {
        return EngineCatalog::authoritative(models).with_details(details);
    }
    EngineCatalog::authoritative(claude::claude_models(bin_path.as_deref()))
        .with_details(claude::claude_model_details(bin_path.as_deref()))
}

pub struct AliasFields {
    pub name_keys: &'static [&'static str],
    pub context_keys: &'static [&'static str],
    pub provider_key: Option<&'static str>,
}

pub fn alias_table_catalog(
    root: &toml::Value,
    table: &str,
    default_provider: &str,
    fields: &AliasFields,
) -> Vec<EngineModel> {
    let mut models: Vec<EngineModel> = root
        .get(table)
        .and_then(toml::Value::as_table)
        .map(|table| {
            table
                .iter()
                .map(|(alias, entry)| {
                    let name = fields
                        .name_keys
                        .iter()
                        .find_map(|key| entry.get(key).and_then(toml::Value::as_str))
                        .map(str::trim)
                        .filter(|n| !n.is_empty() && *n != alias.as_str())
                        .map(str::to_string);
                    let provider = fields
                        .provider_key
                        .and_then(|key| entry.get(key).and_then(toml::Value::as_str))
                        .unwrap_or(default_provider)
                        .to_string();
                    let context_window = fields
                        .context_keys
                        .iter()
                        .find_map(|key| entry.get(key).and_then(toml::Value::as_integer))
                        .and_then(|n| u64::try_from(n).ok());
                    EngineModel {
                        id: alias.clone(),
                        name,
                        description: None,
                        provider,
                        context_window,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    models.sort_by(|a, b| a.id.cmp(&b.id));
    models
}

pub fn promote_default(models: &mut Vec<EngineModel>, default: Option<&str>) {
    if let Some(default) = default {
        if let Some(index) = models.iter().position(|m| m.id == default) {
            let entry = models.remove(index);
            models.insert(0, entry);
        }
    }
}

pub fn with_default_first(
    models: Vec<EngineModel>,
    default: Option<EngineModel>,
) -> Vec<EngineModel> {
    let Some(default) = default else {
        return models;
    };
    let mut models = models;
    match models.iter().position(|m| m.id == default.id) {
        Some(0) => models,
        Some(i) => {
            let entry = models.remove(i);
            models.insert(0, entry);
            models
        }
        None => {
            models.insert(0, default);
            models
        }
    }
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
