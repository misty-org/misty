// Provider channels: a third-party API (GLM, Kimi, DeepSeek, OpenRouter and the like) an engine CLI
// is started against instead of its own sign-in. Each engine has its channels, the one in use
// (`current`), and the official config of the CLI itself.
//
// The channel list is this computer's data in `misty.db` and never syncs. A channel's key, and any
// other secret in it (a token in its environment, a Codex bearer token or header), is kept apart in
// the credential store, sealed under the master key in the OS keychain. Windows only see whether a
// channel has a key; the key goes only into the CLI's environment, for its provider.

pub(crate) use misty_agents::starts::config::channels::*;
use serde::Serialize;
use serde_json::{Map, Value};

use super::support;

pub fn checked_engine(engine: &str) -> Result<String, String> {
    let trimmed = engine.trim();
    if ENGINES.contains(&trimmed) {
        Ok(trimmed.to_string())
    } else {
        Err(format!("Unknown engine: {engine}"))
    }
}

static CONFIG_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

pub fn lock() -> parking_lot::MutexGuard<'static, ()> {
    CONFIG_LOCK.lock()
}

fn write_config(config: &CliConfig) -> Result<(), String> {
    support::save_value(STORE_KEY, config)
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

fn save_secrets(engine: &str, id: &str, secrets: &Secrets) -> Result<(), String> {
    let account = secret_account(engine, id);
    if secrets.is_empty() {
        return super::support::delete_secret(&account);
    }
    let raw = serde_json::to_string(secrets).map_err(|e| e.to_string())?;
    super::support::store_secret(&account, &raw)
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
        if id != LOCAL_PROVIDER_ID && id != DISABLED_PROVIDER_ID {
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
