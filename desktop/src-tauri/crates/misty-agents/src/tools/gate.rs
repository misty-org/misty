use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::tools::action_id::ActionId;
use crate::tools::card_gaps::{card_gap, extract_host, host_matches, CardAddition};
use crate::tools::catalog::{
    lookup, valid_desktop_pages, writable_setting_allowlist, ActionCallers, ActionSafety,
    ActionSpec, FixedLimit, ResultAudience,
};
use crate::tools::input::check_input;
use crate::tools::permits::{
    carries, need_of, Page, PermitDecision, ReadSource, RuleValue, Verdict,
};
use crate::tools::team_limits::{check_team_limits, TeamLimit};

pub const DEFAULT_PROTECTED_BRANCHES: &[&str] = &["main", "master"];

/// Returns true if `branch` is a built-in protected default branch (`main` / `master`).
pub fn is_protected_default_branch(branch: &str) -> bool {
    let lower = branch.trim().to_ascii_lowercase();
    DEFAULT_PROTECTED_BRANCHES.contains(&lower.as_str())
}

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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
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
    pub default_branches: Vec<String>,
    /// MCP service identifiers explicitly authorized for this Bot on its signed card.
    #[serde(default)]
    pub allowed_mcp_servers: Vec<String>,
    /// Whether the Bot has a small computer of its own, where its commands run and which it sees the screen of.
    #[serde(default)]
    pub own_computer: bool,
}

impl BotCardScope {
    /// Returns true if `target` has capabilities strictly exceeding `self`.
    pub fn has_more_power_than(&self, sender: &BotCardScope) -> bool {
        (self.has_command_line && !sender.has_command_line)
            || (self.has_signed_in_sites && !sender.has_signed_in_sites)
            || (self.can_modify_spaces && !sender.can_modify_spaces)
            || self
                .allowed_mcp_servers
                .iter()
                .any(|srv| !sender.allowed_mcp_servers.contains(srv))
            // Its commands run on the owner's computer, and those of the one that asks don't.
            || (self.has_command_line && !self.own_computer && sender.own_computer)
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
    // A Bot's own computer reaches only the hosts on the Bot's card. With one there, what is typed can leave.
    if matches!(
        spec.id,
        ActionId::ScreenType | ActionId::ScreenKey | ActionId::ScreenOpen
    ) && !card.allowed_network_hosts.is_empty()
    {
        return ResultAudience::External;
    }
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
    input.caller == CallerKind::OrdinaryChat
        && spec.id == ActionId::BrowserOpen
        && is_plain_address(input.params["url"].as_str().unwrap_or_default())
}

/// A chat only its owner writes in. What it read is no reason to ask them about its next step: the permissions decide.
/// Others may be writing to a Bot, and in a chat with a computer of its own.
fn is_owners_chat(input: &GateInput<'_>) -> bool {
    input.caller == CallerKind::OrdinaryChat && !input.card.own_computer
}

/// What counts as carried out by a call. The owner's own things don't in their own chat, unless they said that those may
/// never leave. What came from a Space still counts.
fn sources_that_count(input: &GateInput<'_>) -> Vec<ReadSource> {
    let agreed = is_owners_chat(input);
    input
        .taint
        .sources
        .iter()
        .filter(|source| {
            !(agreed && source.space_id.is_empty() && source.share_outside != RuleValue::No)
        })
        .cloned()
        .collect()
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

    // 2. Hardcoded un-bypassable Fixed Limits & caller scope (checked BEFORE permission mode & card approvals).
    match spec.fixed_limit {
        FixedLimit::Never => {
            return GateDecision::Deny {
                reason: format!("{} is permanently disallowed by Misty.", spec.full_name()),
            };
        }
        FixedLimit::NeverForBots if input.caller != CallerKind::OrdinaryChat => {
            return GateDecision::Deny {
                reason: format!(
                    "{} is disallowed for Bots and automations in every mode.",
                    spec.full_name()
                ),
            };
        }
        _ => {}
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
                &sources_that_count(input),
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
        if !missing.spaces.is_empty() {
            return GateDecision::Ask {
                reason,
                add: Some(missing),
            };
        }
        reasons.push(reason);
        add = Some(missing);
    }

    // 5. What always asks, whatever the permits, the card or the mode say.
    if spec.fixed_limit == FixedLimit::AlwaysAsk {
        reasons.push(format!(
            "{} always requires your approval, even in bypass mode.",
            spec.full_name()
        ));
    }
    if input.domain == "agents" && input.action == "start" && input.card.own_computer {
        reasons.push(
            if input.caller == CallerKind::OrdinaryChat {
                "The agents would work on your computer itself, not in this chat's own one."
            } else {
                "The agents would work on your computer itself, not in the Bot's own one."
            }
            .into(),
        );
    }
    if leaves_the_chats_computer(input) && safety != ActionSafety::Read {
        reasons.push(format!(
            "{} works outside this chat's own computer, so it asks every time.",
            spec.full_name()
        ));
    }
    if input.taint.from_outside && !is_owners_chat(input) {
        reasons.extend(check_after_outside_text(input).map(str::to_owned));
    }

    // 6. Except for the owner's own work, the permit alone decides, so no mode gets around an ask and none adds one.
    let need = need_of(input.domain, input.action, input.params);
    let mode_counts = need.is_none_or(|need| need.page == Page::MyWork);
    if !mode_counts && input.permit.is_none() && safety != ActionSafety::Read {
        reasons
            .push("Misty couldn't check what the permissions say about this, so it asks.".into());
    }

    // 7. Permission mode and what the card covers.
    if reasons.is_empty() && mode_counts && safety != ActionSafety::Read {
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

    if reasons.is_empty() {
        GateDecision::Allow
    } else {
        GateDecision::Ask {
            reason: reasons.join(" "),
            add,
        }
    }
}

fn is_chat_on_own_computer(input: &GateInput<'_>) -> bool {
    input.caller == CallerKind::OrdinaryChat && input.card.own_computer
}

/// What a chat with a computer of its own does on the owner's one, or sends out with the owner's sign-ins. Others may
/// be writing in that chat, so its owner decides each one, also when the chat may do everything inside.
fn leaves_the_chats_computer(input: &GateInput<'_>) -> bool {
    is_chat_on_own_computer(input)
        && matches!(
            (input.domain, input.action),
            (
                "forge" | "secrets" | "device" | "ports" | "terminals" | "account" | "automations",
                _
            ) | ("bots", "delegate" | "propose" | "update_permissions")
                | ("agents", "message" | "send_message" | "stop")
                | ("app", "settings_update")
                | ("build", "add_folder")
                | ("preview", "open")
        )
}

/// Words someone else wrote may have asked for this, so starting something with more power waits for the owner.
fn check_after_outside_text(input: &GateInput<'_>) -> Option<&'static str> {
    match (input.domain, input.action) {
        ("bots", "delegate")
            if input
                .target_bot_card
                .is_some_and(|target| target.has_more_power_than(input.card)) =>
        {
            Some("After reading outside text, giving a job to a Bot with greater powers requires your approval.")
        }
        ("agents", "start") => {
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

    // These run the repository's scripts or start agents on the owner's computer, which a chat with its own never does.
    if is_chat_on_own_computer(input)
        && matches!(
            (input.domain, input.action),
            ("worktree", "create" | "settle" | "remove")
                | ("orchestration", "dispatch" | "worker-start")
                | ("build", "create_thread")
        )
    {
        return Some(GateDecision::deny(
            "This chat works in a computer of its own, and this would run on its owner's. Use machine_run, or ask the owner to do it.",
        ));
    }

    // Without a computer of its own a Bot or a chat has no screen to use. It never gets the owner's.
    if matches!(input.domain, "screen" | "machine") && !input.card.own_computer {
        return Some(GateDecision::deny(
            if input.caller == CallerKind::OrdinaryChat {
                "This chat has no computer of its own. Its owner can choose one under Where it runs."
            } else {
                "This Bot has no computer of its own. Its owner can turn one on in the Bot's settings."
            },
        ));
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

    // Explicit allowlist on app.settings_update (blocks cost cap, remote control, depth, passwords).
    if input.domain == "app" && input.action == "settings_update" {
        let key = obj
            .and_then(|o| o.get("key"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if !writable_setting_allowlist().contains(&key) {
            return Some(GateDecision::Deny {
                reason: format!("Setting '{key}' cannot be modified by agents."),
            });
        }
    }

    // Bots never force-remove worktrees.
    if input.domain == "worktree"
        && input.action == "remove"
        && input.caller != CallerKind::OrdinaryChat
        && obj.and_then(|o| o.get("force")).and_then(Value::as_bool) == Some(true)
    {
        return Some(GateDecision::Deny {
            reason: "Bots cannot force-remove git worktrees.".into(),
        });
    }

    // Bots never push to main / master / default branch.
    if input.domain == "forge"
        && matches!(input.action, "branch_push" | "pr_create_draft")
        && input.caller != CallerKind::OrdinaryChat
    {
        let branch = obj
            .and_then(|o| o.get("branch"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let lower = branch.to_ascii_lowercase();
        let is_protected = lower == "main"
            || lower == "master"
            || input
                .card
                .default_branches
                .iter()
                .any(|b| b.eq_ignore_ascii_case(branch));
        if is_protected {
            return Some(GateDecision::Deny {
                reason: format!("Bots can never push to protected branch '{branch}'."),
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
