//! Network-layer `SiteBlocks` and SSRF guard for Misty's CEF browser.
//!
//! Enforced directly inside CEF's `ResourceRequestHandler::on_before_resource_load`
//! and Misty's Scoped CDP Proxy so even raw `Page.navigate` or `Runtime.evaluate(fetch(...))`
//! cannot bypass blocked banking/sensitive domains or reach private cloud metadata endpoints.

use ipnet::{Ipv4Net, Ipv6Net};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Mutex;
use url::Url;

const SENSITIVE_TLDS: &[&str] = &["bank", "insurance", "xxx", "adult", "porn", "sex"];

const SENSITIVE_DOMAINS: &[&str] = &[
    "chase.com",
    "bankofamerica.com",
    "wellsfargo.com",
    "citi.com",
    "citibank.com",
    "usbank.com",
    "capitalone.com",
    "pnc.com",
    "truist.com",
    "tdbank.com",
    "schwab.com",
    "fidelity.com",
    "vanguard.com",
    "etrade.com",
    "robinhood.com",
    "interactivebrokers.com",
    "ally.com",
    "discover.com",
    "americanexpress.com",
    "sofi.com",
    "chime.com",
    "hsbc.com",
    "barclays.co.uk",
    "lloydsbank.com",
    "natwest.com",
    "santander.com",
    "rbc.com",
    "td.com",
    "scotiabank.com",
    "bmo.com",
    "cibc.com",
    "ing.com",
    "revolut.com",
    "monzo.com",
    "n26.com",
    "wise.com",
    "paypal.com",
    "venmo.com",
    "cash.app",
    "zellepay.com",
    "stripe.com",
    "square.com",
    "squareup.com",
    "adyen.com",
    "braintreegateway.com",
    "braintreepayments.com",
    "checkout.com",
    "klarna.com",
    "affirm.com",
    "afterpay.com",
    "worldpay.com",
    "payoneer.com",
    "skrill.com",
    "neteller.com",
    "westernunion.com",
    "remitly.com",
    "mercury.com",
    "brex.com",
    "ramp.com",
    "coinbase.com",
    "binance.com",
    "binance.us",
    "kraken.com",
    "crypto.com",
    "gemini.com",
    "bitstamp.net",
    "kucoin.com",
    "okx.com",
    "bybit.com",
    "bitfinex.com",
    "blockchain.com",
    "metamask.io",
    "uniswap.org",
    "opensea.io",
    "phantom.app",
    "pornhub.com",
    "xvideos.com",
    "xnxx.com",
    "xhamster.com",
    "onlyfans.com",
    "chaturbate.com",
    "redtube.com",
    "youporn.com",
];

const METADATA_HOSTS: &[&str] = &[
    "metadata.google.internal",
    "metadata.goog",
    "instance-data",
    "metadata.azure.com",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BlockDecision {
    Allow,
    Block {
        reason: String,
        category: BlockCategory,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BlockCategory {
    Scheme,
    SensitiveDomain,
    UserBlockedSite,
    SsrfPrivateNetwork,
    InternalChromeUrl,
}

#[derive(Debug, Clone, Default)]
pub struct NetworkPolicy {
    /// Additional domains explicitly blocked by the user.
    pub blocked_sites: HashSet<String>,
    /// Origins explicitly allowed for local dev preview (e.g. `http://localhost:3000`).
    pub allowed_local_origins: HashSet<String>,
    /// Whether sensitive banking/crypto/adult domains are blocked for agents.
    pub block_sensitive_for_agents: bool,
    /// Whether private-network / cloud-metadata SSRF targets are blocked for agents.
    pub block_ssrf_for_agents: bool,
}

pub struct NetworkGuard {
    policy: Mutex<NetworkPolicy>,
    blocked_v4: Vec<Ipv4Net>,
    blocked_v6: Vec<Ipv6Net>,
}

impl Default for NetworkGuard {
    fn default() -> Self {
        let blocked_v4 = [
            "0.0.0.0/8",
            "10.0.0.0/8",
            "100.64.0.0/10",
            "127.0.0.0/8",
            "169.254.0.0/16",
            "172.16.0.0/12",
            "192.0.0.0/24",
            "192.168.0.0/16",
            "198.18.0.0/15",
            "224.0.0.0/4",
            "240.0.0.0/4",
        ]
        .into_iter()
        .filter_map(|cidr| cidr.parse::<Ipv4Net>().ok())
        .collect();

        let blocked_v6 = [
            "::/128",
            "::1/128",
            "fc00::/7",
            "fe80::/10",
            "ff00::/8",
            "::ffff:0:0/96",
        ]
        .into_iter()
        .filter_map(|cidr| cidr.parse::<Ipv6Net>().ok())
        .collect();

        Self {
            policy: Mutex::new(NetworkPolicy {
                blocked_sites: HashSet::new(),
                allowed_local_origins: HashSet::new(),
                block_sensitive_for_agents: true,
                block_ssrf_for_agents: true,
            }),
            blocked_v4,
            blocked_v6,
        }
    }
}

impl NetworkGuard {
    pub fn set_user_blocked_sites(&self, sites: impl IntoIterator<Item = String>) {
        if let Ok(mut policy) = self.policy.lock() {
            policy.blocked_sites = sites
                .into_iter()
                .filter_map(|s| normalize_domain(&s))
                .collect();
        }
    }

    pub fn allow_local_preview_origin(&self, origin: &str) {
        if let Ok(url) = Url::parse(origin) {
            if matches!(url.scheme(), "http" | "https") {
                if let Ok(mut policy) = self.policy.lock() {
                    policy
                        .allowed_local_origins
                        .insert(url.origin().ascii_serialization());
                }
            }
        }
    }

    pub fn revoke_local_preview_origin(&self, origin: &str) {
        if let Ok(url) = Url::parse(origin) {
            if let Ok(mut policy) = self.policy.lock() {
                policy
                    .allowed_local_origins
                    .remove(&url.origin().ascii_serialization());
            }
        }
    }

    /// Evaluate whether a URL is allowed for an agent-initiated navigation/request
    /// (`is_agent = true`) or a human-initiated navigation (`is_agent = false`).
    pub fn check_url(&self, raw_url: &str, is_agent: bool) -> BlockDecision {
        self.check_url_inner(
            raw_url,
            is_agent,
            None::<fn(&str, u16) -> Result<Vec<IpAddr>, String>>,
        )
    }

    /// Evaluate whether a URL is allowed AND perform live DNS resolution on non-IP
    /// hostnames for agent requests so DNS rebinding to private/loopback/metadata IPs
    /// is blocked immediately at request time.
    pub fn check_url_with_dns(&self, raw_url: &str, is_agent: bool) -> BlockDecision {
        self.check_url_with_resolver(raw_url, is_agent, resolve_host_ips)
    }

    /// Evaluate a URL with a caller-provided DNS resolver (closes DNS rebinding gap
    /// both live and in deterministic tests).
    pub fn check_url_with_resolver<F>(
        &self,
        raw_url: &str,
        is_agent: bool,
        resolver: F,
    ) -> BlockDecision
    where
        F: FnOnce(&str, u16) -> Result<Vec<IpAddr>, String>,
    {
        self.check_url_inner(raw_url, is_agent, Some(resolver))
    }

    fn check_url_inner<F>(
        &self,
        raw_url: &str,
        is_agent: bool,
        resolver: Option<F>,
    ) -> BlockDecision
    where
        F: FnOnce(&str, u16) -> Result<Vec<IpAddr>, String>,
    {
        let trimmed = raw_url.trim();
        if trimmed == "about:blank" {
            return BlockDecision::Allow;
        }

        let Ok(url) = Url::parse(trimmed) else {
            return BlockDecision::Block {
                reason: "Invalid URL.".to_owned(),
                category: BlockCategory::Scheme,
            };
        };

        let scheme = url.scheme();
        if is_agent {
            if matches!(
                scheme,
                "chrome" | "chrome-extension" | "devtools" | "file" | "view-source" | "javascript"
            ) {
                return BlockDecision::Block {
                    reason: format!("Agents cannot navigate to `{scheme}:` URLs."),
                    category: BlockCategory::InternalChromeUrl,
                };
            }
            if !matches!(scheme, "http" | "https") {
                return BlockDecision::Block {
                    reason: format!("Unsupported scheme `{scheme}` for agent navigation."),
                    category: BlockCategory::Scheme,
                };
            }
        } else if !matches!(
            scheme,
            "http" | "https" | "chrome" | "chrome-extension" | "about" | "blob" | "data"
        ) {
            return BlockDecision::Block {
                reason: format!("Unsupported browser scheme `{scheme}`."),
                category: BlockCategory::Scheme,
            };
        }

        if !matches!(scheme, "http" | "https") {
            return BlockDecision::Allow;
        }

        let Some(host) = url.host_str() else {
            return BlockDecision::Block {
                reason: "URL is missing a host.".to_owned(),
                category: BlockCategory::Scheme,
            };
        };

        let host_lower = host.trim_end_matches('.').to_ascii_lowercase();
        let origin = url.origin().ascii_serialization();

        let policy = match self.policy.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => {
                return BlockDecision::Block {
                    reason: "Network guard unavailable.".to_owned(),
                    category: BlockCategory::SsrfPrivateNetwork,
                };
            }
        };

        // Always allow explicitly authorized local preview origins (e.g. dev server).
        let is_allowed_local = policy.allowed_local_origins.contains(&origin);

        if is_agent && policy.block_ssrf_for_agents && !is_allowed_local {
            if let Some(reason) = self.check_ssrf_host(&host_lower) {
                return BlockDecision::Block {
                    reason,
                    category: BlockCategory::SsrfPrivateNetwork,
                };
            }
            // Live DNS-rebinding check: resolve non-IP hostnames and reject if ANY IP is private/metadata.
            let bare = host_lower
                .strip_prefix('[')
                .and_then(|s| s.strip_suffix(']'))
                .unwrap_or(&host_lower);
            if bare.parse::<IpAddr>().is_err() {
                if let Some(resolve) = resolver {
                    let port = url.port_or_known_default().unwrap_or(443);
                    match resolve(bare, port) {
                        Ok(ips) => {
                            for ip in ips {
                                if self.is_blocked_ip(ip) {
                                    return BlockDecision::Block {
                                        reason: format!(
                                            "Host `{host_lower}` resolved to private/reserved IP `{ip}` (DNS rebinding blocked)."
                                        ),
                                        category: BlockCategory::SsrfPrivateNetwork,
                                    };
                                }
                            }
                        }
                        Err(err) => {
                            return BlockDecision::Block {
                                reason: format!(
                                    "DNS resolution failed for `{host_lower}` (failing closed): {err}"
                                ),
                                category: BlockCategory::SsrfPrivateNetwork,
                            };
                        }
                    }
                }
            }
        }

        if is_agent && policy.block_sensitive_for_agents {
            if let Some(tld) = host_lower.rsplit('.').next() {
                if SENSITIVE_TLDS.contains(&tld) {
                    return BlockDecision::Block {
                        reason: format!("Sensitive TLD `.{tld}` is blocked for agents."),
                        category: BlockCategory::SensitiveDomain,
                    };
                }
            }
            for domain in SENSITIVE_DOMAINS {
                if domain_matches(&host_lower, domain) {
                    return BlockDecision::Block {
                        reason: format!("Sensitive site `{domain}` is blocked for agents."),
                        category: BlockCategory::SensitiveDomain,
                    };
                }
            }
        }

        for blocked in &policy.blocked_sites {
            if domain_matches(&host_lower, blocked) {
                return BlockDecision::Block {
                    reason: format!("Site `{blocked}` is blocked by user policy."),
                    category: BlockCategory::UserBlockedSite,
                };
            }
        }

        BlockDecision::Allow
    }

    /// Check if an already-resolved IP address is private/loopback/metadata (for DNS rebinding protection).
    pub fn is_blocked_ip(&self, ip: IpAddr) -> bool {
        match ip {
            IpAddr::V4(v4) => self.is_blocked_v4(v4),
            IpAddr::V6(v6) => self.is_blocked_v6(v6),
        }
    }

    fn is_blocked_v4(&self, ip: Ipv4Addr) -> bool {
        self.blocked_v4.iter().any(|net| net.contains(&ip))
    }

    fn is_blocked_v6(&self, ip: Ipv6Addr) -> bool {
        if let Some(v4) = ip.to_ipv4_mapped() {
            return self.is_blocked_v4(v4);
        }
        self.blocked_v6.iter().any(|net| net.contains(&ip))
    }

    fn check_ssrf_host(&self, host_lower: &str) -> Option<String> {
        if host_lower == "localhost"
            || host_lower.ends_with(".localhost")
            || host_lower.ends_with(".local")
            || host_lower.ends_with(".internal")
            || METADATA_HOSTS.contains(&host_lower)
        {
            return Some(format!(
                "Private or cloud-metadata host `{host_lower}` is blocked for agents."
            ));
        }

        // Strip IPv6 brackets if present
        let bare = host_lower
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .unwrap_or(host_lower);

        if let Ok(ip) = bare.parse::<IpAddr>() {
            if self.is_blocked_ip(ip) {
                return Some(format!(
                    "Private/reserved IP `{ip}` is blocked for agents (SSRF protection)."
                ));
            }
        }

        None
    }
}

/// Live OS DNS resolution used by `check_url_with_dns` to block DNS rebinding.
pub fn resolve_host_ips(host: &str, port: u16) -> Result<Vec<IpAddr>, String> {
    use std::net::ToSocketAddrs;
    let ips: Vec<IpAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .map(|addr| addr.ip())
        .collect();
    if ips.is_empty() {
        return Err("no addresses returned".to_owned());
    }
    Ok(ips)
}

pub fn normalize_domain(raw: &str) -> Option<String> {
    let site = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    let host = site
        .strip_prefix("https://")
        .or_else(|| site.strip_prefix("http://"))
        .unwrap_or(&site)
        .split(['/', '?', '#'])
        .next()?
        .trim_start_matches("*.")
        .trim_start_matches("www.");
    let valid = host.len() <= 253
        && host.contains('.')
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        });
    valid.then(|| host.to_owned())
}

fn domain_matches(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_sensitive_and_ssrf_for_agents() {
        let guard = NetworkGuard::default();

        assert!(matches!(
            guard.check_url("https://www.chase.com/login", true),
            BlockDecision::Block {
                category: BlockCategory::SensitiveDomain,
                ..
            }
        ));
        assert!(matches!(
            guard.check_url("http://169.254.169.254/latest/meta-data/", true),
            BlockDecision::Block {
                category: BlockCategory::SsrfPrivateNetwork,
                ..
            }
        ));
        assert!(matches!(
            guard.check_url("http://127.0.0.1:8080/admin", true),
            BlockDecision::Block {
                category: BlockCategory::SsrfPrivateNetwork,
                ..
            }
        ));
        assert!(matches!(
            guard.check_url("chrome://extensions", true),
            BlockDecision::Block {
                category: BlockCategory::InternalChromeUrl,
                ..
            }
        ));
        assert_eq!(
            guard.check_url("https://github.com/misty-org/misty", true),
            BlockDecision::Allow
        );
    }

    #[test]
    fn allows_human_chrome_urls_and_explicit_local_preview() {
        let guard = NetworkGuard::default();
        assert_eq!(
            guard.check_url("chrome://extensions", false),
            BlockDecision::Allow
        );
        assert_eq!(
            guard.check_url("https://www.chase.com", false),
            BlockDecision::Allow
        );

        guard.allow_local_preview_origin("http://localhost:5173");
        assert_eq!(
            guard.check_url("http://localhost:5173/dashboard", true),
            BlockDecision::Allow
        );
        guard.revoke_local_preview_origin("http://localhost:5173");
        assert!(matches!(
            guard.check_url("http://localhost:5173/dashboard", true),
            BlockDecision::Block {
                category: BlockCategory::SsrfPrivateNetwork,
                ..
            }
        ));
    }

    #[test]
    fn blocks_ipv6_mapped_private_ips() {
        let guard = NetworkGuard::default();
        let mapped: IpAddr = "::ffff:10.0.0.1".parse().unwrap();
        assert!(guard.is_blocked_ip(mapped));
        let public: IpAddr = "8.8.8.8".parse().unwrap();
        assert!(!guard.is_blocked_ip(public));
    }

    #[test]
    fn blocks_dns_rebinding_and_payment_processors() {
        let guard = NetworkGuard::default();
        let rebind = |_host: &str, _port: u16| Ok(vec!["127.0.0.1".parse().unwrap()]);
        assert!(matches!(
            guard.check_url_with_resolver("https://rebind.attacker.example/secret", true, rebind),
            BlockDecision::Block {
                category: BlockCategory::SsrfPrivateNetwork,
                ..
            }
        ));
        let rebind_meta = |_host: &str, _port: u16| Ok(vec!["169.254.169.254".parse().unwrap()]);
        assert!(matches!(
            guard.check_url_with_resolver("https://meta.attacker.example/", true, rebind_meta),
            BlockDecision::Block {
                category: BlockCategory::SsrfPrivateNetwork,
                ..
            }
        ));
        let dns_err = |_host: &str, _port: u16| Err("NXDOMAIN".to_owned());
        assert!(matches!(
            guard.check_url_with_resolver("https://unresolvable.invalid/", true, dns_err),
            BlockDecision::Block {
                category: BlockCategory::SsrfPrivateNetwork,
                ..
            }
        ));
        let public = |_host: &str, _port: u16| Ok(vec!["93.184.216.34".parse().unwrap()]);
        assert_eq!(
            guard.check_url_with_resolver("https://example.org/docs", true, public),
            BlockDecision::Allow
        );
        for payment_url in [
            "https://checkout.stripe.com/pay",
            "https://squareup.com/dashboard",
            "https://adyen.com/checkout",
            "https://www.paypal.com/checkoutnow",
        ] {
            assert!(matches!(
                guard.check_url_with_resolver(payment_url, true, public),
                BlockDecision::Block {
                    category: BlockCategory::SensitiveDomain,
                    ..
                }
            ));
        }
    }
}
