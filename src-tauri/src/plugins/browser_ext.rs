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

fn glob_match(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let mut rest = text;
    if !parts[0].is_empty() {
        let Some(after) = rest.strip_prefix(parts[0]) else {
            return false;
        };
        rest = after;
    }
    for part in &parts[1..parts.len() - 1] {
        if part.is_empty() {
            continue;
        }
        let Some(idx) = rest.find(part) else {
            return false;
        };
        rest = &rest[idx + part.len()..];
    }
    let tail = parts[parts.len() - 1];
    tail.is_empty() || rest.ends_with(tail)
}

pub fn url_matches_pattern(raw_url: &str, pattern: &str) -> bool {
    let Ok(parsed_pat) = validate_match_pattern(pattern) else {
        return false;
    };
    let Ok(url) = url::Url::parse(raw_url) else {
        return false;
    };
    if url.scheme() != parsed_pat.scheme {
        return false;
    }
    let Some(url_host) = url.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    let host_ok = if parsed_pat.wildcard_subdomain {
        url_host == parsed_pat.host || url_host.ends_with(&format!(".{}", parsed_pat.host))
    } else {
        url_host == parsed_pat.host
    };
    if !host_ok {
        return false;
    }
    glob_match(&parsed_pat.path, url.path())
}

pub fn is_host_consented_in(
    grants: &HashMap<String, Vec<String>>,
    install_id: &str,
    raw_url: &str,
) -> bool {
    grants
        .get(install_id)
        .is_some_and(|list| list.iter().any(|pat| url_matches_pattern(raw_url, pat)))
}

pub fn wrap_page_script(
    install_id: &str,
    script: &RegisteredPageScript,
    allowed_patterns: &[String],
) -> String {
    let key = serde_json::to_string(&format!("{install_id}:{}", script.id)).unwrap_or_default();
    let patterns_json = serde_json::to_string(allowed_patterns).unwrap_or_else(|_| "[]".into());
    let css_block = match &script.css {
        Some(css) if !css.is_empty() => {
            let css_json = serde_json::to_string(css).unwrap_or_else(|_| "\"\"".into());
            format!(
                "var __s=document.createElement('style');__s.textContent={css_json};(document.head||document.documentElement).appendChild(__s);"
            )
        }
        _ => String::new(),
    };
    format!(
        "(function(){{\"use strict\";var __k={key};var __pats={patterns_json};function __glob(p,t){{var a=p.split('*');if(a.length===1)return p===t;var r=t;if(a[0]){{if(!r.startsWith(a[0]))return false;r=r.slice(a[0].length);}}for(var i=1;i<a.length-1;i++){{if(!a[i])continue;var x=r.indexOf(a[i]);if(x<0)return false;r=r.slice(x+a[i].length);}}var e=a[a.length-1];return !e||r.endsWith(e);}}function __ok(u,p){{try{{var idx=p.indexOf('://');if(idx<0)return false;var sc=p.slice(0,idx).toLowerCase();var rest=p.slice(idx+3);var sl=rest.indexOf('/');if(sl<0)return false;var hp=rest.slice(0,sl).split(':')[0].toLowerCase();var path=rest.slice(sl)==='/'?'/*':rest.slice(sl);var parsed=new URL(u);if(parsed.protocol!==sc+':')return false;var h=parsed.hostname.toLowerCase();var hm=hp.startsWith('*.')?(h===hp.slice(2)||h.endsWith('.'+hp.slice(2))):(h===hp);return hm&&__glob(path,parsed.pathname);}}catch(_){{return false;}}}}if(!__pats.some(function(p){{return __ok(location.href,p);}}))return;var __g=(globalThis.__MISTY_EXT_SCRIPTS__=globalThis.__MISTY_EXT_SCRIPTS__||Object.create(null));if(__g[__k])return;__g[__k]=1;try{{{css_block}\n{}\n}}catch(__err){{console.error('[misty-ext]',__k,__err);}}}})();",
        script.code
    )
}

pub fn scripts_for_url_in(
    scripts: &HashMap<String, Vec<RegisteredPageScript>>,
    grants: &HashMap<String, Vec<String>>,
    raw_url: &str,
    run_at: &str,
) -> Vec<String> {
    let mut out = Vec::new();
    for (install_id, list) in scripts {
        if !is_host_consented_in(grants, install_id, raw_url) {
            continue;
        }
        let granted = grants.get(install_id).cloned().unwrap_or_default();
        for script in list {
            if script.run_at != run_at {
                continue;
            }
            if !script.matches.iter().any(|p| url_matches_pattern(raw_url, p)) {
                continue;
            }
            let allowed: Vec<String> = script
                .matches
                .iter()
                .filter(|p| granted.iter().any(|g| url_matches_pattern(raw_url, g)) && url_matches_pattern(raw_url, p))
                .cloned()
                .collect();
            out.push(wrap_page_script(install_id, script, &allowed));
        }
    }
    out
}

pub fn scripts_for_url(raw_url: &str, run_at: &str) -> Vec<String> {
    let scripts = scripts_map();
    let grants = grants_map();
    scripts_for_url_in(&scripts, &grants, raw_url, run_at)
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
    use super::*;

    #[test]
    fn validates_host_match_patterns_and_rejects_unsafe_schemes() {
        assert!(validate_match_pattern("https://github.com/*/pull/*").is_ok());
        assert!(validate_match_pattern("https://*.github.com/*").is_ok());
        assert!(validate_match_pattern("http://127.0.0.1:3000/*").is_ok());
        assert!(validate_match_pattern("http://localhost:5173/app/*").is_ok());

        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,hi",
            "misty-plugin://foo/index.html",
            "<all_urls>",
            "https://*/*",
            "https://*.com/*",
            "http://example.com/*",
            "https://github.com",
        ] {
            assert!(validate_match_pattern(bad).is_err(), "should reject {bad}");
        }

        assert!(url_matches_pattern(
            "https://github.com/misty/repo/pull/42",
            "https://github.com/*/pull/*"
        ));
        assert!(!url_matches_pattern(
            "https://evil.com/misty/repo/pull/42",
            "https://github.com/*/pull/*"
        ));
        assert!(url_matches_pattern(
            "https://api.github.com/repos",
            "https://*.github.com/*"
        ));
    }

    #[test]
    fn gates_injection_on_host_consent_and_wraps_safely() {
        let mut scripts = HashMap::new();
        scripts.insert(
            "file-pr-radar".to_owned(),
            vec![RegisteredPageScript {
                id: "pr-badge".into(),
                matches: vec!["https://github.com/*/pull/*".into()],
                run_at: "document_idle".into(),
                code: "console.log('badge');".into(),
                css: Some(".badge { color: green; }".into()),
            }],
        );
        let mut grants = HashMap::new();

        // Without explicit host grant, nothing is injected
        assert!(
            scripts_for_url_in(&scripts, &grants, "https://github.com/a/b/pull/1", "document_idle")
                .is_empty()
        );

        // Grant host -> injects only for matching run_at & URL
        grants.insert(
            "file-pr-radar".to_owned(),
            vec!["https://github.com/*".to_owned()],
        );
        assert!(
            scripts_for_url_in(&scripts, &grants, "https://github.com/a/b/pull/1", "document_start")
                .is_empty()
        );
        let injected =
            scripts_for_url_in(&scripts, &grants, "https://github.com/a/b/pull/1", "document_idle");
        assert_eq!(injected.len(), 1);
        assert!(injected[0].contains("location.href"));
        assert!(injected[0].contains("textContent"));
        assert!(!injected[0].contains("innerHTML"));
        assert!(!injected[0].contains("__TAURI_INTERNALS__"));

        // Non-matching host never gets injected
        assert!(
            scripts_for_url_in(&scripts, &grants, "https://example.com/pull/1", "document_idle")
                .is_empty()
        );
    }
}
