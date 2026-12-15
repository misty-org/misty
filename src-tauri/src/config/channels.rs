// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// See NOTICE.
//
// Provider channels: a third-party API (GLM, Kimi, DeepSeek, OpenRouter and the like) an engine
// CLI is started against instead of its own sign-in. Each engine has its channels, the one in use
// (`current`), and the official config of the CLI itself.
//
// The channel list is this computer's data in `misty.db` and never syncs. A channel's key, and
// any other secret in it (a token in its environment, a Codex bearer token or header), is kept
// apart in the credential store, sealed under the master key in the OS keychain. Windows only
// see whether a channel has a key; the key goes only into the CLI's environment, for its provider.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};

use super::support;

pub const LOCAL_PROVIDER_ID: &str = "__local_settings_json__";
pub const LEGACY_LOCAL_CONFIG_TOML_ID: &str = "__local_config_toml__";
pub const DISABLED_PROVIDER_ID: &str = "__disabled__";

pub const ENGINES: [&str; 10] = [
    "claude", "codex", "grok", "agy", "opencode", "cursor", "kiro", "pi", "muse", "fx",
];

const STORE_KEY: &str = "channels";

pub fn checked_engine(engine: &str) -> Result<String, String> {
    let trimmed = engine.trim();
    if ENGINES.contains(&trimmed) {
        Ok(trimmed.to_string())
    } else {
        Err(format!("Unknown engine: {engine}"))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ProviderSection {
    #[serde(default)]
    pub providers: Map<String, Value>,
    #[serde(default)]
    pub order: Vec<String>,
    #[serde(default)]
    pub current: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disabled_from: Option<String>,
}

impl ProviderSection {
    pub fn ordered_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .order
            .iter()
            .filter(|id| self.providers.contains_key(*id))
            .cloned()
            .collect();
        for id in self.providers.keys() {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
        ids
    }

    pub fn insert(&mut self, id: String, value: Value) {
        if !self.order.contains(&id) {
            self.order.push(id.clone());
        }
        self.providers.insert(id, value);
    }

    pub fn remove(&mut self, id: &str) -> Option<Value> {
        self.order.retain(|existing| existing != id);
        self.providers.remove(id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct CliConfig {
    #[serde(flatten)]
    pub sections: BTreeMap<String, ProviderSection>,
}

impl CliConfig {
    pub fn section(&self, engine: &str) -> Option<&ProviderSection> {
        static EMPTY: std::sync::LazyLock<ProviderSection> =
            std::sync::LazyLock::new(ProviderSection::default);
        if !ENGINES.contains(&engine) {
            return None;
        }
        Some(self.sections.get(engine).unwrap_or(&EMPTY))
    }

    pub fn section_mut(&mut self, engine: &str) -> Option<&mut ProviderSection> {
        if !ENGINES.contains(&engine) {
            return None;
        }
        Some(self.sections.entry(engine.to_string()).or_default())
    }
}

static CONFIG_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

pub fn lock() -> parking_lot::MutexGuard<'static, ()> {
    CONFIG_LOCK.lock()
}

pub fn read_config() -> Result<CliConfig, String> {
    Ok(support::load_value::<CliConfig>(STORE_KEY)?.unwrap_or_default())
}

fn write_config(config: &CliConfig) -> Result<(), String> {
    support::save_value(STORE_KEY, config)
}

type Secrets = BTreeMap<String, String>;

fn secret_account(engine: &str, id: &str) -> String {
    format!("{engine}/{id}")
}

fn is_secret_name(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    ["KEY", "TOKEN", "SECRET", "PASSWORD", "CREDENTIAL"]
        .iter()
        .any(|word| upper.contains(word))
        && !upper.ends_with("_FILE_DESCRIPTOR")
}

fn escape_pointer(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

fn split_secrets(provider: &mut Value) -> Secrets {
    let mut secrets = Secrets::new();
    let Some(root) = provider.as_object_mut() else {
        return secrets;
    };
    for key in ["apiKey", "authToken"] {
        if let Some(Value::String(value)) = root.remove(key) {
            if !value.trim().is_empty() {
                secrets.insert(format!("/{key}"), value);
            }
        }
    }
    let mut take_from = |map: &mut Map<String, Value>, prefix: &str, all: bool| {
        let names: Vec<String> = map
            .iter()
            .filter(|(name, value)| value.is_string() && (all || is_secret_name(name)))
            .map(|(name, _)| name.clone())
            .collect();
        for name in names {
            if let Some(Value::String(value)) = map.remove(&name) {
                if !value.trim().is_empty() {
                    secrets.insert(format!("{prefix}/{}", escape_pointer(&name)), value);
                }
            }
        }
    };
    if let Some(env) = root.get_mut("env").and_then(Value::as_object_mut) {
        take_from(env, "/env", false);
    }
    if let Some(settings) = root
        .get_mut("settingsConfig")
        .and_then(Value::as_object_mut)
    {
        if let Some(env) = settings.get_mut("env").and_then(Value::as_object_mut) {
            take_from(env, "/settingsConfig/env", false);
        }
        if let Some(auth) = settings.get_mut("auth").and_then(Value::as_object_mut) {
            take_from(auth, "/settingsConfig/auth", true);
        }
        let secret_config = settings
            .get("config")
            .and_then(Value::as_str)
            .is_some_and(|text| {
                text.contains("experimental_bearer_token") || text.contains("http_headers")
            });
        if secret_config {
            if let Some(Value::String(text)) = settings.remove("config") {
                secrets.insert("/settingsConfig/config".into(), text);
            }
        }
    }
    secrets
}

fn merge_secrets(provider: &mut Value, secrets: &Secrets) {
    for (pointer, value) in secrets {
        let segments: Vec<String> = pointer
            .split('/')
            .skip(1)
            .map(|segment| segment.replace("~1", "/").replace("~0", "~"))
            .collect();
        let Some((last, parents)) = segments.split_last() else {
            continue;
        };
        let mut node = &mut *provider;
        for segment in parents {
            if !node.is_object() {
                *node = Value::Object(Map::new());
            }
            node = node
                .as_object_mut()
                .expect("object above")
                .entry(segment.clone())
                .or_insert_with(|| Value::Object(Map::new()));
        }
        if let Some(map) = node.as_object_mut() {
            map.insert(last.clone(), Value::String(value.clone()));
        }
    }
}

#[cfg(not(any(test, test)))]
mod secret_store {
    pub fn load(account: &str) -> Result<Option<String>, String> {
        super::support::load_secret(account)
    }
    pub fn store(account: &str, value: &str) -> Result<(), String> {
        super::support::store_secret(account, value)
    }
    pub fn delete(account: &str) -> Result<(), String> {
        super::support::delete_secret(account)
    }
}

#[cfg(any(test, test))]
pub mod secret_store {
    use std::collections::HashMap;
    static SECRETS: parking_lot::Mutex<Option<HashMap<String, String>>> =
        parking_lot::Mutex::new(None);
    pub fn load(account: &str) -> Result<Option<String>, String> {
        Ok(SECRETS
            .lock()
            .as_ref()
            .and_then(|map| map.get(account).cloned()))
    }
    pub fn store(account: &str, value: &str) -> Result<(), String> {
        SECRETS
            .lock()
            .get_or_insert_with(HashMap::new)
            .insert(account.into(), value.into());
        Ok(())
    }
    pub fn delete(account: &str) -> Result<(), String> {
        if let Some(map) = SECRETS.lock().as_mut() {
            map.remove(account);
        }
        Ok(())
    }
    pub fn clear() {
        *SECRETS.lock() = None;
    }
}

fn load_secrets(engine: &str, id: &str) -> Result<Secrets, String> {
    match secret_store::load(&secret_account(engine, id))? {
        Some(raw) => {
            serde_json::from_str(&raw).map_err(|_| "A saved channel key couldn't be read.".into())
        }
        None => Ok(Secrets::new()),
    }
}

fn save_secrets(engine: &str, id: &str, secrets: &Secrets) -> Result<(), String> {
    let account = secret_account(engine, id);
    if secrets.is_empty() {
        return secret_store::delete(&account);
    }
    let raw = serde_json::to_string(secrets).map_err(|e| e.to_string())?;
    secret_store::store(&account, &raw)
}

fn with_secrets(engine: &str, id: &str, provider: &Value) -> Result<Value, String> {
    let mut provider = provider.clone();
    merge_secrets(&mut provider, &load_secrets(engine, id)?);
    Ok(provider)
}

pub fn ensure_engine_enabled(engine: &str) -> Result<(), String> {
    let config = read_config()?;
    let section = config
        .section(engine)
        .ok_or_else(|| format!("Unknown engine: {engine}"))?;
    if section.current.as_deref() == Some(DISABLED_PROVIDER_ID) {
        return Err(format!("{engine} is turned off in Settings"));
    }
    Ok(())
}

fn is_official_provider(id: &str) -> bool {
    id.is_empty() || id == LOCAL_PROVIDER_ID || id == LEGACY_LOCAL_CONFIG_TOML_ID
}

pub fn find_provider<'a>(
    section: &'a ProviderSection,
    id: &str,
) -> Result<Option<(&'a str, &'a Value)>, String> {
    if let Some((k, v)) = section.providers.get_key_value(id) {
        return Ok(Some((k.as_str(), v)));
    }
    let mut matches = section
        .providers
        .iter()
        .filter(|(k, _)| k.ends_with(&format!("_{id}")) || id.ends_with(&format!("_{k}")));
    let first = matches.next();
    if let Some((second, _)) = matches.next() {
        let first_key = first.map(|(k, _)| k.as_str()).unwrap_or("");
        return Err(format!(
            "Channel {id} is ambiguous: it matches {first_key} and {second}"
        ));
    }
    Ok(first.map(|(k, v)| (k.as_str(), v)))
}

pub fn resolve_provider(engine: &str, provider_id: Option<&str>) -> Result<Option<Value>, String> {
    let config = read_config()?;
    let section = config
        .section(engine)
        .ok_or_else(|| format!("Unknown engine: {engine}"))?;
    let explicit = provider_id.map(str::trim).filter(|s| !s.is_empty());
    let id = explicit.unwrap_or_else(|| section.current.as_deref().unwrap_or("").trim());
    if id == DISABLED_PROVIDER_ID {
        return Err(format!("{engine} is turned off in Settings"));
    }
    if is_official_provider(id) {
        return Ok(None);
    }
    if let Some((key, provider)) = find_provider(section, id)? {
        return with_secrets(engine, key, provider).map(Some);
    }
    if explicit.is_some() {
        return Err(format!("Channel {id} was not found for {engine}"));
    }
    eprintln!(
        "[engine channels] current channel {id} not found for {engine}; using the CLI's own config"
    );
    Ok(None)
}

#[cfg(any(test, test))]
pub fn resolve_provider_env(
    engine: &str,
    provider_id: Option<&str>,
) -> Result<HashMap<String, String>, String> {
    resolve_provider(engine, provider_id)?
        .map(|provider| super::provider_files::channel_env(engine, &provider))
        .unwrap_or_else(|| Ok(HashMap::new()))
}

pub fn channel_env(engine: &str) -> HashMap<String, String> {
    match channel_launch(engine, None, None) {
        Ok(launch) => launch.env,
        Err(error) => {
            eprintln!("[engine channels] {engine}: {error}");
            HashMap::new()
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct ChannelLaunch {
    pub env: HashMap<String, String>,
    pub args: Vec<String>,
    pub cleanup_files: Vec<std::path::PathBuf>,
    pub model: Option<String>,
}

pub fn channel_launch(
    engine: &str,
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<ChannelLaunch, String> {
    let Some(provider) = resolve_provider(engine, None)? else {
        return Ok(ChannelLaunch {
            model: model.map(str::to_string),
            ..Default::default()
        });
    };
    let mut launch = ChannelLaunch {
        env: super::provider_files::channel_env(engine, &provider)?,
        ..Default::default()
    };
    match engine {
        "claude" => {
            launch.model = claude_resolve_model(model, &provider, &launch.env);
            let path = claude_stage(
                &provider,
                &launch.env,
                launch.model.as_deref(),
                &support::app_home().join("claude-staging"),
            )?;
            launch.args = vec!["--settings".into(), path.to_string_lossy().into_owned()];
            launch.cleanup_files.push(path);
        }
        "codex" => {
            let mut extra = HashMap::new();
            launch.args = codex_channel_args(&provider, &launch.env, model, effort, &mut extra)?;
            launch.env.extend(extra);
            launch.model = model.map(str::to_string);
        }
        _ => launch.model = model.map(str::to_string),
    }
    Ok(launch)
}

const CLAUDE_ROUTING_KEYS: &[&str] = &[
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

fn claude_resolve_model(
    selected: Option<&str>,
    provider: &Value,
    env: &HashMap<String, String>,
) -> Option<String> {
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

const CLAUDE_PASSTHROUGH_SETTINGS_KEYS: &[&str] = &["model", "alwaysThinkingEnabled"];

fn claude_stage(
    provider: &Value,
    env: &HashMap<String, String>,
    model: Option<&str>,
    directory: &std::path::Path,
) -> Result<std::path::PathBuf, String> {
    let mut settings = Map::new();
    if let Some(source) = provider.get("settingsConfig").and_then(Value::as_object) {
        for &key in CLAUDE_PASSTHROUGH_SETTINGS_KEYS {
            if let Some(value) = source.get(key) {
                settings.insert(key.to_string(), value.clone());
            }
        }
    }
    let mut overlay: Map<String, Value> = CLAUDE_ROUTING_KEYS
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
    let content = serde_json::to_string(&settings)
        .map_err(|_| "Couldn't write the Claude Code channel settings")?;
    let path = directory.join(format!("channel-{}.json", uuid::Uuid::new_v4()));
    support::atomic_write(&path, &content)?;
    Ok(path)
}

fn codex_channel_args(
    provider: &Value,
    channel_env: &HashMap<String, String>,
    model: Option<&str>,
    effort: Option<&str>,
    env: &mut HashMap<String, String>,
) -> Result<Vec<String>, String> {
    use toml::Value as Toml;
    let text = provider
        .pointer("/settingsConfig/config")
        .and_then(Value::as_str)
        .unwrap_or("");
    let mut config: toml::Table = toml::from_str(text)
        .map_err(|_| "This Codex channel's config.toml isn't valid".to_string())?;
    let api_key = channel_env.get("OPENAI_API_KEY");
    let base_url = channel_env.get("OPENAI_BASE_URL");
    if text.trim().is_empty() {
        if let Some(model) = provider
            .get("model")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            config.insert("model".into(), Toml::String(model.into()));
        }
    }
    if !config.contains_key("model_provider") && (base_url.is_some() || api_key.is_some()) {
        config.insert("model_provider".into(), Toml::String("misty".into()));
        let table = toml::Table::from_iter([
            ("name".into(), Toml::String("Misty channel".into())),
            (
                "base_url".into(),
                Toml::String(
                    base_url
                        .cloned()
                        .unwrap_or_else(|| "https://api.openai.com/v1".into()),
                ),
            ),
            ("wire_api".into(), Toml::String("responses".into())),
        ]);
        config.insert(
            "model_providers".into(),
            Toml::Table(toml::Table::from_iter([(
                "misty".into(),
                Toml::Table(table),
            )])),
        );
    }
    if let Some(key) = api_key {
        let selected = config
            .get("model_provider")
            .and_then(Toml::as_str)
            .unwrap_or("openai")
            .to_string();
        let providers = config
            .entry("model_providers")
            .or_insert_with(|| Toml::Table(Default::default()))
            .as_table_mut()
            .ok_or("Codex channel model_providers must be a table")?;
        let table = providers
            .entry(selected.clone())
            .or_insert_with(|| Toml::Table(Default::default()))
            .as_table_mut()
            .ok_or("Codex channel provider must be a table")?;
        table
            .entry("name")
            .or_insert_with(|| Toml::String(selected));
        table.insert("env_key".into(), Toml::String("MISTY_CODEX_API_KEY".into()));
        table.insert("requires_openai_auth".into(), Toml::Boolean(false));
        table.remove("experimental_bearer_token");
        env.insert("MISTY_CODEX_API_KEY".into(), key.clone());
    }
    if let Some(providers) = config
        .get_mut("model_providers")
        .and_then(Toml::as_table_mut)
    {
        for (provider_index, (_, table)) in providers.iter_mut().enumerate() {
            let table = table
                .as_table_mut()
                .ok_or("Codex channel provider must be a table")?;
            if let Some(token) = table.remove("experimental_bearer_token") {
                let token = token
                    .as_str()
                    .ok_or("Codex channel bearer token must be a string")?;
                let key = format!("MISTY_CODEX_BEARER_{provider_index}");
                env.insert(key.clone(), token.to_string());
                table.insert("env_key".into(), Toml::String(key));
                table.insert("requires_openai_auth".into(), Toml::Boolean(false));
            }
            if let Some(headers) = table.remove("http_headers") {
                let headers = headers
                    .as_table()
                    .ok_or("Codex channel headers must be a table")?;
                let env_headers = table
                    .entry("env_http_headers")
                    .or_insert_with(|| Toml::Table(Default::default()))
                    .as_table_mut()
                    .ok_or("Codex channel env headers must be a table")?;
                for (header_index, (header, value)) in headers.iter().enumerate() {
                    let value = value
                        .as_str()
                        .ok_or("Codex channel header must be a string")?;
                    let key = env_headers
                        .entry(header.clone())
                        .or_insert_with(|| {
                            Toml::String(format!(
                                "MISTY_CODEX_HEADER_{provider_index}_{header_index}"
                            ))
                        })
                        .as_str()
                        .ok_or("Codex channel header variable must be a string")?;
                    if !channel_env.contains_key(key) && std::env::var_os(key).is_none() {
                        env.insert(key.to_string(), value.to_string());
                    }
                }
            }
        }
    }
    let mut args = Vec::new();
    for key in [
        "model",
        "model_provider",
        "model_reasoning_effort",
        "model_context_window",
        "model_auto_compact_token_limit",
        "preferred_auth_method",
        "model_providers",
    ] {
        if (key == "model" && model.is_some())
            || (key == "model_reasoning_effort" && effort.is_some())
        {
            continue;
        }
        if let Some(value) = config.get(key) {
            args.push("-c".into());
            args.push(format!("{key}={value}"));
        }
    }
    Ok(args)
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ChannelView {
    pub id: String,
    pub config: Value,
    pub has_key: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EngineChannels {
    pub engine: String,
    pub channels: Vec<ChannelView>,
    pub current: Option<String>,
    pub enabled: bool,
}

pub fn channels_view() -> Result<Vec<EngineChannels>, String> {
    let config = read_config()?;
    ENGINES
        .iter()
        .map(|engine| {
            let section = config.section(engine).expect("known engine");
            let channels = section
                .ordered_ids()
                .into_iter()
                .map(|id| {
                    let has_key = !load_secrets(engine, &id)?.is_empty();
                    Ok(ChannelView {
                        config: section.providers.get(&id).cloned().unwrap_or(Value::Null),
                        id,
                        has_key,
                    })
                })
                .collect::<Result<_, String>>()?;
            Ok(EngineChannels {
                engine: engine.to_string(),
                channels,
                current: section.current.clone(),
                enabled: section.current.as_deref() != Some(DISABLED_PROVIDER_ID),
            })
        })
        .collect()
}

pub fn mutate_section_unlocked(
    engine: &str,
    mutate: impl FnOnce(&mut ProviderSection) -> Result<(), String>,
) -> Result<(), String> {
    let mut config = read_config()?;
    let section = config
        .section_mut(engine)
        .ok_or_else(|| format!("Unknown engine: {engine}"))?;
    mutate(section)?;
    write_config(&config)
}

fn mutate_section(
    engine: &str,
    mutate: impl FnOnce(&mut ProviderSection) -> Result<(), String>,
) -> Result<(), String> {
    let _guard = lock();
    mutate_section_unlocked(engine, mutate)
}

pub fn upsert_provider_unlocked(engine: &str, id: &str, mut json: Value) -> Result<(), String> {
    if id.trim().is_empty() || id == LOCAL_PROVIDER_ID || id == DISABLED_PROVIDER_ID {
        return Err("That channel id can't be used.".into());
    }
    let incoming = split_secrets(&mut json);
    let clear = json
        .as_object_mut()
        .and_then(|map| map.remove("clearKey"))
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    let mut secrets = if clear {
        Secrets::new()
    } else {
        load_secrets(engine, id)?
    };
    secrets.extend(incoming);
    mutate_section_unlocked(engine, |section| {
        section.insert(id.to_string(), json);
        Ok(())
    })?;
    save_secrets(engine, id, &secrets)
}

pub fn upsert_provider(engine: &str, id: &str, json: Value) -> Result<(), String> {
    let _guard = lock();
    upsert_provider_unlocked(engine, id, json)
}

pub fn delete_provider_unlocked(engine: &str, id: &str) -> Result<(), String> {
    mutate_section_unlocked(engine, |section| {
        section.remove(id);
        if section.current.as_deref() == Some(id) {
            section.current = None;
        }
        Ok(())
    })?;
    save_secrets(engine, id, &Secrets::new())
}

pub fn delete_provider(engine: &str, id: &str) -> Result<(), String> {
    let _guard = lock();
    delete_provider_unlocked(engine, id)
}

pub fn set_engine_enabled(engine: &str, enabled: bool) -> Result<(), String> {
    mutate_section(engine, |section| {
        if enabled {
            if section.current.as_deref() == Some(DISABLED_PROVIDER_ID) {
                let restore = section
                    .disabled_from
                    .take()
                    .filter(|id| id != DISABLED_PROVIDER_ID && section.providers.contains_key(id));
                section.current = Some(restore.unwrap_or_else(|| LOCAL_PROVIDER_ID.to_string()));
            }
        } else if section.current.as_deref() != Some(DISABLED_PROVIDER_ID) {
            section.disabled_from = section.current.clone();
            section.current = Some(DISABLED_PROVIDER_ID.to_string());
        }
        Ok(())
    })
}

pub fn set_current_provider(engine: &str, id: &str) -> Result<(), String> {
    mutate_section(engine, |section| {
        if id != LOCAL_PROVIDER_ID
            && id != DISABLED_PROVIDER_ID
            && id != LEGACY_LOCAL_CONFIG_TOML_ID
        {
            if let Some((matched_key, _)) = find_provider(section, id)? {
                section.current = Some(matched_key.to_string());
                return Ok(());
            }
            return Err(format!("Channel {id} was not found for {engine}"));
        }
        section.current = Some(id.to_string());
        Ok(())
    })
}

pub fn reorder_providers(engine: &str, ids: Vec<String>) -> Result<(), String> {
    mutate_section(engine, |section| {
        let mut order: Vec<String> = ids
            .into_iter()
            .filter(|id| section.providers.contains_key(id))
            .collect();
        for id in section.ordered_ids() {
            if !order.contains(&id) {
                order.push(id);
            }
        }
        section.order = order;
        Ok(())
    })
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn engine_channels_list() -> Result<Vec<EngineChannels>, String> {
    blocking(channels_view).await
}

#[tauri::command]
pub async fn engine_channels_upsert(engine: String, id: String, json: Value) -> Result<(), String> {
    blocking(move || upsert_provider(&checked_engine(&engine)?, &id, json)).await
}

#[tauri::command]
pub async fn engine_channels_delete(engine: String, id: String) -> Result<(), String> {
    blocking(move || delete_provider(&checked_engine(&engine)?, &id)).await
}

#[tauri::command]
pub async fn engine_channels_set_enabled(engine: String, enabled: bool) -> Result<(), String> {
    blocking(move || set_engine_enabled(&checked_engine(&engine)?, enabled)).await
}

#[tauri::command]
pub async fn engine_channels_set_current(engine: String, id: String) -> Result<(), String> {
    blocking(move || set_current_provider(&checked_engine(&engine)?, &id)).await
}

#[tauri::command]
pub async fn engine_channels_reorder(engine: String, ids: Vec<String>) -> Result<(), String> {
    blocking(move || reorder_providers(&checked_engine(&engine)?, ids)).await
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EngineProfileInput {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub config_dir: Option<String>,
    #[serde(default)]
    pub api_key_ref: Option<String>,
    #[serde(default)]
    pub endpoint_url: Option<String>,
    #[serde(default)]
    pub custom_model: Option<String>,
    #[serde(default)]
    pub clear_key: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EngineProfileView {
    pub id: String,
    pub label: String,
    pub config_dir: Option<String>,
    pub api_key_ref: Option<String>,
    pub endpoint_url: Option<String>,
    pub custom_model: Option<String>,
    pub has_key: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EngineProfilesView {
    pub engine: String,
    pub active_id: String,
    pub profiles: Vec<EngineProfileView>,
}

fn non_empty_opt(val: Option<&str>) -> Option<String> {
    val.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

pub fn profiles_view(engine_filter: Option<&str>) -> Result<Vec<EngineProfilesView>, String> {
    let config = read_config()?;
    let target_engines: Vec<&str> = match engine_filter {
        Some(e) => {
            let checked = checked_engine(e)?;
            ENGINES
                .iter()
                .copied()
                .filter(|known| *known == checked)
                .collect()
        }
        None => ENGINES.to_vec(),
    };
    target_engines
        .into_iter()
        .map(|engine| {
            let section = config.section(engine).expect("known engine");
            let mut profiles = Vec::new();
            for id in section.ordered_ids() {
                let Some(val) = section.providers.get(&id) else {
                    continue;
                };
                let is_profile = val.get("kind").and_then(Value::as_str) == Some("profile")
                    || val.get("label").is_some()
                    || val.get("configDir").is_some();
                if !is_profile {
                    continue;
                }
                let has_key = !load_secrets(engine, &id)?.is_empty();
                profiles.push(EngineProfileView {
                    id,
                    label: non_empty_opt(val.get("label").and_then(Value::as_str))
                        .or_else(|| non_empty_opt(val.get("name").and_then(Value::as_str)))
                        .unwrap_or_else(|| "Profile".into()),
                    config_dir: non_empty_opt(val.get("configDir").and_then(Value::as_str)),
                    api_key_ref: non_empty_opt(val.get("apiKeyRef").and_then(Value::as_str)),
                    endpoint_url: non_empty_opt(val.get("endpointUrl").and_then(Value::as_str))
                        .or_else(|| non_empty_opt(val.get("baseUrl").and_then(Value::as_str))),
                    custom_model: non_empty_opt(val.get("customModel").and_then(Value::as_str))
                        .or_else(|| non_empty_opt(val.get("model").and_then(Value::as_str))),
                    has_key,
                });
            }
            let active_id = match section.current.as_deref() {
                Some(id) if !is_official_provider(id) && id != DISABLED_PROVIDER_ID => {
                    id.to_string()
                }
                _ => "default".to_string(),
            };
            Ok(EngineProfilesView {
                engine: engine.to_string(),
                active_id,
                profiles,
            })
        })
        .collect()
}

pub fn upsert_profile(engine: &str, profile: EngineProfileInput) -> Result<(), String> {
    let checked = checked_engine(engine)?;
    let id = profile.id.trim();
    if id.is_empty() || id == "default" {
        return Err("Profile id must be non-empty and not 'default'.".into());
    }
    let mut obj = Map::new();
    obj.insert("kind".into(), Value::String("profile".into()));
    obj.insert("name".into(), Value::String(profile.label.trim().to_owned()));
    obj.insert(
        "label".into(),
        Value::String(profile.label.trim().to_owned()),
    );
    if let Some(dir) = non_empty_opt(profile.config_dir.as_deref()) {
        obj.insert("configDir".into(), Value::String(dir));
    }
    if let Some(url) = non_empty_opt(profile.endpoint_url.as_deref()) {
        obj.insert("endpointUrl".into(), Value::String(url.clone()));
        obj.insert("baseUrl".into(), Value::String(url));
    }
    if let Some(model) = non_empty_opt(profile.custom_model.as_deref()) {
        obj.insert("customModel".into(), Value::String(model.clone()));
        obj.insert("model".into(), Value::String(model));
    }
    if let Some(key_ref) = non_empty_opt(profile.api_key_ref.as_deref()) {
        if key_ref.contains("op://") {
            // 1Password secret references are non-secret pointers resolved at launch time.
            obj.insert("apiKeyRef".into(), Value::String(key_ref));
        } else {
            // Raw API keys are stripped by split_secrets and sealed in the OS keychain.
            obj.insert("apiKey".into(), Value::String(key_ref));
        }
    }
    if profile.clear_key {
        obj.insert("clearKey".into(), Value::Bool(true));
    }
    upsert_provider(&checked, id, Value::Object(obj))
}

pub fn delete_profile(engine: &str, profile_id: &str) -> Result<(), String> {
    let checked = checked_engine(engine)?;
    if profile_id.trim() == "default" {
        return Err("Cannot delete the default profile.".into());
    }
    delete_provider(&checked, profile_id.trim())
}

pub fn set_active_profile(engine: &str, profile_id: &str) -> Result<(), String> {
    let checked = checked_engine(engine)?;
    let id = profile_id.trim();
    if id.is_empty() || id == "default" {
        set_current_provider(&checked, LOCAL_PROVIDER_ID)
    } else {
        set_current_provider(&checked, id)
    }
}

#[tauri::command]
pub async fn engine_profiles_list(
    engine: Option<String>,
) -> Result<Vec<EngineProfilesView>, String> {
    blocking(move || profiles_view(engine.as_deref())).await
}

#[tauri::command]
pub async fn engine_profiles_upsert(
    engine: String,
    profile: EngineProfileInput,
) -> Result<(), String> {
    blocking(move || upsert_profile(&engine, profile)).await
}

#[tauri::command]
pub async fn engine_profiles_delete(engine: String, profile_id: String) -> Result<(), String> {
    blocking(move || delete_profile(&engine, &profile_id)).await
}

#[tauri::command]
pub async fn engine_profiles_set_active(engine: String, profile_id: String) -> Result<(), String> {
    blocking(move || set_active_profile(&engine, &profile_id)).await
}

pub fn probe_config(
    engine: &str,
    id: &str,
) -> Result<super::provider_files::SafeProviderProbeConfig, String> {
    let config = read_config()?;
    let section = config
        .section(engine)
        .ok_or_else(|| format!("Unknown engine: {engine}"))?;
    let (key, provider) = find_provider(section, id)?
        .ok_or_else(|| format!("Channel {id} was not found for {engine}"))?;
    let provider = with_secrets(engine, key, provider)?;
    Ok(super::provider_files::safe_provider_probe_config(
        engine, &provider,
    ))
}

#[cfg(test)]
#[path = "channels_tests.rs"]
mod tests;
