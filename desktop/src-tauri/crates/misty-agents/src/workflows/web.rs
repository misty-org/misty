//! The requests of workflows. They reach public addresses only, never this computer or the network it is in.

use std::net::SocketAddr;
use std::time::Duration;

use base64::Engine as _;
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::{json, Value};

const MOST_BYTES: usize = 25 * 1024 * 1024;
const MOST_REDIRECTS: usize = 5;
const MIN_SECRET_MATCH_LEN: usize = 6;

#[derive(Clone)]
pub(crate) struct SecretDomainRule {
    pub name: String,
    pub value: String,
    pub allowed_domains: Vec<String>,
}

pub(crate) fn host_matches_allowed_domains(host: &str, allowed_domains: &[String]) -> bool {
    if allowed_domains.is_empty() {
        return true;
    }
    let clean_host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    for raw in allowed_domains {
        let pattern = raw
            .trim()
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap_or("")
            .split(':')
            .next()
            .unwrap_or("")
            .trim_end_matches('.')
            .to_ascii_lowercase();
        if pattern.is_empty() {
            continue;
        }
        if let Some(suffix) = pattern.strip_prefix("*.") {
            if !suffix.is_empty()
                && clean_host.len() > suffix.len()
                && clean_host.ends_with(suffix)
                && clean_host.as_bytes()[clean_host.len() - suffix.len() - 1] == b'.'
            {
                return true;
            }
        } else if clean_host == pattern {
            return true;
        }
    }
    false
}

fn check_secret_domains(
    host: &str,
    url: &url::Url,
    headers: &HeaderMap,
    body: Option<&[u8]>,
    rules: &[SecretDomainRule],
) -> Result<(), String> {
    for rule in rules {
        if rule.allowed_domains.is_empty() || rule.value.len() < MIN_SECRET_MATCH_LEN {
            continue;
        }
        let needle = rule.value.as_bytes();
        let in_url = url.as_str().contains(&rule.value);
        let in_headers = headers
            .values()
            .any(|v| v.as_bytes().windows(needle.len()).any(|w| w == needle));
        let in_body = body.is_some_and(|b| b.windows(needle.len()).any(|w| w == needle));
        if (in_url || in_headers || in_body)
            && !host_matches_allowed_domains(host, &rule.allowed_domains)
        {
            return Err(format!(
                "Secret {} is restricted to {} and cannot be sent to {host}.",
                rule.name,
                rule.allowed_domains.join(", ")
            ));
        }
    }
    Ok(())
}

/// Looks a name up and refuses the ones that lead to this computer or its network.
pub(crate) async fn addresses(url: &url::Url) -> Result<(String, Vec<SocketAddr>), String> {
    let host = url
        .host_str()
        .ok_or("That address has no host.")?
        .to_owned();
    let port = url
        .port_or_known_default()
        .ok_or("That address has no port.")?;
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let found: Vec<SocketAddr> = tokio::net::lookup_host((bare, port))
        .await
        .map_err(|_| format!("Misty can't find {host}."))?
        .collect();
    if found.is_empty() {
        return Err(format!("Misty can't find {host}."));
    }
    if found
        .iter()
        .any(|address| !misty_core::link_preview::fetch::is_public(address.ip()))
    {
        return Err(format!(
            "{host} is on this computer or its network. Workflows only reach public addresses."
        ));
    }
    Ok((host, found))
}

pub(crate) async fn send(asked: Value, secret_rules: &[SecretDomainRule]) -> Result<Value, String> {
    let mut url = url::Url::parse(asked["url"].as_str().unwrap_or_default())
        .map_err(|_| "That isn't a web address.".to_owned())?;
    let mut method =
        reqwest::Method::from_bytes(asked["method"].as_str().unwrap_or("GET").as_bytes())
            .map_err(|_| "That isn't a method of the web.".to_owned())?;
    let mut headers = HeaderMap::new();
    for (name, value) in asked["headers"].as_object().into_iter().flatten() {
        let name = HeaderName::from_bytes(name.trim().as_bytes())
            .map_err(|_| format!("{name} can't be the name of a header."))?;
        let value = HeaderValue::from_str(value.as_str().unwrap_or_default().trim())
            .map_err(|_| format!("The header {name} has a sign it can't have."))?;
        headers.insert(name, value);
    }
    let mut body = match (asked["body"].as_str(), asked["bodyBase64"].as_str()) {
        (Some(text), _) => Some(text.as_bytes().to_vec()),
        (None, Some(text)) => Some(
            base64::engine::general_purpose::STANDARD
                .decode(text)
                .map_err(|_| "The body couldn't be read.".to_owned())?,
        ),
        _ => None,
    };
    let time = Duration::from_millis(asked["timeoutMs"].as_u64().unwrap_or(120_000).min(600_000));
    let work = async {
        for _ in 0..=MOST_REDIRECTS {
            if !matches!(url.scheme(), "http" | "https") {
                return Err("Workflows only reach web addresses.".to_owned());
            }
            let (host, found) = addresses(&url).await?;
            check_secret_domains(&host, &url, &headers, body.as_deref(), secret_rules)?;
            // It connects to the addresses that were checked, so the name can't lead elsewhere in between.
            let client = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .no_proxy()
                .resolve_to_addrs(&host, &found)
                .user_agent("Misty")
                .connect_timeout(Duration::from_secs(20))
                .build()
                .map_err(|error| error.to_string())?;
            let mut request = client
                .request(method.clone(), url.clone())
                .headers(headers.clone());
            if let Some(body) = &body {
                request = request.body(body.clone());
            }
            let answer = request
                .send()
                .await
                .map_err(|_| format!("{host} didn't answer."))?;
            let status = answer.status();
            let next = answer
                .headers()
                .get(reqwest::header::LOCATION)
                .filter(|_| status.is_redirection())
                .and_then(|to| to.to_str().ok())
                .and_then(|to| url.join(to).ok());
            if let Some(next) = next {
                if next.origin() != url.origin() {
                    // A sign-in is only for the place it was written for.
                    headers = headers
                        .into_iter()
                        .filter_map(|(name, value)| Some((name?, value)))
                        .filter(|(name, _)| {
                            matches!(name.as_str(), "accept" | "content-type" | "accept-language")
                        })
                        .collect();
                }
                if status.as_u16() == 303
                    || (matches!(status.as_u16(), 301 | 302) && method == reqwest::Method::POST)
                {
                    method = reqwest::Method::GET;
                    body = None;
                }
                url = next;
                continue;
            }
            let seen: serde_json::Map<String, Value> = answer
                .headers()
                .iter()
                .map(|(name, value)| {
                    let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
                    (name.to_string(), Value::String(value))
                })
                .collect();
            let mut bytes = Vec::new();
            let mut stream = answer.bytes_stream();
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(|_| format!("{host} stopped answering."))?;
                if bytes.len() + chunk.len() > MOST_BYTES {
                    return Err(format!("{host} answered with more than 25 MB."));
                }
                bytes.extend_from_slice(&chunk);
            }
            return Ok(json!({
                "status": status.as_u16(),
                "statusText": status.canonical_reason().unwrap_or_default(),
                "url": url.as_str(),
                "headers": seen,
                "bodyBase64": base64::engine::general_purpose::STANDARD.encode(&bytes),
            }));
        }
        Err("That address leads on too many times.".to_owned())
    };
    tokio::time::timeout(time, work)
        .await
        .map_err(|_| format!("It took longer than {} seconds.", time.as_secs()))?
}
