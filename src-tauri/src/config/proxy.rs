// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// See NOTICE.
//
// The network proxy from Settings › Network, for the engines Misty starts and its own requests
// for engine config. Kept on this computer in `misty.db`.
//
// desktop-cc-gui applies the proxy to its own process environment, so every child inherits it.
// Misty never changes its process environment (other threads read it while it runs): the engines
// get the variables through `engines::channels::env_for`, and Misty's clients through
// `apply_to_client`.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::support;

const STORE_KEY: &str = "proxy";
const DEFAULT_NO_PROXY: &str = "localhost,127.0.0.1,::1";
const ALLOWED_SCHEMES: [&str; 4] = ["http", "https", "socks5", "socks5h"];
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxySettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyStatus {
    pub enabled: bool,
    pub url: Option<String>,
    pub reachable: bool,
    pub error: Option<String>,
}

fn append_no_proxy_values(values: &mut Vec<String>, raw: &str) {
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

fn merged_no_proxy_value(inherited: &[Option<String>]) -> String {
    let mut values = Vec::new();
    for existing in inherited.iter().flatten() {
        append_no_proxy_values(&mut values, existing);
    }
    append_no_proxy_values(&mut values, DEFAULT_NO_PROXY);
    values.join(",")
}

fn inherited_no_proxy() -> Vec<Option<String>> {
    ["NO_PROXY", "no_proxy"]
        .iter()
        .map(|key| std::env::var(key).ok())
        .collect()
}

fn normalized_proxy_url(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_string())
}

fn default_port(scheme: &str) -> Option<u16> {
    match scheme {
        "http" => Some(80),
        "https" => Some(443),
        "socks5" | "socks5h" => Some(1080),
        _ => None,
    }
}

fn parse_proxy_endpoint(raw: &str) -> Result<(String, u16, String), String> {
    let parsed =
        reqwest::Url::parse(raw).map_err(|error| format!("Invalid proxy URL: {error}"))?;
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

fn concise_io_error(err: &std::io::Error) -> String {
    use std::io::ErrorKind;
    match err.kind() {
        ErrorKind::ConnectionRefused => "connection refused".to_string(),
        ErrorKind::TimedOut => "timed out".to_string(),
        ErrorKind::NetworkUnreachable | ErrorKind::HostUnreachable => {
            "network unreachable".to_string()
        }
        _ => err.to_string(),
    }
}

pub async fn check_proxy_reachable(raw: &str) -> Result<String, String> {
    let (connect_host, port, display) = parse_proxy_endpoint(raw)?;
    match tokio::time::timeout(
        PROBE_TIMEOUT,
        tokio::net::TcpStream::connect((connect_host.as_str(), port)),
    )
    .await
    {
        Ok(Ok(_stream)) => Ok(display),
        Ok(Err(err)) => Err(format!(
            "Can't reach proxy at {display} ({}). Start it first or leave the proxy off.",
            concise_io_error(&err)
        )),
        Err(_) => Err(format!(
            "Can't reach proxy at {display} (timed out after {}s). Start it first or leave the proxy off.",
            PROBE_TIMEOUT.as_secs()
        )),
    }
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

fn fingerprint_for(settings: &ProxySettings) -> Option<String> {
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

pub fn save_settings(settings: &ProxySettings) -> Result<(), String> {
    validate_proxy_settings(settings)?;
    let settings = ProxySettings {
        enabled: settings.enabled,
        url: normalized_proxy_url(settings.url.as_deref()),
    };
    support::save_value(STORE_KEY, &settings)
}

fn env_for_settings(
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

pub fn apply_to_client(builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
    let settings = read_settings();
    if !settings.enabled || validate_proxy_settings(&settings).is_err() {
        return builder;
    }
    let Some(url) = normalized_proxy_url(settings.url.as_deref()) else {
        return builder;
    };
    match reqwest::Proxy::all(&url) {
        Ok(proxy) => {
            let no_proxy = merged_no_proxy_value(&inherited_no_proxy());
            builder.proxy(proxy.no_proxy(reqwest::NoProxy::from_string(&no_proxy)))
        }
        Err(_) => builder,
    }
}

#[tauri::command]
pub async fn engine_proxy_get() -> Result<ProxySettings, String> {
    tauri::async_runtime::spawn_blocking(read_settings)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn engine_proxy_set(enabled: bool, url: Option<String>) -> Result<ProxySettings, String> {
    let settings = ProxySettings { enabled, url };
    validate_proxy_settings(&settings)?;
    if settings.enabled {
        if let Some(raw) = normalized_proxy_url(settings.url.as_deref()) {
            check_proxy_reachable(&raw).await?;
        }
    }
    let saved = tauri::async_runtime::spawn_blocking(move || {
        save_settings(&settings)?;
        Ok::<_, String>(read_settings())
    })
    .await
    .map_err(|e| e.to_string())??;
    crate::engines::runs::stop_idle();
    Ok(saved)
}

#[tauri::command]
pub async fn engine_proxy_status() -> Result<ProxyStatus, String> {
    let settings = tauri::async_runtime::spawn_blocking(read_settings)
        .await
        .map_err(|e| e.to_string())?;
    if !settings.enabled {
        return Ok(ProxyStatus {
            enabled: false,
            url: None,
            reachable: true,
            error: None,
        });
    }
    let Some(raw) = normalized_proxy_url(settings.url.as_deref()) else {
        return Ok(ProxyStatus {
            enabled: true,
            url: None,
            reachable: false,
            error: Some("No proxy URL configured.".to_string()),
        });
    };
    match check_proxy_reachable(&raw).await {
        Ok(display) => Ok(ProxyStatus {
            enabled: true,
            url: Some(display),
            reachable: true,
            error: None,
        }),
        Err(message) => {
            let display = parse_proxy_endpoint(&raw).ok().map(|(_, _, d)| d);
            Ok(ProxyStatus {
                enabled: true,
                url: display,
                reachable: false,
                error: Some(message),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::disallowed_methods, clippy::disallowed_types)]
    use super::*;

    fn proxy_settings(enabled: bool, url: Option<&str>) -> ProxySettings {
        ProxySettings {
            enabled,
            url: url.map(str::to_string),
        }
    }

    #[test]
    fn validate_rejects_empty_url_when_enabled() {
        assert!(validate_proxy_settings(&proxy_settings(true, None)).is_err());
        assert!(validate_proxy_settings(&proxy_settings(true, Some("  "))).is_err());
        assert!(validate_proxy_settings(&proxy_settings(false, None)).is_ok());
    }

    #[test]
    fn validate_checks_scheme_and_host() {
        assert!(
            validate_proxy_settings(&proxy_settings(true, Some("http://127.0.0.1:7890"))).is_ok()
        );
        assert!(
            validate_proxy_settings(&proxy_settings(true, Some("socks5://127.0.0.1:1080"))).is_ok()
        );
        assert!(
            validate_proxy_settings(&proxy_settings(true, Some("ftp://127.0.0.1:21"))).is_err()
        );
        assert!(validate_proxy_settings(&proxy_settings(true, Some("not a url"))).is_err());
    }

    #[test]
    fn env_sets_every_spelling_and_keeps_inherited_no_proxy() {
        let env = env_for_settings(
            &proxy_settings(true, Some("http://127.0.0.1:7890")),
            &[Some("corp.local,internal.example".into()), None],
        );
        for key in ["HTTP_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"] {
            assert_eq!(
                env.get(key).map(String::as_str),
                Some("http://127.0.0.1:7890")
            );
        }
        let no_proxy = env.get("NO_PROXY").unwrap();
        assert!(no_proxy.contains("corp.local"));
        assert!(no_proxy.contains("127.0.0.1"));
        assert_eq!(env.get("no_proxy"), env.get("NO_PROXY"));
        assert!(env_for_settings(&proxy_settings(false, Some("http://x:1")), &[]).is_empty());
        assert!(env_for_settings(&proxy_settings(true, Some("ftp://x")), &[]).is_empty());
    }

    #[test]
    fn saved_settings_round_trip_and_reject_bad_urls() {
        let dir = std::env::temp_dir().join(format!("misty-proxy-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let _home = support::TestHome::set(&dir);
        assert_eq!(read_settings(), ProxySettings::default());
        save_settings(&proxy_settings(true, Some(" socks5://127.0.0.1:1080 "))).unwrap();
        assert_eq!(
            read_settings(),
            proxy_settings(true, Some("socks5://127.0.0.1:1080"))
        );
        assert_eq!(
            proxy_env().get("ALL_PROXY").map(String::as_str),
            Some("socks5://127.0.0.1:1080")
        );
        assert!(save_settings(&proxy_settings(true, Some("ftp://x"))).is_err());
        assert!(read_settings().enabled);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_proxy_endpoint_strips_credentials_handles_ipv6_and_defaults_socks_port() {
        let (host, port, display) =
            parse_proxy_endpoint("http://user:secret@127.0.0.1:7890/path").unwrap();
        assert_eq!(host, "127.0.0.1");
        assert_eq!(port, 7890);
        assert_eq!(display, "http://127.0.0.1:7890");
        assert!(!display.contains("secret"));

        let (v6_host, v6_port, v6_display) = parse_proxy_endpoint("http://[::1]:8080").unwrap();
        assert_eq!(v6_host, "::1");
        assert_eq!(v6_port, 8080);
        assert_eq!(v6_display, "http://[::1]:8080");

        let (socks_host, socks_port, socks_display) =
            parse_proxy_endpoint("socks5://127.0.0.1").unwrap();
        assert_eq!(socks_host, "127.0.0.1");
        assert_eq!(socks_port, 1080);
        assert_eq!(socks_display, "socks5://127.0.0.1:1080");
    }

    #[test]
    fn fingerprint_distinguishes_credentials_and_omits_when_disabled() {
        assert_eq!(
            fingerprint_for(&proxy_settings(false, Some("http://127.0.0.1:7890"))),
            None
        );
        let a = fingerprint_for(&proxy_settings(
            true,
            Some("http://user:pass1@127.0.0.1:7890"),
        ));
        let b = fingerprint_for(&proxy_settings(
            true,
            Some("http://user:pass2@127.0.0.1:7890"),
        ));
        assert!(a.is_some());
        assert_ne!(a, b);
        assert!(!a.as_deref().unwrap().contains("pass1"));
    }

    #[tokio::test]
    async fn check_proxy_reachable_probes_live_and_refused_ports() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://127.0.0.1:{}", addr.port());
        let ok = check_proxy_reachable(&url).await;
        assert_eq!(ok.as_deref(), Ok(url.as_str()));

        drop(listener);
        let err = check_proxy_reachable(&url).await.unwrap_err();
        assert!(
            err.contains("connection refused"),
            "expected connection refused, got: {err}"
        );
    }

    #[tokio::test]
    async fn engine_proxy_set_allows_disabling_unreachable_url_without_probing() {
        let dir = std::env::temp_dir().join(format!("misty-proxy-off-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let _home = support::TestHome::set(&dir);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let closed_url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        drop(listener);

        let saved = engine_proxy_set(false, Some(closed_url.clone()))
            .await
            .unwrap();
        assert!(!saved.enabled);
        assert_eq!(saved.url.as_deref(), Some(closed_url.as_str()));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
