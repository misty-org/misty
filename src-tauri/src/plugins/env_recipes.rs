use std::collections::HashMap;
use std::path::PathBuf;

use std::sync::{LazyLock, Mutex, MutexGuard};


use serde_json::{json, Value};
use sha2::Digest;
use tauri::Webview;

use super::protocol;
use crate::project::person_window;

static RECIPE_APPROVALS: LazyLock<Mutex<HashMap<String, String>>> =
    LazyLock::new(|| Mutex::new(load_approvals(&default_approvals_path())));

fn approvals() -> MutexGuard<'static, HashMap<String, String>> {
    RECIPE_APPROVALS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn default_approvals_path() -> PathBuf {
    storage::keychain::data_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("plugin_env_recipe_approvals.json")
}

fn load_approvals(path: &PathBuf) -> HashMap<String, String> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_approvals(path: &PathBuf, map: &HashMap<String, String>) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(map) {
        let _ = std::fs::write(path, bytes);
    }
}

pub fn valid_recipe_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    (1..=64).contains(&bytes.len())
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes.iter().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(*b, b'.' | b'_' | b'-')
        })
}

#[tauri::command]
pub fn ext_env_recipe_approve(
    webview: Webview,
    install_id: String,
    recipe_id: String,
    content_hash: String,
) -> Result<Value, String> {
    person_window(&webview)?;
    let id = protocol::sanitize_install_id(&install_id)
        .ok_or_else(|| "Invalid plugin install identifier.".to_owned())?;
    if !valid_recipe_id(&recipe_id) {
        return Err("Invalid environment recipe id.".into());
    }
    let clean_hash = content_hash.trim().to_ascii_lowercase();
    if clean_hash.len() != 64 || !clean_hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Approval requires a 64-character SHA-256 hex digest.".into());
    }
    let key = format!("{id}:{recipe_id}");
    let mut map = approvals();
    map.insert(key, clean_hash.clone());
    save_approvals(&default_approvals_path(), &map);
    Ok(json!({ "approved": true, "hash": clean_hash }))
}

#[cfg(test)]
mod tests {
    

}
