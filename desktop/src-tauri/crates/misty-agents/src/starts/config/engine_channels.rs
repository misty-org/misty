use serde_json::Value;
use std::collections::HashMap;

pub fn env_for(engine: &str) -> HashMap<String, String> {
    let _ = engine;
    crate::starts::config::proxy::proxy_env()
}

pub fn channel_for_id(engine: &str, provider_id: Option<&str>) -> Option<Value> {
    match crate::starts::config::channels::resolve_provider(engine, provider_id) {
        Ok(provider) => provider,
        Err(error) => {
            eprintln!("[engine channels] {engine}: {error}");
            None
        }
    }
}

pub fn ensure_enabled(engine: &str) -> Result<(), String> {
    crate::starts::config::channels::ensure_engine_enabled(engine)
}
