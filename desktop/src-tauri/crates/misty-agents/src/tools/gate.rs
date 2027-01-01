use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::permits::{group_of, Answer, Mode};
use crate::tools::action_id::ActionId;
use crate::tools::card_gaps::{card_gap, extract_host, host_matches, CardAddition};
use crate::tools::catalog::{
    lookup, valid_desktop_pages, ActionCallers, ActionSafety, ActionSpec, FixedLimit,
    ResultAudience,
};
use crate::tools::input::check_input;
use crate::tools::permits::{
    carries, need_of, Page, PermitDecision, ReadSource, RuleValue, Verdict, SPEAKS_FOR_OTHERS,
};
use crate::tools::rights::right_of;
use crate::tools::team_limits::{check_team_limits, TeamLimit};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    #[default]
    Ask,
    ApprovedAhead,
    Bypass,
}

impl PermissionMode {
    /// Returns the stricter of two permission modes (used for Bot-to-Bot delegation).
    pub fn stricter(self, other: Self) -> Self {
        match (self, other) {
            (Self::Ask, _) | (_, Self::Ask) => Self::Ask,
            (Self::ApprovedAhead, _) | (_, Self::ApprovedAhead) => Self::ApprovedAhead,
            (Self::Bypass, Self::Bypass) => Self::Bypass,
        }
    }
}

impl From<PermissionMode> for Mode {
    fn from(mode: PermissionMode) -> Self {
        match mode {
            PermissionMode::Ask => Self::Ask,
            PermissionMode::ApprovedAhead => Self::Edits,
            PermissionMode::Bypass => Self::Full,
        }
    }
}

/// Planning is kept apart from it, and nothing here judges for `Auto` yet.
impl From<Mode> for PermissionMode {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Plan | Mode::Ask | Mode::Auto => Self::Ask,
            Mode::Edits => Self::ApprovedAhead,
            Mode::Full => Self::Bypass,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallerKind {
    OrdinaryChat,
    Bot,
    AutomationScript,
}

/// What a run read, and whether someone else may have written any of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaintState {
    #[serde(default)]
    pub from_outside: bool,
    /// The websites, chats and files outside text came from, in words the owner knows.
    #[serde(default)]
    pub outside: Vec<String>,
    /// The pages it read, for what may be shared where.
    #[serde(default)]
    pub sources: Vec<ReadSource>,
    /// Someone else asked for the run, or writes in its chat.
    #[serde(default)]
    pub others: bool,
}

impl TaintState {
    const MOST_OUTSIDE_NAMES: usize = 64;

    pub fn is_private(&self) -> bool {
        self.sources.iter().any(|source| source.private)
    }

    pub fn read(&mut self, source: ReadSource) {
        if !self.sources.contains(&source) {
            self.sources.push(source);
        }
    }

    pub fn read_outside(&mut self, name: impl Into<String>) {
        self.from_outside = true;
        let name = name.into();
        if !name.is_empty()
            && !self.outside.contains(&name)
            && self.outside.len() < Self::MOST_OUTSIDE_NAMES
        {
            self.outside.push(name);
        }
    }

    /// Adds what another run of the same family read.
    pub fn absorb(&mut self, other: &Self) {
        self.from_outside |= other.from_outside;
        self.others |= other.others;
        for name in &other.outside {
            self.read_outside(name.clone());
        }
        for source in &other.sources {
            self.read(source.clone());
        }
    }

    /// Everything read, in words for the owner.
    pub fn labels(&self) -> Vec<String> {
        let mut labels = self.outside.clone();
        for source in &self.sources {
            let label = source.told();
            if !labels.contains(&label) {
                labels.push(label);
            }
        }
        labels
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BotCardScope {
    pub allowed_spaces: Vec<String>,
    pub allowed_sites: Vec<String>,
    pub allowed_projects: Vec<String>,
    pub allowed_network_hosts: Vec<String>,
    pub approved_actions: Vec<String>,
    pub open_web_enabled: bool,
    pub click_allowed_sites: Vec<String>,
    pub has_command_line: bool,
    pub has_signed_in_sites: bool,
    pub can_modify_spaces: bool,
    /// MCP service identifiers explicitly authorized for this Bot on its signed card.
    #[serde(default)]
    pub allowed_mcp_servers: Vec<String>,
    /// The Bot that started this agent. Empty for a Bot itself and for the owner's own agents.
    #[serde(default)]
    pub helper_of: String,
}

impl BotCardScope {
    /// What an agent that this card's Bot started may do: its own folder, the card's teams, and nothing approved ahead.
    pub fn for_helper(&self, bot_id: &str, spaces: Vec<String>, folder: String) -> Self {
        let teams = self.allowed_teams().map(str::to_owned);
        Self {
            allowed_spaces: spaces,
            allowed_projects: [folder].into_iter().chain(teams).collect(),
            approved_actions: Vec::new(),
            helper_of: bot_id.to_owned(),
            ..self.clone()
        }
    }

    /// Returns true if `target` has capabilities strictly exceeding `self`.
    pub fn has_more_power_than(&self, sender: &BotCardScope) -> bool {
        (self.has_command_line && !sender.has_command_line)
            || (self.has_signed_in_sites && !sender.has_signed_in_sites)
            || (self.can_modify_spaces && !sender.can_modify_spaces)
            || self
                .allowed_mcp_servers
                .iter()
                .any(|srv| !sender.allowed_mcp_servers.contains(srv))
    }
}

#[derive(Debug, Clone)]
pub struct GateInput<'a> {
    pub caller: CallerKind,
    pub mode: PermissionMode,
    pub domain: &'a str,
    pub action: &'a str,
    pub params: &'a Value,
    pub taint: &'a TaintState,
    pub card: &'a BotCardScope,
    pub target_bot_card: Option<&'a BotCardScope>,
    /// The teams behind the tasks and the project the input names by id. Only the server knows them, so the host
    /// looks them up first. None when it didn't.
    pub involved_teams: Option<&'a [String]>,
    pub script_is_approved: bool,
    /// What the permits say. None for a tool without one, or when nobody could be asked.
    pub permit: Option<&'a PermitDecision>,
    /// The address of the page a browser tool works on, when the host knows it.
    pub tab_url: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum GateDecision {
    Allow,
    Ask {
        reason: String,
        /// What a yes would add to the Bot's card, when that is what is missing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        add: Option<CardAddition>,
    },
    Deny {
        reason: String,
    },
    LimitReached {
        reason: String,
    },
}

impl GateDecision {
    fn deny(reason: impl Into<String>) -> Self {
        Self::Deny {
            reason: reason.into(),
        }
    }
}

/// Who gets what a call carries. An address can hold anything the agent read, so opening one counts as sending to that
/// website, except on this computer or on a website the owner put on the Bot's card.
pub fn audience_of(
    spec: &ActionSpec,
    params: &Value,
    caller: CallerKind,
    card: &BotCardScope,
) -> ResultAudience {
    if spec.id != ActionId::BrowserOpen {
        return spec.effective_audience(params);
    }
    let host = extract_host(params["url"].as_str().unwrap_or_default());
    let own_site = caller == CallerKind::Bot
        && params["mode"] != "open_web"
        && card
            .allowed_sites
            .iter()
            .any(|allowed| host_matches(&host, allowed));
    if own_site || is_this_computer(&host) {
        ResultAudience::OwnerOnly
    } else {
        ResultAudience::External
    }
}

/// Whether a part of an address is long enough to hold something an agent read.
pub fn could_hold_text(part: &str) -> bool {
    let length = part.chars().count();
    let digit = part.chars().any(|c| c.is_ascii_digit());
    let letter = part.chars().any(|c| c.is_ascii_alphabetic());
    length >= 48 || (length >= 24 && digit && letter)
}

/// An address that only names a page: a plain host and a short path, with no query, fragment, sign-in or port. Anything
/// unusual is not plain.
fn is_plain_address(url: &str) -> bool {
    let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return false;
    };
    if url.contains(['?', '#', '@', '\\'])
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return false;
    }
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        && host.split('.').all(|label| label.len() < 32)
        && path.len() < 200
        && !path.split('/').any(could_hold_text)
}

/// The owner's own chat opening a page by its plain address sends nothing it read, so nobody is asked.
fn only_opens_a_page(input: &GateInput<'_>, spec: &ActionSpec) -> bool {
    input.is_own_chat()
        && spec.id == ActionId::BrowserOpen
        && is_plain_address(input.params["url"].as_str().unwrap_or_default())
}

/// Whether this is the owner's own agent, and no Bot's. A Bot and the agents it started go by its card.
pub(super) fn is_owners_agent(caller: CallerKind, card: &BotCardScope) -> bool {
    caller == CallerKind::OrdinaryChat && card.helper_of.is_empty()
}

/// Nobody but the owner writes in the chat or asked for the run. What it read is no reason to ask them about its next
/// step: the permissions and the mode decide.
pub fn is_own_chat(caller: CallerKind, card: &BotCardScope, taint: &TaintState) -> bool {
    is_owners_agent(caller, card) && !taint.others
}

impl GateInput<'_> {
    fn is_own_chat(&self) -> bool {
        is_own_chat(self.caller, self.card, self.taint)
    }
}

fn is_this_computer(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "[::1]") || host.ends_with(".localhost")
}

pub fn evaluate_call(input: &GateInput<'_>) -> GateDecision {
    let Some(spec) = lookup(input.domain, input.action) else {
        return GateDecision::Deny {
            reason: format!(
                "Unknown action '{}.{}' is refused by Misty.",
                input.domain, input.action
            ),
        };
    };

    // 1. Is it something this action takes?
    if let Err(reason) = check_input(spec, input.params) {
        return GateDecision::Deny { reason };
    }

    // 2. What no agent does, and what only a Bot or only a chat does.
    if spec.fixed_limit == FixedLimit::Never {
        return GateDecision::Deny {
            reason: format!("{} is permanently disallowed by Misty.", spec.full_name()),
        };
    }
    match (spec.callers, input.caller) {
        (ActionCallers::BotOnly, caller) if caller != CallerKind::Bot => {
            return GateDecision::Deny {
                reason: format!("{} is only available to Bots.", spec.full_name()),
            };
        }
        (ActionCallers::ChatOnly, caller) if caller != CallerKind::OrdinaryChat => {
            return GateDecision::Deny {
                reason: format!("{} is only available in ordinary chats.", spec.full_name()),
            };
        }
        // The screen is the owner's. A Bot, and what it started, have only their own copy and pages.
        _ if spec.domain == "computer" && !input.card.helper_of.is_empty() => {
            return GateDecision::deny("An agent a Bot started can't use the owner's screen.");
        }
        _ => {}
    }

    // Domain-specific hard limits that hold in EVERY mode including Bypass.
    if let Some(decision) = check_domain_hard_limits(input) {
        return decision;
    }
    let team_limit = check_team_limits(input);
    if let Some(TeamLimit::Refused(reason)) = team_limit {
        return GateDecision::deny(reason);
    }

    // Automation scripts only allow read tools and owner-private writes (never Space/External).
    if input.caller == CallerKind::AutomationScript {
        if spec.effective_audience(input.params) != ResultAudience::OwnerOnly {
            return GateDecision::deny(
                "Automation scripts may only read data or write owner-private state.",
            );
        }
        if !input.script_is_approved {
            return GateDecision::deny("Script requires owner approval before running.");
        }
    }

    // 3. What the permits refuse.
    let safety = spec.effective_safety(input.params);
    let mut reasons: Vec<String> = Vec::new();
    match input.permit {
        Some(permit) => match permit.verdict {
            Verdict::No => return GateDecision::deny(&permit.reason),
            Verdict::LimitReached => {
                return GateDecision::LimitReached {
                    reason: permit.reason.clone(),
                }
            }
            Verdict::Ask => reasons.push(permit.reason.clone()),
            Verdict::Yes => {}
        },
        // A permit's decision covers what leaves. Tools without one, such as a web search, are checked here.
        None => {
            let space = input.params["spaceId"].as_str().unwrap_or_default();
            let carried = carries(
                &input.taint.sources,
                input.is_own_chat(),
                space,
                audience_of(spec, input.params, input.caller, input.card),
                false,
            );
            match carried.value {
                RuleValue::No => return GateDecision::deny(carried.reason),
                RuleValue::Ask if only_opens_a_page(input, spec) => {}
                RuleValue::Ask => reasons.push(carried.reason),
                RuleValue::Yes => {}
            }
        }
    }

    // 4. What the Bot's card doesn't have yet. A new Space is asked for alone, because its permits can only be
    // checked once it is there.
    let mut add = None;
    if let Some((reason, missing)) = card_gap(input, team_limit) {
        // A yes adds to the Bot's card, and only the Bot itself can ask for that.
        if !input.card.helper_of.is_empty() {
            return GateDecision::Deny {
                reason: format!("{reason} An agent it started can't ask for more."),
            };
        }
        if !missing.spaces.is_empty() {
            return GateDecision::Ask {
                reason,
                add: Some(missing),
            };
        }
        reasons.push(reason);
        add = Some(missing);
    }

    // 5. What waits for the owner when others write to the agent or asked for its work.
    let need = need_of(input.domain, input.action, input.params);
    if !input.is_own_chat() {
        if spec.speaks() && reasons.is_empty() {
            reasons.push(SPEAKS_FOR_OTHERS.into());
        }
        if need.is_some_and(|need| need.page == Page::MyWork && need.rule == "push") {
            reasons.push("What a Bot or a run for others pushes waits for your yes.".into());
        }
    }
    if input.taint.from_outside {
        reasons.extend(check_after_outside_text(input).map(str::to_owned));
    }
    if safety == ActionSafety::Read {
        return answer(reasons, add);
    }

    // 6. The mode of the run. A card covers what a Bot does on this computer, and nothing in a Space.
    match need.map(|need| need.page) {
        Some(page) if page.is_space() => {
            let right = right_of(spec, input.params).and_then(group_of);
            let says = |group| Mode::from(input.mode).says(group, "space", spec.speaks());
            if reasons.is_empty() && right.map(says) != Some(Answer::Yes) {
                reasons.push(format!("Confirm {} before continuing.", spec.full_name()));
            }
        }
        Some(Page::Bots | Page::Calendar | Page::Memory) => {}
        _ if reasons.is_empty() => {
            let covered = is_covered(input, spec) || is_on_card_as_approved(input);
            match input.mode {
                PermissionMode::Bypass => {}
                PermissionMode::ApprovedAhead if covered || is_domain_approved(input) => {}
                PermissionMode::ApprovedAhead => reasons.push(format!(
                    "{} is outside what was approved ahead.",
                    spec.full_name()
                )),
                PermissionMode::Ask if covered => {}
                PermissionMode::Ask => {
                    reasons.push(format!("Confirm {} before continuing.", spec.full_name()));
                }
            }
        }
        _ => {}
    }
    if input.permit.is_none() && need.is_some_and(|need| need.page != Page::MyWork) {
        reasons
            .push("Misty couldn't check what the permissions say about this, so it asks.".into());
    }
    answer(reasons, add)
}

fn answer(reasons: Vec<String>, add: Option<CardAddition>) -> GateDecision {
    if reasons.is_empty() {
        GateDecision::Allow
    } else {
        GateDecision::Ask {
            reason: reasons.join(" "),
            add,
        }
    }
}

/// Words someone else wrote may have asked for this, so starting something with more power waits for the owner.
/// In the owner's own chat that is only what goes on by itself after it.
fn check_after_outside_text(input: &GateInput<'_>) -> Option<&'static str> {
    match (input.domain, input.action) {
        (domain, _) if domain != "automations" && input.is_own_chat() => None,
        ("bots", "delegate")
            if input
                .target_bot_card
                .is_some_and(|target| target.has_more_power_than(input.card)) =>
        {
            Some("After reading outside text, giving a job to a Bot with greater powers requires your approval.")
        }
        ("agents", "start") | ("swarm", "plan") => {
            Some("After reading outside text, starting an agent requires your approval.")
        }
        ("automations", "save" | "set_enabled" | "run_now") => {
            Some("After reading outside text, work that runs by itself later requires your approval.")
        }
        ("bots", "update_self") => {
            Some("After reading outside text, a Bot changing itself requires your approval.")
        }
        _ => None,
    }
}

fn check_domain_hard_limits(input: &GateInput<'_>) -> Option<GateDecision> {
    let obj = input.params.as_object();

    // A script has nobody to sign in, answer or watch an agent for it.
    if input.caller == CallerKind::AutomationScript
        && matches!(
            (input.domain, input.action),
            ("agents", _)
                | ("browser", "sign_in")
                | ("command", "install")
                | ("bots", "propose" | "update_self" | "conversation_title")
        )
    {
        return Some(GateDecision::deny("Automation scripts can't do this."));
    }
    if input.domain == "bots"
        && matches!(input.action, "update_self" | "conversation_title")
        && input.caller != CallerKind::Bot
    {
        return Some(GateDecision::deny("Only a Bot can change itself."));
    }

    // Valid desktop pages only.
    if input.domain == "app" && input.action == "navigate" {
        let page = obj
            .and_then(|o| o.get("page"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if !valid_desktop_pages().contains(&page) {
            return Some(GateDecision::Deny {
                reason: format!("Unknown desktop page '{page}'."),
            });
        }
    }

    None
}

/// Whether the mode has no say, because the confirmed card covers it. What the card lacks was asked for before.
fn is_covered(input: &GateInput<'_>, spec: &ActionSpec) -> bool {
    // A Bot's files, commands and agents belong to its own copy of a project. An ordinary agent's are the owner's.
    spec.card_covered
        && !(input.caller == CallerKind::OrdinaryChat
            && matches!(input.domain, "files" | "agents" | "command"))
}

fn is_on_card_as_approved(input: &GateInput<'_>) -> bool {
    let full = format!("{}.{}", input.domain, input.action);
    input.card.approved_actions.contains(&full)
}

fn is_domain_approved(input: &GateInput<'_>) -> bool {
    input
        .card
        .approved_actions
        .iter()
        .any(|approved| approved == input.domain)
}
