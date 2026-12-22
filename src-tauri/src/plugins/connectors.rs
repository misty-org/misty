use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{LazyLock, Mutex, MutexGuard};



use serde::{Deserialize, Serialize};



use super::protocol;


#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorOperation {
    pub name: String,
    pub method: String,
    pub path_template: String,
    pub summary: String,
    pub safety: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorSpec {
    #[serde(default)]
    pub install_id: String,
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub allowed_hosts: Vec<String>,
    pub auth_secret_key: Option<String>,
    pub auth_header: String,
    pub auth_scheme: String,
    pub operations: Vec<ConnectorOperation>,
}

static CONNECTORS: LazyLock<Mutex<HashMap<String, ConnectorSpec>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn connectors() -> MutexGuard<'static, HashMap<String, ConnectorSpec>> {
    CONNECTORS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn is_private_or_loopback_host(host: &str) -> bool {
    let lower = host.trim().trim_matches(|c| c == '[' || c == ']').to_ascii_lowercase();
    if lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower.ends_with(".internal")
    {
        return true;
    }
    if let Ok(ip) = lower.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => {
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_broadcast()
            }
            IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || (v6.segments()[0] & 0xfe00) == 0xfc00
                    || (v6.segments()[0] & 0xffc0) == 0xfe80
            }
        };
    }
    false
}

fn extract_pattern_host(pattern: &str) -> String {
    let trimmed = pattern.trim();
    if let Ok(parsed) = url::Url::parse(trimmed) {
        if let Some(host) = parsed.host_str() {
            return host.to_ascii_lowercase();
        }
    }
    trimmed
        .trim_start_matches("https://")
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn host_allowed(url: &url::Url, allowed_hosts: &[String]) -> bool {
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    if is_private_or_loopback_host(host) {
        return false;
    }
    let host_lower = host.to_ascii_lowercase();
    allowed_hosts.iter().any(|pattern| {
        let p = extract_pattern_host(pattern);
        if let Some(suffix) = p.strip_prefix("*.") {
            host_lower.ends_with(&format!(".{suffix}"))
        } else {
            !p.is_empty() && host_lower == p
        }
    })
}

pub fn get_connector(id: &str) -> Option<ConnectorSpec> {
    let map = connectors();
    map.get(id)
        .cloned()
        .or_else(|| protocol::sanitize_install_id(id).and_then(|clean| map.get(&clean).cloned()))
}

#[cfg(test)]
mod tests {
    

}
