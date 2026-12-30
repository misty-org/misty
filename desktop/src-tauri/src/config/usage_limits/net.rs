use std::error::Error as _;
use std::time::Duration;

use reqwest::header::HeaderMap;

use crate::config::proxy::{self, ProxySettings};

const PROXY_ENV_KEYS: [&str; 6] = [
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "http_proxy",
    "https_proxy",
    "all_proxy",
];

pub(super) const PROXY_AUTH_MESSAGE: &str =
    "Proxy authentication required. Check Settings → Network.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum HttpFailure {
    Offline(Option<String>),
    Error(String),
}

pub(super) fn active_explicit_proxy() -> Option<String> {
    active_explicit_proxy_from(&proxy::read_settings())
}

fn active_explicit_proxy_from(settings: &ProxySettings) -> Option<String> {
    if !settings.enabled || proxy::validate_proxy_settings(settings).is_err() {
        return None;
    }
    let raw = settings.url.as_deref()?.trim();
    let parsed = reqwest::Url::parse(raw).ok()?;
    let host = parsed.host_str()?;
    Some(match parsed.port() {
        Some(port) => format!("{}://{host}:{port}", parsed.scheme()),
        None => format!("{}://{host}", parsed.scheme()),
    })
}

pub(super) fn has_inherited_proxy() -> bool {
    PROXY_ENV_KEYS
        .iter()
        .any(|key| std::env::var_os(key).is_some_and(|v| !v.is_empty()))
}

pub(super) fn strip_proxy_env(command: &mut tokio::process::Command) {
    for key in PROXY_ENV_KEYS {
        command.env_remove(key);
    }
}

pub(super) fn is_proxy_auth_error(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("407") || lower.contains("proxy authentication")
}

pub(super) fn is_proxy_connect_error(text: &str) -> bool {
    if is_proxy_auth_error(text) {
        return false;
    }
    let lower = text.to_ascii_lowercase();
    [
        "proxyconnect",
        "proxy error",
        "connection refused",
        "tcp connect",
        "failed to connect",
        "error sending request",
        "could not connect",
        "tunnel error",
        "socks",
        "proxy",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

pub(super) fn explicit_proxy_offline_message(display_host: &str) -> String {
    format!("Could not reach proxy {display_host}. Check Settings → Network.")
}

pub(super) fn sanitize_error(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c == '\r' || c == '\n' || c == '\t' {
                ' '
            } else {
                c
            }
        })
        .filter(|c| !c.is_control())
        .collect();

    // Strip URL userinfo (scheme://user:pass@host -> scheme://host).
    let mut no_userinfo = String::with_capacity(cleaned.len());
    let mut rest = cleaned.as_str();
    while let Some(idx) = rest.find("://") {
        no_userinfo.push_str(&rest[..idx + 3]);
        rest = &rest[idx + 3..];
        let end_authority = rest
            .find(|c: char| c == '/' || c.is_whitespace())
            .unwrap_or(rest.len());
        let authority = &rest[..end_authority];
        if let Some(at) = authority.rfind('@') {
            no_userinfo.push_str(&authority[at + 1..]);
            rest = &rest[end_authority..];
        }
    }
    no_userinfo.push_str(rest);

    let mut tokens: Vec<&str> = Vec::new();
    let mut skip_next = false;
    for word in no_userinfo.split_whitespace() {
        if skip_next {
            skip_next = false;
            continue;
        }
        if word.eq_ignore_ascii_case("bearer") {
            skip_next = true;
            continue;
        }
        let trimmed = word.trim_matches(|c: char| matches!(c, '"' | '\'' | '(' | ')' | ',' | ';'));
        if trimmed.contains('@')
            || trimmed.starts_with("sk-")
            || trimmed.starts_with("xai-")
            || trimmed.starts_with("ghp_")
            || trimmed.starts_with("eyJ")
            || trimmed.starts_with("hf_")
            || trimmed.starts_with("crsr_")
            || trimmed.starts_with("kilo_")
            || trimmed.starts_with("key_")
            || trimmed.starts_with("/Users/")
            || trimmed.starts_with("/home/")
            || trimmed.starts_with("/var/")
            || trimmed.starts_with("/tmp/")
            || trimmed.starts_with("C:\\")
            || trimmed.starts_with("c:\\")
        {
            continue;
        }
        tokens.push(word);
    }
    let joined = tokens.join(" ");
    joined.trim().chars().take(140).collect()
}

fn error_chain(err: &reqwest::Error) -> String {
    let mut parts = vec![err.to_string()];
    let mut current = err.source();
    while let Some(source) = current {
        parts.push(source.to_string());
        current = source.source();
    }
    parts.join(": ")
}

fn build_client(bypass_proxy: bool, timeout_secs: u64) -> Result<reqwest::Client, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let builder = reqwest::Client::builder().timeout(Duration::from_secs(timeout_secs));
    let builder = if bypass_proxy {
        builder.no_proxy()
    } else {
        proxy::apply_to_client(builder)
    };
    builder.build().map_err(|e| sanitize_error(&e.to_string()))
}

pub(super) async fn get_with_proxy_policy(
    url: &str,
    headers: HeaderMap,
    timeout_secs: u64,
) -> Result<reqwest::Response, HttpFailure> {
    if !url.starts_with("https://") {
        return Err(HttpFailure::Error("Usage endpoints must use HTTPS.".into()));
    }
    let explicit = active_explicit_proxy();
    let client = build_client(false, timeout_secs).map_err(HttpFailure::Error)?;
    match client.get(url).headers(headers.clone()).send().await {
        Ok(response) => Ok(response),
        Err(err) => {
            let chain = error_chain(&err);
            if is_proxy_auth_error(&chain) {
                return Err(HttpFailure::Error(PROXY_AUTH_MESSAGE.into()));
            }
            let connect_like =
                err.is_connect() || err.is_timeout() || is_proxy_connect_error(&chain);
            if connect_like {
                if let Some(host) = explicit {
                    return Err(HttpFailure::Offline(Some(explicit_proxy_offline_message(
                        &host,
                    ))));
                }
                if has_inherited_proxy() {
                    let direct = build_client(true, timeout_secs).map_err(HttpFailure::Error)?;
                    return match direct.get(url).headers(headers).send().await {
                        Ok(response) => Ok(response),
                        Err(retry_err) => {
                            let retry_chain = error_chain(&retry_err);
                            if retry_err.is_connect() || retry_err.is_timeout() {
                                Err(HttpFailure::Offline(None))
                            } else {
                                Err(HttpFailure::Error(sanitize_error(&retry_chain)))
                            }
                        }
                    };
                }
                return Err(HttpFailure::Offline(None));
            }
            Err(HttpFailure::Error(sanitize_error(&chain)))
        }
    }
}

pub(super) async fn post_json_with_proxy_policy(
    url: &str,
    headers: HeaderMap,
    body: &serde_json::Value,
    timeout_secs: u64,
) -> Result<reqwest::Response, HttpFailure> {
    if !url.starts_with("https://") {
        return Err(HttpFailure::Error("Usage endpoints must use HTTPS.".into()));
    }
    let explicit = active_explicit_proxy();
    let client = build_client(false, timeout_secs).map_err(HttpFailure::Error)?;
    match client
        .post(url)
        .headers(headers.clone())
        .json(body)
        .send()
        .await
    {
        Ok(response) => Ok(response),
        Err(err) => {
            let chain = error_chain(&err);
            if is_proxy_auth_error(&chain) {
                return Err(HttpFailure::Error(PROXY_AUTH_MESSAGE.into()));
            }
            let connect_like =
                err.is_connect() || err.is_timeout() || is_proxy_connect_error(&chain);
            if connect_like {
                if let Some(host) = explicit {
                    return Err(HttpFailure::Offline(Some(explicit_proxy_offline_message(
                        &host,
                    ))));
                }
                if has_inherited_proxy() {
                    let direct = build_client(true, timeout_secs).map_err(HttpFailure::Error)?;
                    return match direct.post(url).headers(headers).json(body).send().await {
                        Ok(response) => Ok(response),
                        Err(retry_err) => {
                            let retry_chain = error_chain(&retry_err);
                            if retry_err.is_connect() || retry_err.is_timeout() {
                                Err(HttpFailure::Offline(None))
                            } else {
                                Err(HttpFailure::Error(sanitize_error(&retry_chain)))
                            }
                        }
                    };
                }
                return Err(HttpFailure::Offline(None));
            }
            Err(HttpFailure::Error(sanitize_error(&chain)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_proxy_strips_credentials_and_respects_disabled() {
        assert_eq!(
            active_explicit_proxy_from(&ProxySettings {
                enabled: false,
                url: Some("http://127.0.0.1:7890".into()),
            }),
            None
        );
        assert_eq!(
            active_explicit_proxy_from(&ProxySettings {
                enabled: true,
                url: Some("http://user:secret@127.0.0.1:7890".into()),
            })
            .as_deref(),
            Some("http://127.0.0.1:7890")
        );
    }

    #[test]
    fn proxy_error_classifiers_exclude_407_from_connect_errors() {
        assert!(is_proxy_auth_error(
            "HTTP 407 Proxy Authentication Required"
        ));
        assert!(!is_proxy_connect_error(
            "HTTP 407 Proxy Authentication Required"
        ));
        assert!(is_proxy_connect_error(
            "proxyconnect tcp: dial tcp 127.0.0.1:7890: connect: connection refused"
        ));
    }

    #[test]
    fn sanitize_error_redacts_secrets_paths_emails_and_userinfo() {
        let raw = "failed http://alice:pw@127.0.0.1:7890 Bearer sk-secret-123 person@example.com /Users/alice/.claude/cred.json\nline2";
        let clean = sanitize_error(raw);
        assert!(!clean.contains("alice:pw"));
        assert!(!clean.contains("sk-secret-123"));
        assert!(!clean.contains("person@example.com"));
        assert!(!clean.contains("/Users/alice"));
        assert!(!clean.contains('\n'));
        assert!(clean.contains("http://127.0.0.1:7890"));
        assert!(sanitize_error(&"a".repeat(300)).len() <= 140);
    }
}
