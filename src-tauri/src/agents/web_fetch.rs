use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use futures_util::StreamExt;

const MAX_REDIRECTS: usize = 5;
const TIMEOUT: Duration = Duration::from_secs(20);
const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15 MistyFetch/1";

struct PublicDnsResolver;

impl reqwest::dns::Resolve for PublicDnsResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().trim_start_matches('[').trim_end_matches(']').to_owned();
        Box::pin(async move {
            let addresses: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0))
                .await
                .map_err(|err| -> Box<dyn std::error::Error + Send + Sync> { Box::new(err) })?
                .collect();
            if addresses.is_empty() || addresses.iter().any(|address| !is_public(address.ip())) {
                return Err(Box::new(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "private_address",
                )) as Box<dyn std::error::Error + Send + Sync>);
            }
            let iter: reqwest::dns::Addrs = Box::new(addresses.into_iter());
            Ok(iter)
        })
    }
}

fn shared_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .user_agent(USER_AGENT)
                .pool_idle_timeout(Duration::from_secs(90))
                .pool_max_idle_per_host(4)
                .connect_timeout(Duration::from_secs(4))
                .redirect(reqwest::redirect::Policy::none())
                .dns_resolver(Arc::new(PublicDnsResolver))
                .build()
                .map_err(|_| "fetch_failed".to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

fn check_url_public_literal(url: &url::Url) -> Result<(), String> {
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("invalid_url".into());
    }
    let host = url.host_str().ok_or_else(|| "invalid_url".to_string())?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = host.parse::<IpAddr>() {
        if !is_public(ip) {
            return Err("private_address".into());
        }
    }
    Ok(())
}

fn is_private_error(error: &(dyn std::error::Error + 'static)) -> bool {
    let mut current: Option<&(dyn std::error::Error + 'static)> = Some(error);
    while let Some(err) = current {
        if err.to_string().contains("private_address") {
            return true;
        }
        current = err.source();
    }
    false
}

fn contains_head_end(bytes: &[u8]) -> bool {
    bytes
        .windows(7)
        .any(|window| window.eq_ignore_ascii_case(b"</head>"))
}

pub struct RawResponse {
    pub final_url: url::Url,
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
    pub truncated: bool,
}

pub async fn fetch_raw(
    address: &str,
    accept: &str,
    max_bytes: usize,
    allowed: fn(&str) -> bool,
) -> Result<RawResponse, String> {
    fetch_raw_with_options(address, accept, max_bytes, TIMEOUT, false, allowed).await
}

pub async fn fetch_raw_with_options(
    address: &str,
    accept: &str,
    max_bytes: usize,
    timeout: Duration,
    stop_after_head: bool,
    allowed: fn(&str) -> bool,
) -> Result<RawResponse, String> {
    let mut current = url::Url::parse(address.trim()).map_err(|_| "invalid_url".to_string())?;
    let client = shared_client()?;
    for _ in 0..=MAX_REDIRECTS {
        check_url_public_literal(&current)?;
        let response = client
            .get(current.clone())
            .timeout(timeout)
            .header("Accept", accept)
            .send()
            .await
            .map_err(|error| {
                if is_private_error(&error) {
                    "private_address".to_string()
                } else if error.is_timeout() {
                    "fetch_timeout".to_string()
                } else {
                    "fetch_failed".to_string()
                }
            })?;
        let status = response.status();
        if status.is_redirection() {
            let location = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|value| value.to_str().ok())
                .ok_or_else(|| "fetch_failed".to_string())?;
            current = current
                .join(location)
                .map_err(|_| "invalid_url".to_string())?;
            continue;
        }
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !allowed(&content_type) {
            return Err("unsupported_content".into());
        }
        let check_head = stop_after_head
            && (content_type.contains("text/html") || content_type.contains("application/xhtml"));
        let mut body = Vec::new();
        let mut truncated = false;
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|_| "fetch_failed".to_string())?;
            let room = max_bytes - body.len();
            if chunk.len() >= room {
                body.extend_from_slice(&chunk[..room]);
                truncated = true;
                break;
            }
            let scan_from = body.len().saturating_sub(6);
            body.extend_from_slice(&chunk);
            if check_head && contains_head_end(&body[scan_from..]) {
                break;
            }
        }
        return Ok(RawResponse {
            final_url: current,
            status: status.as_u16(),
            content_type,
            body,
            truncated,
        });
    }
    Err("too_many_redirects".into())
}

pub async fn host_resolves_public(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    match tokio::net::lookup_host((host, 443)).await {
        Ok(mut addresses) => addresses.all(|address| is_public(address.ip())),
        Err(_) => true,
    }
}

pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => public_v4(v4),
            None => public_v6(v6),
        },
    }
}

fn public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || a == 0
        || (a == 100 && (64..128).contains(&b))
        || (a == 198 && (18..20).contains(&b))
        || a >= 240)
}

fn public_v6(ip: Ipv6Addr) -> bool {
    let first = ip.segments()[0];
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (first & 0xfe00) == 0xfc00
        || (first & 0xffc0) == 0xfe80
        || first == 0x2001 && ip.segments()[1] == 0x0db8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_and_special_addresses_are_refused() {
        for address in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fc00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(
                !is_public(address.parse().unwrap()),
                "{address} should be refused"
            );
        }
        for address in ["93.184.216.34", "1.1.1.1", "2606:4700:4700::1111"] {
            assert!(
                is_public(address.parse().unwrap()),
                "{address} should be allowed"
            );
        }
    }

    #[tokio::test]
    async fn a_server_host_on_a_private_address_is_refused() {
        for host in ["localhost", "127.0.0.1", "192.168.1.20", "[::1]"] {
            assert!(
                !host_resolves_public(host).await,
                "{host} should be refused"
            );
        }
        assert!(host_resolves_public("1.1.1.1").await);
    }

    async fn fetch(address: &str) -> Result<RawResponse, String> {
        fetch_raw(address, "*/*", 1024, |_| true).await
    }

    #[tokio::test]
    async fn addresses_outside_http_and_local_hosts_never_connect() {
        assert_eq!(
            fetch("file:///etc/passwd").await.err().as_deref(),
            Some("invalid_url")
        );
        assert_eq!(
            fetch("http://user:pw@example.com/").await.err().as_deref(),
            Some("invalid_url")
        );
        assert_eq!(
            fetch("http://127.0.0.1:8081/health").await.err().as_deref(),
            Some("private_address")
        );
        assert_eq!(
            fetch("http://localhost/").await.err().as_deref(),
            Some("private_address")
        );
    }
}
