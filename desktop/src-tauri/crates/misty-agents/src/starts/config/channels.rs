use super::support;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub const LOCAL_PROVIDER_ID: &str = "__local_settings_json__";

pub const DISABLED_PROVIDER_ID: &str = "__disabled__";

pub const ENGINES: [&str; 38] = [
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
    "amp",
    "reasonix",
    "openrouter",
    "huggingface",
];

pub const STORE_KEY: &str = "channels";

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

pub fn read_config() -> Result<CliConfig, String> {
    Ok(support::load_value::<CliConfig>(STORE_KEY)?.unwrap_or_default())
}

pub type Secrets = BTreeMap<String, String>;

pub fn secret_account(engine: &str, id: &str) -> String {
    format!("{engine}/{id}")
}

pub fn merge_secrets(provider: &mut Value, secrets: &Secrets) {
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

pub fn load_secrets(engine: &str, id: &str) -> Result<Secrets, String> {
    match super::support::load_secret(&secret_account(engine, id))? {
        Some(raw) => {
            serde_json::from_str(&raw).map_err(|_| "A saved channel key couldn't be read.".into())
        }
        None => Ok(Secrets::new()),
    }
}

pub fn with_secrets(engine: &str, id: &str, provider: &Value) -> Result<Value, String> {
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
        return Err(format!("{engine} is turned off in Hub"));
    }
    Ok(())
}

pub fn is_official_provider(id: &str) -> bool {
    id.is_empty() || id == LOCAL_PROVIDER_ID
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

pub fn ensure_gemini_channel(current: Option<&str>, requested: Option<&str>) -> Result<(), String> {
    if [current, requested]
        .into_iter()
        .flatten()
        .all(is_official_provider)
    {
        return Ok(());
    }
    Err("Enable Gemini CLI and use its own sign-in in Hub, under Agents.".into())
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
        return Err(format!("{engine} is turned off in Hub"));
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
