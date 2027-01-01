//! Resolve provider-scoped environment variables for GUI-launched Codex.
//!
//! Finder/Dock launches do not necessarily inherit the user's interactive
//! shell environment. Codex providers name their credential variable through
//! `model_providers.*.env_key`; resolve only those validated names and inject
//! missing values into the Codex child process.

use super::shell_env::{
    env_has_non_empty_value, is_valid_env_name, login_probe, resolve_from_shell,
};
use std::collections::{BTreeSet, HashMap};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use tokio::process::Command;

pub async fn apply(command: &mut Command) {
    let contents = read_codex_config().await;
    let mut keys = collect_env_keys(&contents);
    let args: Vec<_> = command.as_std().get_args().collect();
    for pair in args.windows(2) {
        if pair[0] == "-c" {
            keys.extend(collect_env_keys(&pair[1].to_string_lossy()));
        }
    }
    let missing: Vec<String> = keys
        .into_iter()
        .filter(|key| !env_has_non_empty_value(command, key))
        .collect();
    if missing.is_empty() {
        return;
    }
    let mut known = HashMap::new();
    let mut unknown = Vec::new();
    {
        let mut cache = CACHE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cache.retain(|_, (at, _)| at.elapsed() < CACHE_TTL);
        for key in missing {
            match cache.get(&key) {
                Some((_, value)) => {
                    known.insert(key, value.clone());
                }
                None => unknown.push(key),
            }
        }
    }
    if !unknown.is_empty() {
        let Some(probe) = login_probe() else {
            return;
        };
        if let Some(resolved) = resolve_from_shell(&probe, &unknown).await {
            let now = Instant::now();
            let mut cache = CACHE
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for key in unknown {
                let value = resolved.get(&key).cloned();
                cache.insert(key.clone(), (now, value.clone()));
                known.insert(key, value);
            }
        }
    }
    for (key, value) in known {
        if let Some(value) = value {
            command.env(key, value);
        }
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "reads Codex's own config in place, which may sit outside the engine folders the gate grants"
)]
pub async fn read_codex_config() -> String {
    let config_path = crate::starts::codex_home().join("config.toml");
    tokio::fs::read_to_string(config_path)
        .await
        .unwrap_or_default()
}

pub const CACHE_TTL: Duration = super::registry::WARM_IDLE;

pub type ResolvedEnv = HashMap<String, (Instant, Option<String>)>;

pub static CACHE: LazyLock<Mutex<ResolvedEnv>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn collect_env_keys(contents: &str) -> BTreeSet<String> {
    let Ok(value) = toml::from_str::<toml::Value>(contents) else {
        return BTreeSet::new();
    };
    value
        .get("model_providers")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flat_map(|providers| providers.values())
        .filter_map(|provider| provider.get("env_key"))
        .filter_map(toml::Value::as_str)
        .map(str::trim)
        .filter(|key| is_valid_env_name(key))
        .map(ToOwned::to_owned)
        .collect()
}

#[cfg(test)]
#[path = "codex_provider_env_tests.rs"]
mod tests;
