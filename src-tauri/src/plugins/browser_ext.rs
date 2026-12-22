use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::Webview;

use super::protocol;
use crate::project::person_window;

pub const MAX_PAGE_SCRIPTS_PER_EXT: usize = 16;
pub const MAX_PAGE_SCRIPT_BYTES: usize = 256 * 1024;
pub const MAX_MATCH_PATTERNS: usize = 32;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageScriptInput {
    pub id: String,
    pub matches: Vec<String>,
    pub run_at: String,
    pub code: String,
    pub css: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisteredPageScript {
    pub id: String,
    pub matches: Vec<String>,
    pub run_at: String,
    pub code: String,
    pub css: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedPattern {
    pub scheme: String,
    pub host: String,
    pub wildcard_subdomain: bool,
    pub path: String,
}

static SCRIPTS: LazyLock<Mutex<HashMap<String, Vec<RegisteredPageScript>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static HOST_GRANTS: LazyLock<Mutex<HashMap<String, Vec<String>>>> =
    LazyLock::new(|| Mutex::new(load_grants(&default_grants_path())));

fn scripts_map() -> MutexGuard<'static, HashMap<String, Vec<RegisteredPageScript>>> {
    SCRIPTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn grants_map() -> MutexGuard<'static, HashMap<String, Vec<String>>> {
    HOST_GRANTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn default_grants_path() -> PathBuf {
    storage::keychain::data_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("plugin_browser_grants.json")
}

fn load_grants(path: &PathBuf) -> HashMap<String, Vec<String>> {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_grants(path: &PathBuf, map: &HashMap<String, Vec<String>>) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(map) {
        let _ = std::fs::write(path, bytes);
    }
}

pub fn validate_match_pattern(pattern: &str) -> Result<ParsedPattern, String> {
    let trimmed = pattern.trim();
    if trimmed.is_empty()
        || trimmed.bytes().any(|b| b <= 0x20 || b == 0x7f)
        || trimmed.eq_ignore_ascii_case("<all_urls>")
    {
        return Err(format!("Invalid browser match pattern: {pattern:?}."));
    }
    let Some((scheme_raw, rest)) = trimmed.split_once("://") else {
        return Err(format!("Browser match pattern requires scheme://host/path: {pattern:?}."));
    };
    let scheme = scheme_raw.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return Err(format!("Unsupported browser match scheme {scheme:?}."));
    }
    let (host_port, path_raw) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => return Err(format!("Browser match pattern requires a path starting with '/': {pattern:?}.")),
    };
    if host_port.is_empty() || host_port.contains('@') {
        return Err(format!("Invalid host in browser match pattern: {pattern:?}."));
    }
    let host_only = host_port
        .split_once(':')
        .map(|(h, _)| h)
        .unwrap_or(host_port)
        .to_ascii_lowercase();
    if host_only.is_empty() || host_only == "*" {
        return Err(format!("Overly broad host in browser match pattern: {pattern:?}."));
    }
    if scheme == "http" && host_only != "localhost" && host_only != "127.0.0.1" {
        return Err("HTTP match patterns are restricted to localhost or 127.0.0.1.".into());
    }
    let (wildcard_subdomain, host) = if let Some(suffix) = host_only.strip_prefix("*.") {
        if suffix.is_empty() || !suffix.contains('.') || suffix.contains('*') {
            return Err(format!("Invalid wildcard host in browser match pattern: {pattern:?}."));
        }
        (true, suffix.to_owned())
    } else {
        if host_only.contains('*') {
            return Err(format!("Wildcards are only allowed as a leading '*.': {pattern:?}."));
        }
        (false, host_only)
    };
    let path = if path_raw == "/" {
        "/*".to_owned()
    } else {
        path_raw.to_owned()
    };
    Ok(ParsedPattern {
        scheme,
        host,
        wildcard_subdomain,
        path,
    })
}

#[tauri::command]
pub fn ext_browser_scripts_sync(
    webview: Webview,
    install_id: String,
    scripts: Vec<PageScriptInput>,
) -> Result<Value, String> {
    person_window(&webview)?;
    let id = protocol::sanitize_install_id(&install_id)
        .ok_or_else(|| "Invalid plugin install identifier.".to_owned())?;
    if scripts.len() > MAX_PAGE_SCRIPTS_PER_EXT {
        return Err(format!("Too many page scripts (max {MAX_PAGE_SCRIPTS_PER_EXT})."));
    }
    let mut registered = Vec::with_capacity(scripts.len());
    for item in scripts {
        let sid = item.id.trim();
        if sid.is_empty() || sid.len() > 64 || sid.bytes().any(|b| b <= 0x20 || b == 0x7f) {
            return Err("Invalid page script identifier.".into());
        }
        if item.run_at != "document_start" && item.run_at != "document_idle" {
            return Err("Invalid page script runAt value.".into());
        }
        if item.matches.is_empty() || item.matches.len() > MAX_MATCH_PATTERNS {
            return Err("Invalid page script match pattern count.".into());
        }
        for pat in &item.matches {
            validate_match_pattern(pat)?;
        }
        if item.code.len() > MAX_PAGE_SCRIPT_BYTES || item.code.contains('\0') {
            return Err("Page script code exceeds 256 KB or contains NUL bytes.".into());
        }
        if let Some(css) = &item.css {
            if css.len() > MAX_PAGE_SCRIPT_BYTES || css.contains('\0') {
                return Err("Page script CSS exceeds 256 KB or contains NUL bytes.".into());
            }
        }
        registered.push(RegisteredPageScript {
            id: sid.to_owned(),
            matches: item.matches,
            run_at: item.run_at,
            code: item.code,
            css: item.css,
        });
    }
    let count = registered.len();
    let mut map = scripts_map();
    if registered.is_empty() {
        map.remove(&id);
    } else {
        map.insert(id, registered);
    }
    Ok(json!({ "synced": count }))
}

#[tauri::command]
pub fn ext_browser_host_grant(
    webview: Webview,
    install_id: String,
    host_pattern: String,
) -> Result<Vec<String>, String> {
    person_window(&webview)?;
    let id = protocol::sanitize_install_id(&install_id)
        .ok_or_else(|| "Invalid plugin install identifier.".to_owned())?;
    validate_match_pattern(&host_pattern)?;
    let trimmed = host_pattern.trim().to_owned();
    let mut map = grants_map();
    let entry = map.entry(id).or_default();
    if !entry.contains(&trimmed) {
        entry.push(trimmed);
    }
    let snapshot = entry.clone();
    save_grants(&default_grants_path(), &map);
    Ok(snapshot)
}

#[tauri::command]
pub fn ext_browser_host_revoke(
    webview: Webview,
    install_id: String,
    host_pattern: Option<String>,
) -> Result<Vec<String>, String> {
    person_window(&webview)?;
    let id = protocol::sanitize_install_id(&install_id)
        .ok_or_else(|| "Invalid plugin install identifier.".to_owned())?;
    let mut map = grants_map();
    let snapshot = match host_pattern {
        Some(pat) => {
            if let Some(list) = map.get_mut(&id) {
                list.retain(|item| item != pat.trim());
                let out = list.clone();
                if list.is_empty() {
                    map.remove(&id);
                }
                out
            } else {
                Vec::new()
            }
        }
        None => {
            map.remove(&id);
            Vec::new()
        }
    };
    save_grants(&default_grants_path(), &map);
    Ok(snapshot)
}

#[tauri::command]
pub fn ext_browser_host_list(webview: Webview, install_id: String) -> Result<Vec<String>, String> {
    person_window(&webview)?;
    let id = protocol::sanitize_install_id(&install_id)
        .ok_or_else(|| "Invalid plugin install identifier.".to_owned())?;
    Ok(grants_map().get(&id).cloned().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    

}
