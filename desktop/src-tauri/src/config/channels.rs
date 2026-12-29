// Provider channels: a third-party API (GLM, Kimi, DeepSeek, OpenRouter and the like) an engine CLI
// is started against instead of its own sign-in. Each engine has its channels, the one in use
// (`current`), and the official config of the CLI itself.
//
// The channel list is this computer's data in `misty.db` and never syncs. A channel's key, and any
// other secret in it (a token in its environment, a Codex bearer token or header), is kept apart in
// the credential store, sealed under the master key in the OS keychain. Windows only see whether a
// channel has a key; the key goes only into the CLI's environment, for its provider.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

use super::support;

pub const LOCAL_PROVIDER_ID: &str = "__local_settings_json__";
pub const LEGACY_LOCAL_CONFIG_TOML_ID: &str = "__local_config_toml__";
pub const DISABLED_PROVIDER_ID: &str = "__disabled__";

pub const ENGINES: [&str; 34] = [
    "claude",
    "codex",
    "grok",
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

#[cfg(not(test))]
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

#[cfg(test)]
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

fn ensure_gemini_channel(current: Option<&str>, requested: Option<&str>) -> Result<(), String> {
    if [current, requested]
        .into_iter()
        .flatten()
        .all(is_official_provider)
    {
        return Ok(());
    }
    Err("Enable Gemini CLI and use its own sign-in in Settings.".into())
}

pub fn resolve_provider(engine: &str, provider_id: Option<&str>) -> Result<Option<Value>, String> {
    let config = read_config()?;
    let section = config
        .section(engine)
        .ok_or_else(|| format!("Unknown engine: {engine}"))?;
    let explicit = provider_id.map(str::trim).filter(|s| !s.is_empty());
    let id = explicit.unwrap_or_else(|| section.current.as_deref().unwrap_or("").trim());
    if engine == "gemini" {
        ensure_gemini_channel(section.current.as_deref(), explicit)?;
    }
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
    if engine.trim() == "gemini" {
        return Err("Gemini CLI uses its own local sign-in.".into());
    }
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
    if engine.trim() == "gemini" && id != DISABLED_PROVIDER_ID {
        ensure_gemini_channel(None, Some(id))?;
    }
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
