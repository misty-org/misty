// The network proxy from Settings › Network, for the engines Misty starts and its own requests for
// engine config. Kept on this computer in `misty.db`.
//
// Misty never changes its process environment (other threads read it while it runs): the engines
// get the variables through `engines::channels::env_for`, and Misty's clients through
// `apply_to_client`.

pub(crate) use misty_agents::starts::config::proxy::*;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::support;

const PROBE_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyStatus {
    pub enabled: bool,
    pub url: Option<String>,
    pub reachable: bool,
    pub error: Option<String>,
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

pub fn save_settings(settings: &ProxySettings) -> Result<(), String> {
    validate_proxy_settings(settings)?;
    let settings = ProxySettings {
        enabled: settings.enabled,
        url: normalized_proxy_url(settings.url.as_deref()),
    };
    support::save_value(STORE_KEY, &settings)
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
