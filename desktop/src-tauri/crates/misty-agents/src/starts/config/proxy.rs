use super::support;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

pub const STORE_KEY: &str = "proxy";

pub const DEFAULT_NO_PROXY: &str = "localhost,127.0.0.1,::1";

pub const ALLOWED_SCHEMES: [&str; 4] = ["http", "https", "socks5", "socks5h"];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxySettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub url: Option<String>,
}

pub fn append_no_proxy_values(values: &mut Vec<String>, raw: &str) {
    for item in raw.split(',') {
        let candidate = item.trim();
        if candidate.is_empty() {
            continue;
        }
        if values
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(candidate))
        {
            continue;
        }
        values.push(candidate.to_string());
    }
}

pub fn merged_no_proxy_value(inherited: &[Option<String>]) -> String {
    let mut values = Vec::new();
    for existing in inherited.iter().flatten() {
        append_no_proxy_values(&mut values, existing);
    }
    append_no_proxy_values(&mut values, DEFAULT_NO_PROXY);
    values.join(",")
}

pub fn inherited_no_proxy() -> Vec<Option<String>> {
    ["NO_PROXY", "no_proxy"]
        .iter()
        .map(|key| std::env::var(key).ok())
        .collect()
}

pub fn normalized_proxy_url(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_string())
}

pub fn default_port(scheme: &str) -> Option<u16> {
    match scheme {
        "http" => Some(80),
        "https" => Some(443),
        "socks5" | "socks5h" => Some(1080),
        _ => None,
    }
}

pub fn parse_proxy_endpoint(raw: &str) -> Result<(String, u16, String), String> {
    let parsed = reqwest::Url::parse(raw).map_err(|error| format!("Invalid proxy URL: {error}"))?;
    if !ALLOWED_SCHEMES.contains(&parsed.scheme()) {
        return Err(format!(
            "Invalid proxy URL: \"{}\" isn't supported. Use http, https or socks5.",
            parsed.scheme()
        ));
    }
    let host_raw = parsed.host_str().unwrap_or_default();
    if host_raw.is_empty() {
        return Err("Invalid proxy URL: it has no host.".to_string());
    }
    let port = parsed
        .port()
        .or_else(|| default_port(parsed.scheme()))
        .ok_or_else(|| "Invalid proxy URL: missing port.".to_string())?;
    let connect_host = host_raw
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();
    let display = format!("{}://{}:{}", parsed.scheme(), host_raw, port);
    Ok((connect_host, port, display))
}

pub fn validate_proxy_settings(settings: &ProxySettings) -> Result<(), String> {
    if !settings.enabled {
        return Ok(());
    }
    let proxy_url = normalized_proxy_url(settings.url.as_deref())
        .ok_or_else(|| "Enter a proxy URL to turn the proxy on.".to_string())?;
    parse_proxy_endpoint(&proxy_url)?;
    Ok(())
}

pub fn fingerprint() -> Option<String> {
    fingerprint_for(&read_settings())
}

pub fn fingerprint_for(settings: &ProxySettings) -> Option<String> {
    if !settings.enabled {
        return None;
    }
    let url = normalized_proxy_url(settings.url.as_deref()).unwrap_or_default();
    let mut hasher = DefaultHasher::new();
    url.hash(&mut hasher);
    Some(format!("proxy:{:016x}", hasher.finish()))
}

pub fn read_settings() -> ProxySettings {
    support::load_value(STORE_KEY)
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub fn env_for_settings(
    settings: &ProxySettings,
    inherited: &[Option<String>],
) -> HashMap<String, String> {
    let mut env = HashMap::new();
    if validate_proxy_settings(settings).is_err() || !settings.enabled {
        return env;
    }
    let Some(url) = normalized_proxy_url(settings.url.as_deref()) else {
        return env;
    };
    for key in [
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "ALL_PROXY",
        "http_proxy",
        "https_proxy",
        "all_proxy",
    ] {
        env.insert(key.to_string(), url.clone());
    }
    let no_proxy = merged_no_proxy_value(inherited);
    env.insert("NO_PROXY".into(), no_proxy.clone());
    env.insert("no_proxy".into(), no_proxy);
    env
}

pub fn proxy_env() -> HashMap<String, String> {
    env_for_settings(&read_settings(), &inherited_no_proxy())
}
