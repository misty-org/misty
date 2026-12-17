// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// See NOTICE.
//! Engine profiles share the provider store and its secret handling.
use super::*;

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
