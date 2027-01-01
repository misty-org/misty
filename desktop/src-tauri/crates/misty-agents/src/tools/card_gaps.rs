//! What a Bot needs that its card doesn't have. It never fails with "not allowed": it asks, and the question says what
//! a yes would add, so every screen adds the same thing.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::tools::gate::{is_owners_agent, BotCardScope, GateInput, PermissionMode};
use crate::tools::team_limits::TeamLimit;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SiteMode {
    #[default]
    MySites,
    OpenWeb,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteAddition {
    pub origin: String,
    pub label: String,
    pub mode: SiteMode,
    #[serde(default, skip_serializing_if = "is_false")]
    pub click_allowed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardAddition {
    /// Folders and team ids, as in the card's `allowed_projects`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sites: Vec<SiteAddition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spaces: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub command_line: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub open_web: bool,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(value: &bool) -> bool {
    !*value
}

impl CardAddition {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl BotCardScope {
    /// The card with an addition the owner said yes to, for the rest of one job.
    pub fn extend(&mut self, add: &CardAddition) {
        let merge = |list: &mut Vec<String>, more: &[String]| {
            for item in more {
                if !list.contains(item) {
                    list.push(item.clone());
                }
            }
        };
        merge(&mut self.allowed_projects, &add.projects);
        // An empty list already means every Space.
        if !self.allowed_spaces.is_empty() {
            merge(&mut self.allowed_spaces, &add.spaces);
        }
        merge(&mut self.allowed_network_hosts, &add.hosts);
        for site in &add.sites {
            let origin = std::slice::from_ref(&site.origin);
            merge(&mut self.allowed_sites, origin);
            if site.click_allowed {
                merge(&mut self.click_allowed_sites, origin);
            }
            self.has_signed_in_sites |= site.mode == SiteMode::MySites;
        }
        self.has_command_line |= add.command_line;
        self.open_web_enabled |= add.open_web;
    }

    /// An empty list means every Space the owner is in.
    pub fn allows_space(&self, space_id: &str) -> bool {
        self.allowed_spaces.is_empty() || self.allowed_spaces.iter().any(|id| id == space_id)
    }
}

/// The first thing the card lacks for this call, and a plain reason. Nothing for an ordinary agent, which has no card.
pub(crate) fn card_gap(
    input: &GateInput<'_>,
    teams: Option<TeamLimit>,
) -> Option<(String, CardAddition)> {
    if is_owners_agent(input.caller, input.card) {
        return None;
    }
    let text = |field: &str| {
        input.params[field]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
    };
    let texts = |field: &str| {
        input.params[field]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };

    let mut spaces = texts("spaceIds");
    spaces.extend(text("spaceId").map(str::to_owned));
    spaces.retain(|id| !input.card.allows_space(id));
    if !spaces.is_empty() {
        let add = CardAddition {
            spaces,
            ..CardAddition::default()
        };
        return Some(("This Space isn't on the Bot's card yet.".into(), add));
    }
    if let Some(TeamLimit::Missing(projects)) = teams {
        let add = CardAddition {
            projects,
            ..CardAddition::default()
        };
        return Some(("This team isn't on the Bot's card yet.".into(), add));
    }

    let mut projects: Vec<String> = Vec::new();
    if !matches!(input.domain, "teams" | "projects") {
        projects.extend(text("projectId").map(str::to_owned));
    }
    // Looking through a project is using it. Listing the projects only names them.
    if input.domain == "projects" && input.action == "search" {
        projects.extend(text("projectId").map(str::to_owned));
    }
    if input.domain == "agents" && input.action == "start" {
        projects.extend(
            input.params["tasks"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|task| task["projectId"].as_str())
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_owned),
        );
    }
    projects.retain(|id| !input.card.allowed_projects.contains(id));
    projects.dedup();
    let mut add = CardAddition {
        projects,
        ..CardAddition::default()
    };
    let mut missing: Vec<&str> = Vec::new();
    if !add.projects.is_empty() {
        missing.push("this project");
    }
    if input.domain == "command"
        && matches!(input.action, "run" | "test" | "install")
        && !input.card.has_command_line
    {
        add.command_line = true;
        missing.push("running commands");
    }
    if input.domain == "command" && input.mode != PermissionMode::Bypass {
        add.hosts = texts("networkHosts");
        add.hosts.retain(|host| {
            !input
                .card
                .allowed_network_hosts
                .iter()
                .any(|known| known.eq_ignore_ascii_case(host))
        });
        if !add.hosts.is_empty() {
            missing.push("these internet addresses");
        }
    }
    if input.domain == "browser" {
        missing.extend(browser_gap(input, &mut add));
    }
    if add.is_empty() {
        return None;
    }
    Some((
        format!("The Bot's card doesn't have {} yet.", missing.join(" and ")),
        add,
    ))
}

fn browser_gap(input: &GateInput<'_>, add: &mut CardAddition) -> Option<&'static str> {
    let bypass = input.mode == PermissionMode::Bypass;
    let mut site = |url: &str, click_allowed: bool| {
        let host = extract_host(url);
        if host.is_empty() {
            return None;
        }
        let list = if click_allowed {
            &input.card.click_allowed_sites
        } else {
            &input.card.allowed_sites
        };
        if list.iter().any(|allowed| host_matches(&host, allowed)) {
            return None;
        }
        add.sites.push(SiteAddition {
            origin: site_origin(url),
            label: host,
            mode: SiteMode::MySites,
            click_allowed,
        });
        Some(if click_allowed {
            "clicking on this website"
        } else {
            "this website"
        })
    };
    match input.action {
        "open" => {
            let url = input.params["url"].as_str().unwrap_or_default();
            if input.params["mode"] == "open_web" {
                if input.card.open_web_enabled || bypass {
                    return None;
                }
                add.open_web = true;
                return Some("the open web");
            }
            if bypass {
                return None;
            }
            site(url, false)
        }
        "sign_in" => site(input.params["url"].as_str().unwrap_or_default(), false),
        "search" if !input.card.open_web_enabled && !bypass => {
            add.open_web = true;
            Some("the open web")
        }
        // The page itself still asks about a click that sends, deletes or publishes, and a Bot never pays.
        "click" | "type" if !bypass => site(input.tab_url.unwrap_or_default(), true),
        _ => None,
    }
}

/// `https://host[:port]`, the way a card names a site. It reads an address as a browser does, which drops line breaks
/// and takes `\\` for `/`, so an address can't look like one website here and open another there.
pub fn site_origin(url: &str) -> String {
    let url: String = url
        .trim_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .map(|c| if c == '\\' { '/' } else { c })
        .collect();
    let (scheme, rest) = url.split_once("://").unwrap_or(("https", &url));
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let address = authority.rsplit('@').next().unwrap_or_default();
    format!(
        "{}://{}",
        scheme.to_ascii_lowercase(),
        address.to_ascii_lowercase()
    )
}

/// The host of an address, without a sign-in or port in it.
pub fn extract_host(url: &str) -> String {
    let origin = site_origin(url);
    let address = origin.split_once("://").map_or("", |(_, address)| address);
    // An IPv6 address has colons of its own, inside brackets.
    match address.split_once(']') {
        Some((ip, _)) if address.starts_with('[') => format!("{ip}]"),
        _ => address.split(':').next().unwrap_or_default().to_owned(),
    }
}

pub(crate) fn host_matches(host: &str, allowed: &str) -> bool {
    let allowed = extract_host(allowed);
    if allowed.is_empty() || host.is_empty() {
        return false;
    }
    host == allowed || host.ends_with(&format!(".{allowed}"))
}

#[cfg(test)]
#[path = "card_gaps_tests.rs"]
mod tests;
