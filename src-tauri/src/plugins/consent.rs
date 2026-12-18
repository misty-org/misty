use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri::Webview;

use super::protocol;
use crate::project::person_window;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsentGrant {
    pub hash: String,
    pub execution_profile: String,
    pub worker_runtime: Option<String>,
    pub elevated_trust: bool,
    pub granted_at: i64,
    #[serde(default)]
    pub capabilities: Vec<Value>,
}

static CONSENTS: LazyLock<Mutex<HashMap<String, ConsentGrant>>> =
    LazyLock::new(|| Mutex::new(load_store(&default_store_path())));

fn consents() -> MutexGuard<'static, HashMap<String, ConsentGrant>> {
    CONSENTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn default_store_path() -> PathBuf {
    storage::keychain::data_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("plugin_consents.json")
}

fn load_store(path: &PathBuf) -> HashMap<String, ConsentGrant> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_store(path: &PathBuf, map: &HashMap<String, ConsentGrant>) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(map) {
        let _ = std::fs::write(path, bytes);
    }
}

fn canonicalize_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<String, Value> = map
                .iter()
                .map(|(k, v)| (k.clone(), canonicalize_value(v)))
                .collect();
            let mut out = serde_json::Map::new();
            for (k, v) in sorted {
                out.insert(k, v);
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(canonicalize_value).collect()),
        other => other.clone(),
    }
}

pub fn canonical_consent_hash(
    execution_profile: &str,
    worker_runtime: Option<&str>,
    capabilities: &[Value],
) -> String {
    let mut caps: Vec<String> = capabilities
        .iter()
        .map(|v| canonicalize_value(v).to_string())
        .collect();
    caps.sort();
    caps.dedup();
    let payload = json!([
        execution_profile.trim(),
        worker_runtime.unwrap_or("").trim(),
        caps
    ])
    .to_string();
    let digest = Sha256::digest(payload.as_bytes());
    hex::encode(digest)
}

pub fn is_elevated_trust(execution_profile: &str, worker_runtime: Option<&str>) -> bool {
    matches!(
        worker_runtime.map(str::trim),
        Some("node" | "nodejs" | "bun" | "native" | "herdr-native")
    ) || (execution_profile == "trusted-worker"
        && !matches!(worker_runtime.map(str::trim), Some("wasm" | "js-wasm")))
}

pub fn check_in_map(
    map: &HashMap<String, ConsentGrant>,
    install_id: &str,
    execution_profile: &str,
    worker_runtime: Option<&str>,
    capabilities: &[Value],
) -> (bool, bool, bool, String) {
    let hash = canonical_consent_hash(execution_profile, worker_runtime, capabilities);
    let elevated = is_elevated_trust(execution_profile, worker_runtime);
    match map.get(install_id) {
        Some(existing) if existing.hash == hash => (true, false, elevated, hash),
        Some(_) => (false, true, elevated, hash),
        None => (false, true, elevated, hash),
    }
}

pub fn has_grant_in_map(map: &HashMap<String, ConsentGrant>, install_id: &str) -> bool {
    map.contains_key(install_id)
}

pub fn has_capability_in_map(
    map: &HashMap<String, ConsentGrant>,
    install_id: &str,
    capability: &str,
) -> bool {
    let Some(grant) = map.get(install_id) else {
        return false;
    };
    grant.capabilities.iter().any(|cap| match cap {
        Value::String(kind) => kind == capability,
        Value::Object(obj) => obj
            .get("kind")
            .and_then(Value::as_str)
            .is_some_and(|kind| kind == capability),
        _ => false,
    })
}

pub fn has_grant(install_id: &str) -> bool {
    let Some(id) = protocol::sanitize_install_id(install_id) else {
        return false;
    };
    let map = consents();
    has_grant_in_map(&map, &id)
}

pub fn has_capability(install_id: &str, capability: &str) -> bool {
    let Some(id) = protocol::sanitize_install_id(install_id) else {
        return false;
    };
    let map = consents();
    has_capability_in_map(&map, &id, capability)
}

#[tauri::command]
pub fn ext_consent_check(
    webview: Webview,
    install_id: String,
    execution_profile: String,
    worker_runtime: Option<String>,
    capabilities: Vec<Value>,
) -> Result<Value, String> {
    person_window(&webview)?;
    let id = protocol::sanitize_install_id(&install_id)
        .ok_or_else(|| "Invalid plugin install identifier.".to_owned())?;
    let map = consents();
    let (granted, requires_reconsent, elevated_trust, hash) = check_in_map(
        &map,
        &id,
        &execution_profile,
        worker_runtime.as_deref(),
        &capabilities,
    );
    Ok(json!({
        "granted": granted,
        "requiresReconsent": requires_reconsent,
        "elevatedTrust": elevated_trust,
        "hash": hash,
    }))
}

#[tauri::command]
pub fn ext_consent_grant(
    webview: Webview,
    install_id: String,
    execution_profile: String,
    worker_runtime: Option<String>,
    capabilities: Vec<Value>,
) -> Result<Value, String> {
    person_window(&webview)?;
    let id = protocol::sanitize_install_id(&install_id)
        .ok_or_else(|| "Invalid plugin install identifier.".to_owned())?;
    let hash = canonical_consent_hash(&execution_profile, worker_runtime.as_deref(), &capabilities);
    let elevated_trust = is_elevated_trust(&execution_profile, worker_runtime.as_deref());
    let grant = ConsentGrant {
        hash: hash.clone(),
        execution_profile,
        worker_runtime,
        elevated_trust,
        granted_at: chrono::Utc::now().timestamp(),
        capabilities,
    };
    let mut map = consents();
    map.insert(id, grant);
    save_store(&default_store_path(), &map);
    Ok(json!({
        "granted": true,
        "elevatedTrust": elevated_trust,
        "hash": hash,
    }))
}

#[tauri::command]
pub fn ext_consent_revoke(webview: Webview, install_id: String) -> Result<(), String> {
    person_window(&webview)?;
    let id = protocol::sanitize_install_id(&install_id)
        .ok_or_else(|| "Invalid plugin install identifier.".to_owned())?;
    let mut map = consents();
    map.remove(&id);
    save_store(&default_store_path(), &map);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consent_hash_is_stable_across_reordering_and_detects_escalation() {
        let caps_a = vec![
            json!({"kind": "workspace:read"}),
            json!({"kind": "secrets:own"}),
        ];
        let caps_b = vec![
            json!({"kind": "secrets:own"}),
            json!({"kind": "workspace:read"}),
            json!({"kind": "workspace:read"}),
        ];
        let h1 = canonical_consent_hash("worker", Some("wasm"), &caps_a);
        let h2 = canonical_consent_hash("worker", Some("wasm"), &caps_b);
        assert_eq!(h1, h2);

        let mut map = HashMap::new();
        map.insert(
            "acme-ext".into(),
            ConsentGrant {
                hash: h1,
                execution_profile: "worker".into(),
                worker_runtime: Some("wasm".into()),
                elevated_trust: false,
                granted_at: 0,
                capabilities: caps_a.clone(),
            },
        );

        assert!(has_grant_in_map(&map, "acme-ext"));
        assert!(!has_grant_in_map(&map, "other-ext"));
        assert!(has_capability_in_map(&map, "acme-ext", "workspace:read"));
        assert!(has_capability_in_map(&map, "acme-ext", "secrets:own"));
        assert!(!has_capability_in_map(&map, "acme-ext", "terminal:send"));
        assert!(!has_capability_in_map(&map, "other-ext", "workspace:read"));

        let (granted, reconsent, elevated, _) =
            check_in_map(&map, "acme-ext", "worker", Some("wasm"), &caps_b);
        assert!(granted);
        assert!(!reconsent);
        assert!(!elevated);

        // Capability escalation forces fresh approval
        let escalated = vec![
            json!({"kind": "workspace:read"}),
            json!({"kind": "secrets:own"}),
            json!({"kind": "terminal:send"}),
        ];
        let (granted2, reconsent2, _, _) =
            check_in_map(&map, "acme-ext", "worker", Some("wasm"), &escalated);
        assert!(!granted2);
        assert!(reconsent2);

        assert!(is_elevated_trust("worker", Some("node")));
        assert!(is_elevated_trust("worker", Some("native")));
        assert!(!is_elevated_trust("worker", Some("wasm")));
        assert!(!is_elevated_trust("trusted-worker", Some("js-wasm")));
        assert!(is_elevated_trust("trusted-worker", None));
    }
}
