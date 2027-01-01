use super::{alias_table_catalog, promote_default, AliasFields, EngineModel};

#[allow(
    clippy::disallowed_methods,
    reason = "reads Grok's own config in place, which GROK_HOME may move outside the engine folders the gate grants"
)]
pub fn grok_local_models() -> Vec<EngineModel> {
    let home = crate::starts::engine_home(Some("GROK_HOME"), ".grok");
    let Ok(content) = std::fs::read_to_string(home.join("config.toml")) else {
        return Vec::new();
    };
    parse_grok_config_models(&content)
}

pub fn parse_grok_config_models(content: &str) -> Vec<EngineModel> {
    const FIELDS: AliasFields = AliasFields {
        name_keys: &["name"],
        context_keys: &["context_window"],
        provider_key: None,
    };
    let Ok(root) = toml::from_str::<toml::Value>(content) else {
        return Vec::new();
    };
    let current = root
        .get("models")
        .and_then(|v| v.get("default"))
        .and_then(toml::Value::as_str)
        .or_else(|| root.get("model").and_then(toml::Value::as_str))
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    let mut models = alias_table_catalog(&root, "model", "grok", &FIELDS);
    if models.is_empty() {
        return current
            .into_iter()
            .map(|id| EngineModel {
                id,
                name: None,
                description: None,
                provider: "grok".to_string(),
                context_window: None,
            })
            .collect();
    }
    promote_default(&mut models, current.as_deref());
    models
}

#[cfg(test)]
#[path = "grok_tests.rs"]
mod tests;
