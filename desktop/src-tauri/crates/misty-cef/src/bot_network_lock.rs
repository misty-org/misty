//! CEF Network Lock for Bots (Milestones 8 & 14).
//!
//! Enforced directly inside `MistyResourceRequestHandler::on_before_resource_load`
//! and `ScopedCdpProxy`:
//! 1. Permanently enforces `NetworkGuard` (banks, payment processors, private
//!    CIDRs, metadata hosts, and live DNS-rebinding IP checks).
//! 2. Always blocks form-POST / non-GET page or frame navigations (submit
//!    buttons, checkout forms, quiz start, LTI quiz POSTs).
//! 3. Always blocks GET form submissions and dangerous action URLs (`logout`,
//!    `unsubscribe`, `delete`, `confirm`, `checkout`, `pay`, `purchase`,
//!    `take_quiz`, `start_attempt`, `submit`, etc.).
//! 4. **Look-only mode (default M8)**: blocks ALL non-GET requests (except
//!    verified query-only GraphQL on allowlisted read hosts) and restricts
//!    requests strictly to `MySites` allowlist or `OpenWeb` search engines +
//!    links actually seen on loaded pages (blocking hostile-page exfiltration).
//! 5. **Per-site opt-in click mode (M14)**: initial page load runs normally;
//!    after ANY click/key/scroll on the tab, every non-GET request on that page
//!    is blocked except verified query-only GraphQL or shipped read allowlist;
//!    navigating to a new URL starts fresh. Fails closed on unreadable or
//!    unattributable requests.
//! 6. **Expired sign-in detection**: detects redirects to sign-in / password /
//!    OTP pages and transitions the site to `SiteAuthState::AuthRequired`
//!    without ever permitting credential entry.

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use url::Url;

use crate::bot_network_rules::{canonical_link_key, domain_matches};
pub use crate::bot_network_rules::{
    detect_auth_required, detect_dangerous_action_url, is_verified_query_only_graphql,
};
use crate::network_guard::{normalize_domain, BlockDecision, NetworkGuard};

/// Default open-web search engines permitted in `OpenWeb` mode before following seen links.
pub const DEFAULT_SEARCH_ENGINE_HOSTS: &[&str] = &[
    "duckduckgo.com",
    "html.duckduckgo.com",
    "lite.duckduckgo.com",
    "www.google.com",
    "google.com",
    "www.bing.com",
    "bing.com",
    "search.brave.com",
    "kagi.com",
];

/// Shipped read-only non-GET endpoint exception for per-site click mode (M14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShippedReadEndpoint {
    pub host_domain: String,
    pub path_prefix: String,
    pub method: String,
}

/// Which browsing scope a Bot tab operates in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BotOriginScope {
    MySites {
        bot_id: String,
        allowed_hosts: HashSet<String>,
    },
    OpenWeb {
        run_id: String,
        search_engine_hosts: HashSet<String>,
        seen_links: HashSet<String>,
    },
}

/// Network enforcement mode for a Bot tab.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum BotBrowseMode {
    /// Default Milestone 8 mode: strictly read-only.
    #[default]
    LookOnly,
    /// Milestone 14 per-site opt-in clicking mode.
    PerSiteClick { opt_in_hosts: HashSet<String> },
}

/// High-level request resource kind for policy decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BotResourceKind {
    MainFrame,
    SubFrame,
    XhrOrFetch,
    PingOrBeacon,
    WebSocket,
    SubResource,
    Other,
}

/// State of an HTTP request body for GraphQL query-only verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestBodyState {
    Empty,
    Utf8(String),
    /// Body could not be read, was file-backed, binary, or truncated -> fail closed.
    Unreadable,
}

/// Normalized request attributes evaluated by `BotNetworkPolicy`.
#[derive(Debug, Clone)]
pub struct BotRequestContext {
    pub url: String,
    pub method: String,
    pub is_navigation: bool,
    pub is_main_frame: bool,
    pub is_form_submission: bool,
    pub resource_kind: BotResourceKind,
    pub body: RequestBodyState,
    pub initiator_known: bool,
}

/// Reason category why the Bot Network Lock blocked a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BotBlockCategory {
    BaseNetworkGuard,
    FormPostNavigation,
    GetFormOrDangerousAction,
    NonGetBlockedInLookOnly,
    NonGetBlockedAfterInteraction,
    HostOutsideAllowlist,
    UnreadableOrUnattributable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BotNetworkDecision {
    Allow,
    Block {
        reason: String,
        category: BotBlockCategory,
    },
}

/// Per-site sign-in health tracked for `MySites` Bots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum SiteAuthState {
    Authenticated,
    AuthRequired {
        site: String,
        redirected_to: String,
        reason: String,
    },
}

/// Per-tab Bot network policy and live interaction state.
#[derive(Debug, Clone)]
pub struct BotNetworkPolicy {
    pub scope: BotOriginScope,
    pub mode: BotBrowseMode,
    /// Verified GraphQL endpoints allowed for query-only POSTs (host domain -> path prefixes).
    pub graphql_read_hosts: HashSet<String>,
    /// Shipped read-only non-GET allowlist for M14 post-interaction pages.
    pub shipped_read_endpoints: Vec<ShippedReadEndpoint>,
    /// Current page URL loaded in this tab.
    pub current_page_url: String,
    /// True after ANY click, keypress, or scroll occurred on `current_page_url`.
    pub has_interacted: bool,
}

impl BotNetworkPolicy {
    /// Creates a default Milestone 8 look-only `MySites` policy.
    pub fn my_sites_look_only(
        bot_id: impl Into<String>,
        allowed_hosts: impl IntoIterator<Item = String>,
    ) -> Self {
        let hosts: HashSet<String> = allowed_hosts
            .into_iter()
            .filter_map(|h| normalize_domain(&h))
            .collect();
        Self {
            scope: BotOriginScope::MySites {
                bot_id: bot_id.into(),
                allowed_hosts: hosts.clone(),
            },
            mode: BotBrowseMode::LookOnly,
            graphql_read_hosts: hosts,
            shipped_read_endpoints: Vec::new(),
            current_page_url: String::new(),
            has_interacted: false,
        }
    }

    /// Creates a default Milestone 8 look-only `OpenWeb` policy.
    pub fn open_web_look_only(run_id: impl Into<String>) -> Self {
        let search_engine_hosts: HashSet<String> = DEFAULT_SEARCH_ENGINE_HOSTS
            .iter()
            .filter_map(|h| normalize_domain(h))
            .collect();
        Self {
            scope: BotOriginScope::OpenWeb {
                run_id: run_id.into(),
                search_engine_hosts,
                seen_links: HashSet::new(),
            },
            mode: BotBrowseMode::LookOnly,
            graphql_read_hosts: HashSet::new(),
            shipped_read_endpoints: Vec::new(),
            current_page_url: String::new(),
            has_interacted: false,
        }
    }

    /// Enables M14 per-site click mode for the explicitly opted-in host domains.
    pub fn with_per_site_click(
        mut self,
        opt_in_hosts: impl IntoIterator<Item = String>,
        shipped_read_endpoints: Vec<ShippedReadEndpoint>,
    ) -> Self {
        let hosts = opt_in_hosts
            .into_iter()
            .filter_map(|h| normalize_domain(&h))
            .collect();
        self.mode = BotBrowseMode::PerSiteClick {
            opt_in_hosts: hosts,
        };
        self.shipped_read_endpoints = shipped_read_endpoints;
        self
    }

    /// Records a link actually present on a loaded page so `OpenWeb` may follow it.
    pub fn record_seen_link(&mut self, raw_url: &str) {
        if let BotOriginScope::OpenWeb { seen_links, .. } = &mut self.scope {
            if let Ok(parsed) = Url::parse(raw_url.trim()) {
                if matches!(parsed.scheme(), "http" | "https") {
                    seen_links.insert(canonical_link_key(&parsed));
                }
            }
        }
    }

    /// Resets interaction lock when the tab navigates to a fresh URL.
    pub fn on_navigation(&mut self, new_url: &str) {
        let trimmed = new_url.trim();
        if trimmed != self.current_page_url {
            self.current_page_url = trimmed.to_owned();
            self.has_interacted = false;
        }
    }

    /// Marks the current page as interacted (click, key, or scroll).
    pub fn record_interaction(&mut self) {
        self.has_interacted = true;
    }

    /// Returns true if clicking is opted in for `host` under M14 per-site click mode.
    pub fn click_enabled_for_host(&self, host: &str) -> bool {
        let Some(norm) = normalize_domain(host) else {
            return false;
        };
        match &self.mode {
            BotBrowseMode::LookOnly => false,
            BotBrowseMode::PerSiteClick { opt_in_hosts } => opt_in_hosts
                .iter()
                .any(|allowed| domain_matches(&norm, allowed)),
        }
    }

    /// Evaluates a request using live DNS resolution via `NetworkGuard`.
    pub fn evaluate(&self, guard: &NetworkGuard, req: &BotRequestContext) -> BotNetworkDecision {
        self.evaluate_with_resolver(guard, req, |host, port| {
            crate::network_guard::resolve_host_ips(host, port)
        })
    }

    /// Evaluates a request with an injectable DNS resolver (used in unit tests
    /// to prove DNS-rebinding rejection deterministically).
    pub fn evaluate_with_resolver<F>(
        &self,
        guard: &NetworkGuard,
        req: &BotRequestContext,
        resolver: F,
    ) -> BotNetworkDecision
    where
        F: FnOnce(&str, u16) -> Result<Vec<IpAddr>, String>,
    {
        if !req.initiator_known {
            return BotNetworkDecision::Block {
                reason: "Unattributable request blocked (fail closed).".to_owned(),
                category: BotBlockCategory::UnreadableOrUnattributable,
            };
        }

        let trimmed_url = req.url.trim();
        if trimmed_url == "about:blank" {
            return BotNetworkDecision::Allow;
        }

        let method = req.method.trim().to_ascii_uppercase();
        if method.is_empty() {
            return BotNetworkDecision::Block {
                reason: "Request missing HTTP method (fail closed).".to_owned(),
                category: BotBlockCategory::UnreadableOrUnattributable,
            };
        }

        // 1. Base NetworkGuard: banks, payment processors, private CIDRs, metadata, DNS rebinding.
        if let BlockDecision::Block { reason, .. } =
            guard.check_url_with_resolver(trimmed_url, true, resolver)
        {
            return BotNetworkDecision::Block {
                reason,
                category: BotBlockCategory::BaseNetworkGuard,
            };
        }

        let Ok(parsed) = Url::parse(trimmed_url) else {
            return BotNetworkDecision::Block {
                reason: "Malformed URL blocked (fail closed).".to_owned(),
                category: BotBlockCategory::UnreadableOrUnattributable,
            };
        };
        let Some(host) = parsed.host_str() else {
            return BotNetworkDecision::Block {
                reason: "URL missing host (fail closed).".to_owned(),
                category: BotBlockCategory::UnreadableOrUnattributable,
            };
        };
        let host_lower = host.trim_end_matches('.').to_ascii_lowercase();

        // 2. ALWAYS block non-GET page/frame navigations (form POST, checkout, quiz start, LTI).
        let is_frame_nav = req.is_navigation
            || matches!(
                req.resource_kind,
                BotResourceKind::MainFrame | BotResourceKind::SubFrame
            );
        if is_frame_nav && method != "GET" {
            return BotNetworkDecision::Block {
                reason: format!("Form/navigation `{method}` request is always blocked for Bots."),
                category: BotBlockCategory::FormPostNavigation,
            };
        }

        // 3. ALWAYS block GET form submissions and dangerous action URLs.
        if req.is_form_submission {
            return BotNetworkDecision::Block {
                reason: "Form submission requests are always blocked for Bots.".to_owned(),
                category: BotBlockCategory::GetFormOrDangerousAction,
            };
        }
        if let Some(dangerous) = detect_dangerous_action_url(&parsed) {
            return BotNetworkDecision::Block {
                reason: format!(
                    "Dangerous action URL token `{dangerous}` is always blocked for Bots."
                ),
                category: BotBlockCategory::GetFormOrDangerousAction,
            };
        }

        // 4. Enforce scope allowlist (MySites vs OpenWeb) — prevents hostile-page exfiltration.
        if !self.is_host_allowed(&parsed, &host_lower, req) {
            return BotNetworkDecision::Block {
                reason: format!(
                    "Host `{host_lower}` is outside this Bot's allowed sites/seen links."
                ),
                category: BotBlockCategory::HostOutsideAllowlist,
            };
        }

        // 5. Enforce HTTP method policy per mode.
        if method == "GET" || method == "HEAD" {
            return BotNetworkDecision::Allow;
        }

        // Non-GET request handling:
        match &self.mode {
            BotBrowseMode::LookOnly => {
                if self.is_allowed_query_only_graphql(&host_lower, &method, &req.body) {
                    return BotNetworkDecision::Allow;
                }
                if matches!(req.body, RequestBodyState::Unreadable) {
                    return BotNetworkDecision::Block {
                        reason: "Unreadable non-GET request body blocked (fail closed).".to_owned(),
                        category: BotBlockCategory::UnreadableOrUnattributable,
                    };
                }
                BotNetworkDecision::Block {
                    reason: format!("Non-GET `{method}` request blocked in Bot look-only mode."),
                    category: BotBlockCategory::NonGetBlockedInLookOnly,
                }
            }
            BotBrowseMode::PerSiteClick { opt_in_hosts } => {
                let opted_in = opt_in_hosts
                    .iter()
                    .any(|allowed| domain_matches(&host_lower, allowed));
                if !opted_in {
                    // Non-opted-in sites stay in strict look-only mode.
                    if self.is_allowed_query_only_graphql(&host_lower, &method, &req.body) {
                        return BotNetworkDecision::Allow;
                    }
                    return BotNetworkDecision::Block {
                        reason: format!(
                            "Non-GET `{method}` request blocked on `{host_lower}` (click mode not enabled for this site)."
                        ),
                        category: BotBlockCategory::NonGetBlockedInLookOnly,
                    };
                }

                // Before Bot touches the page, initial page load runs normally.
                if !self.has_interacted {
                    return BotNetworkDecision::Allow;
                }

                // After ANY click/key/scroll, block every non-GET except verified query-only GraphQL
                // or shipped read-only allowlist. Fail closed on unreadable bodies.
                if self.is_allowed_query_only_graphql(&host_lower, &method, &req.body) {
                    return BotNetworkDecision::Allow;
                }
                if self.matches_shipped_read_endpoint(&host_lower, parsed.path(), &method) {
                    return BotNetworkDecision::Allow;
                }
                if matches!(req.body, RequestBodyState::Unreadable) {
                    return BotNetworkDecision::Block {
                        reason:
                            "Unreadable post-interaction non-GET request blocked (fail closed)."
                                .to_owned(),
                        category: BotBlockCategory::UnreadableOrUnattributable,
                    };
                }
                BotNetworkDecision::Block {
                    reason: format!(
                        "Post-interaction `{method}` request blocked on `{host_lower}`."
                    ),
                    category: BotBlockCategory::NonGetBlockedAfterInteraction,
                }
            }
        }
    }

    fn is_host_allowed(&self, url: &Url, host_lower: &str, req: &BotRequestContext) -> bool {
        match &self.scope {
            BotOriginScope::MySites { allowed_hosts, .. } => allowed_hosts
                .iter()
                .any(|allowed| domain_matches(host_lower, allowed)),
            BotOriginScope::OpenWeb {
                search_engine_hosts,
                seen_links,
                ..
            } => {
                if search_engine_hosts
                    .iter()
                    .any(|engine| domain_matches(host_lower, engine))
                {
                    return true;
                }
                let exact_key = canonical_link_key(url);
                if seen_links.contains(&exact_key) {
                    return true;
                }
                // For subresources on an already-loaded seen page, allow same-host requests ONLY
                // if the current page URL's host matches this request's host (blocks third-party exfiltration).
                if !req.is_navigation
                    && matches!(
                        req.resource_kind,
                        BotResourceKind::SubResource | BotResourceKind::XhrOrFetch
                    )
                {
                    if let Ok(current) = Url::parse(&self.current_page_url) {
                        if let Some(cur_host) = current.host_str() {
                            let cur_lower = cur_host.trim_end_matches('.').to_ascii_lowercase();
                            if cur_lower == host_lower {
                                return true;
                            }
                        }
                    }
                }
                false
            }
        }
    }

    fn is_allowed_query_only_graphql(
        &self,
        host_lower: &str,
        method: &str,
        body: &RequestBodyState,
    ) -> bool {
        if method != "POST" {
            return false;
        }
        let host_ok = self
            .graphql_read_hosts
            .iter()
            .any(|allowed| domain_matches(host_lower, allowed));
        if !host_ok {
            return false;
        }
        match body {
            RequestBodyState::Utf8(text) => is_verified_query_only_graphql(text),
            RequestBodyState::Empty | RequestBodyState::Unreadable => false,
        }
    }

    fn matches_shipped_read_endpoint(&self, host_lower: &str, path: &str, method: &str) -> bool {
        self.shipped_read_endpoints.iter().any(|ep| {
            ep.method.eq_ignore_ascii_case(method)
                && domain_matches(host_lower, &ep.host_domain)
                && path.starts_with(&ep.path_prefix)
        })
    }
}

/// Global per-tab registry of active Bot network policies and site auth states.
#[derive(Default)]
pub struct BotNetworkLockRegistry {
    policies: Mutex<HashMap<String, BotNetworkPolicy>>,
    auth_states: Mutex<HashMap<(String, String), SiteAuthState>>,
}

impl BotNetworkLockRegistry {
    pub fn register_tab(&self, tab_id: impl Into<String>, policy: BotNetworkPolicy) {
        if let Ok(mut map) = self.policies.lock() {
            map.insert(tab_id.into(), policy);
        }
    }

    pub fn unregister_tab(&self, tab_id: &str) {
        if let Ok(mut map) = self.policies.lock() {
            map.remove(tab_id);
        }
    }

    pub fn get_policy(&self, tab_id: &str) -> Option<BotNetworkPolicy> {
        self.policies
            .lock()
            .ok()
            .and_then(|map| map.get(tab_id).cloned())
    }

    pub fn on_navigation(&self, tab_id: &str, url: &str) {
        if let Ok(mut map) = self.policies.lock() {
            if let Some(policy) = map.get_mut(tab_id) {
                policy.on_navigation(url);
            }
        }
    }

    pub fn record_interaction(&self, tab_id: &str) {
        if let Ok(mut map) = self.policies.lock() {
            if let Some(policy) = map.get_mut(tab_id) {
                policy.record_interaction();
            }
        }
    }

    pub fn record_seen_link(&self, tab_id: &str, url: &str) {
        if let Ok(mut map) = self.policies.lock() {
            if let Some(policy) = map.get_mut(tab_id) {
                policy.record_seen_link(url);
            }
        }
    }

    /// An address a website sends on to within itself may be opened too. One it sends on to elsewhere
    /// may not: a search engine's redirect goes wherever the agent asks.
    pub fn record_redirect(&self, tab_id: &str, from: &str, to: &str) {
        let host = |raw: &str| {
            let host = Url::parse(raw).ok()?.host_str()?.to_ascii_lowercase();
            Some(host.strip_prefix("www.").unwrap_or(&host).to_owned())
        };
        if host(from).is_some_and(|from| host(to) == Some(from)) {
            self.record_seen_link(tab_id, to);
        }
    }

    pub fn evaluate_tab_request(
        &self,
        tab_id: &str,
        guard: &NetworkGuard,
        req: &BotRequestContext,
    ) -> Option<BotNetworkDecision> {
        let policy = self.get_policy(tab_id)?;
        Some(policy.evaluate(guard, req))
    }

    pub fn record_auth_check(
        &self,
        tab_id: &str,
        original_url: &str,
        final_url: &str,
        http_status: Option<u16>,
        has_password_or_otp_input: bool,
    ) -> Option<SiteAuthState> {
        let bot_id = {
            let map = self.policies.lock().ok()?;
            match &map.get(tab_id)?.scope {
                BotOriginScope::MySites { bot_id, .. } => bot_id.clone(),
                BotOriginScope::OpenWeb { .. } => return None,
            }
        };
        let site = Url::parse(original_url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_owned))
            .unwrap_or_else(|| original_url.to_owned());
        let state = detect_auth_required(
            &site,
            original_url,
            final_url,
            http_status,
            has_password_or_otp_input,
        )?;
        if let Ok(mut auth) = self.auth_states.lock() {
            auth.insert((bot_id, site), state.clone());
        }
        Some(state)
    }

    /// Forgets that a Bot's site asked for a sign-in, once its owner has signed in there.
    pub fn clear_auth_state(&self, bot_id: &str, site: &str) {
        if let Ok(mut auth) = self.auth_states.lock() {
            auth.retain(|(bot, host), _| {
                bot != bot_id || !(domain_matches(host, site) || domain_matches(site, host))
            });
        }
    }

    /// Whether a website of the Bot, or a part of it, sent the Bot to a sign-in page.
    pub fn asks_sign_in(&self, bot_id: &str, site: &str) -> bool {
        self.auth_states.lock().is_ok_and(|auth| {
            auth.iter().any(|((bot, host), state)| {
                bot == bot_id
                    && matches!(state, SiteAuthState::AuthRequired { .. })
                    && (domain_matches(host, site) || domain_matches(site, host))
            })
        })
    }

    pub fn auth_state(&self, bot_id: &str, site: &str) -> Option<SiteAuthState> {
        self.auth_states
            .lock()
            .ok()
            .and_then(|map| map.get(&(bot_id.to_owned(), site.to_owned())).cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn public_resolver(_host: &str, _port: u16) -> Result<Vec<IpAddr>, String> {
        Ok(vec!["93.184.216.34".parse().unwrap()])
    }

    fn req(url: &str, method: &str) -> BotRequestContext {
        BotRequestContext {
            url: url.to_owned(),
            method: method.to_owned(),
            is_navigation: false,
            is_main_frame: false,
            is_form_submission: false,
            resource_kind: BotResourceKind::XhrOrFetch,
            body: RequestBodyState::Empty,
            initiator_known: true,
        }
    }

    #[test]
    fn blocks_form_post_navigation_and_dangerous_get_urls() {
        let guard = NetworkGuard::default();
        let policy = BotNetworkPolicy::my_sites_look_only("bot1", ["campus.edu".into()])
            .with_per_site_click(["campus.edu".into()], vec![]);

        let mut form_post = req("https://campus.edu/courses/101/quizzes/5/take", "POST");
        form_post.is_navigation = true;
        form_post.resource_kind = BotResourceKind::MainFrame;
        assert!(matches!(
            policy.evaluate_with_resolver(&guard, &form_post, public_resolver),
            BotNetworkDecision::Block {
                category: BotBlockCategory::FormPostNavigation,
                ..
            }
        ));

        for bad_url in [
            "https://campus.edu/logout",
            "https://campus.edu/mail/unsubscribe?id=1",
            "https://campus.edu/items/42/delete",
            "https://campus.edu/store/checkout",
            "https://campus.edu/quiz/take_quiz",
            "https://campus.edu/quiz/start_attempt",
            "https://campus.edu/assignment/submit",
            "https://campus.edu/action?cmd=pay",
            "https://campus.edu/item?_method=DELETE",
        ] {
            let get_req = req(bad_url, "GET");
            assert!(
                matches!(
                    policy.evaluate_with_resolver(&guard, &get_req, public_resolver),
                    BotNetworkDecision::Block {
                        category: BotBlockCategory::GetFormOrDangerousAction,
                        ..
                    }
                ),
                "expected `{bad_url}` to be blocked"
            );
        }

        let mut get_form = req("https://campus.edu/search?q=grades", "GET");
        get_form.is_form_submission = true;
        assert!(matches!(
            policy.evaluate_with_resolver(&guard, &get_form, public_resolver),
            BotNetworkDecision::Block {
                category: BotBlockCategory::GetFormOrDangerousAction,
                ..
            }
        ));
    }

    #[test]
    fn enforces_look_only_graphql_and_blocks_hostile_exfiltration() {
        let guard = NetworkGuard::default();
        let policy = BotNetworkPolicy::my_sites_look_only("bot1", ["campus.edu".into()]);

        // Normal GET on allowed host succeeds.
        assert_eq!(
            policy.evaluate_with_resolver(
                &guard,
                &req("https://campus.edu/grades", "GET"),
                public_resolver
            ),
            BotNetworkDecision::Allow
        );

        // Plain POST in look-only mode is blocked.
        assert!(matches!(
            policy.evaluate_with_resolver(
                &guard,
                &req("https://campus.edu/api/note", "POST"),
                public_resolver
            ),
            BotNetworkDecision::Block {
                category: BotBlockCategory::NonGetBlockedInLookOnly,
                ..
            }
        ));

        // Verified query-only GraphQL POST on allowlisted host is allowed.
        let mut gql_query = req("https://campus.edu/graphql", "POST");
        gql_query.body = RequestBodyState::Utf8(
            r#"{"query":"query GetGrades { courses { id name } }"}"#.to_owned(),
        );
        assert_eq!(
            policy.evaluate_with_resolver(&guard, &gql_query, public_resolver),
            BotNetworkDecision::Allow
        );

        // GraphQL mutation (even hidden alongside a query) is strictly blocked.
        let mut gql_mut = req("https://campus.edu/graphql", "POST");
        gql_mut.body = RequestBodyState::Utf8(
            r#"{"query":"query Q { a } mutation DropClass { drop(id: 1) }"}"#.to_owned(),
        );
        assert!(matches!(
            policy.evaluate_with_resolver(&guard, &gql_mut, public_resolver),
            BotNetworkDecision::Block { .. }
        ));

        // Hostile-page exfiltration to attacker domain (via img/fetch/beacon) is blocked!
        let mut img_exfil = req("https://attacker.evil/steal?cookie=abc", "GET");
        img_exfil.resource_kind = BotResourceKind::SubResource;
        assert!(matches!(
            policy.evaluate_with_resolver(&guard, &img_exfil, public_resolver),
            BotNetworkDecision::Block {
                category: BotBlockCategory::HostOutsideAllowlist,
                ..
            }
        ));
    }

    #[test]
    fn per_site_click_mode_locks_non_get_after_interaction_and_resets_on_navigation() {
        let guard = NetworkGuard::default();
        let mut policy = BotNetworkPolicy::my_sites_look_only("bot1", ["campus.edu".into()])
            .with_per_site_click(
                ["campus.edu".into()],
                vec![ShippedReadEndpoint {
                    host_domain: "campus.edu".into(),
                    path_prefix: "/api/v1/search".into(),
                    method: "POST".into(),
                }],
            );
        policy.on_navigation("https://campus.edu/dashboard");

        // Before interaction: initial page load POST telemetry/hydrate runs normally.
        assert_eq!(
            policy.evaluate_with_resolver(
                &guard,
                &req("https://campus.edu/api/hydrate", "POST"),
                public_resolver
            ),
            BotNetworkDecision::Allow
        );

        // After click/key/scroll: arbitrary non-GET is blocked!
        policy.record_interaction();
        assert!(matches!(
            policy.evaluate_with_resolver(
                &guard,
                &req("https://campus.edu/api/mutate", "POST"),
                public_resolver
            ),
            BotNetworkDecision::Block {
                category: BotBlockCategory::NonGetBlockedAfterInteraction,
                ..
            }
        ));

        // Shipped read-only allowlist endpoint still works post-interaction.
        assert_eq!(
            policy.evaluate_with_resolver(
                &guard,
                &req("https://campus.edu/api/v1/search", "POST"),
                public_resolver
            ),
            BotNetworkDecision::Allow
        );

        // Unreadable body fails closed post-interaction.
        let mut unreadable = req("https://campus.edu/graphql", "POST");
        unreadable.body = RequestBodyState::Unreadable;
        assert!(matches!(
            policy.evaluate_with_resolver(&guard, &unreadable, public_resolver),
            BotNetworkDecision::Block {
                category: BotBlockCategory::UnreadableOrUnattributable,
                ..
            }
        ));

        // Navigating to a new URL starts fresh.
        policy.on_navigation("https://campus.edu/courses/202");
        assert!(!policy.has_interacted);
        assert_eq!(
            policy.evaluate_with_resolver(
                &guard,
                &req("https://campus.edu/api/hydrate", "POST"),
                public_resolver
            ),
            BotNetworkDecision::Allow
        );
    }

    #[test]
    fn rejects_dns_rebinding_and_payment_banks_and_detects_expired_signin() {
        let guard = NetworkGuard::default();
        let policy = BotNetworkPolicy::my_sites_look_only(
            "bot1",
            ["rebind.example".into(), "chase.com".into()],
        );

        // DNS rebinding to loopback/metadata IP is blocked even for an allowlisted host!
        let rebind_resolver = |_h: &str, _p: u16| Ok(vec!["169.254.169.254".parse().unwrap()]);
        assert!(matches!(
            policy.evaluate_with_resolver(
                &guard,
                &req("https://rebind.example/data", "GET"),
                rebind_resolver
            ),
            BotNetworkDecision::Block {
                category: BotBlockCategory::BaseNetworkGuard,
                ..
            }
        ));

        // Banks/payment processors stay permanently blocked even if put in allowed_hosts!
        assert!(matches!(
            policy.evaluate_with_resolver(
                &guard,
                &req("https://chase.com/accounts", "GET"),
                public_resolver
            ),
            BotNetworkDecision::Block {
                category: BotBlockCategory::BaseNetworkGuard,
                ..
            }
        ));

        // Expired sign-in detection sets AuthRequired.
        let reg = BotNetworkLockRegistry::default();
        reg.register_tab(
            "tab-1",
            BotNetworkPolicy::my_sites_look_only("bot1", ["campus.edu".into()]),
        );
        let auth = reg.record_auth_check(
            "tab-1",
            "https://campus.edu/grades",
            "https://accounts.google.com/v3/signin",
            None,
            false,
        );
        assert!(matches!(auth, Some(SiteAuthState::AuthRequired { .. })));
        assert!(matches!(
            reg.auth_state("bot1", "campus.edu"),
            Some(SiteAuthState::AuthRequired { .. })
        ));

        // It ends once the owner has signed in, for that Bot only.
        assert!(reg.asks_sign_in("bot1", "www.campus.edu"));
        assert!(!reg.asks_sign_in("bot1", "library.org"));
        reg.clear_auth_state("bot2", "campus.edu");
        assert!(reg.auth_state("bot1", "campus.edu").is_some());
        reg.clear_auth_state("bot1", "campus.edu");
        assert!(reg.auth_state("bot1", "campus.edu").is_none());
        assert!(!reg.asks_sign_in("bot1", "campus.edu"));
    }

    #[test]
    fn a_redirect_is_followed_only_within_the_same_website() {
        let guard = NetworkGuard::default();
        let registry = BotNetworkLockRegistry::default();
        let mut policy = BotNetworkPolicy::open_web_look_only("run-1");
        policy.record_seen_link("https://example.org/");
        registry.register_tab("tab-1", policy);
        let allows = |url: &str| {
            registry
                .get_policy("tab-1")
                .unwrap()
                .evaluate_with_resolver(&guard, &req(url, "GET"), public_resolver)
                == BotNetworkDecision::Allow
        };
        registry.record_redirect(
            "tab-1",
            "https://example.org/",
            "https://www.example.org/en/",
        );
        assert!(allows("https://www.example.org/en/"));
        registry.record_redirect(
            "tab-1",
            "https://www.google.com/url?q=https://example.net/?taken=words",
            "https://example.net/?taken=words",
        );
        assert!(!allows("https://example.net/?taken=words"));
    }

    #[test]
    fn open_web_only_allows_search_engines_and_seen_links() {
        let guard = NetworkGuard::default();
        let mut policy = BotNetworkPolicy::open_web_look_only("run-99");
        assert_eq!(
            policy.evaluate_with_resolver(
                &guard,
                &req("https://duckduckgo.com/?q=rust", "GET"),
                public_resolver
            ),
            BotNetworkDecision::Allow
        );
        assert!(matches!(
            policy.evaluate_with_resolver(
                &guard,
                &req("https://docs.rs/tokio", "GET"),
                public_resolver
            ),
            BotNetworkDecision::Block {
                category: BotBlockCategory::HostOutsideAllowlist,
                ..
            }
        ));
        policy.record_seen_link("https://docs.rs/tokio");
        assert_eq!(
            policy.evaluate_with_resolver(
                &guard,
                &req("https://docs.rs/tokio", "GET"),
                public_resolver
            ),
            BotNetworkDecision::Allow
        );
    }
}
