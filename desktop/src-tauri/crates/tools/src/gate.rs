use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::catalog::{
    lookup, valid_desktop_pages, writable_setting_allowlist, ActionSafety, FixedLimit,
    ResultAudience,
};
use crate::team_limits::check_team_limits;

pub const DEFAULT_PROTECTED_BRANCHES: &[&str] = &["main", "master"];

/// Returns true if `branch` is a built-in protected default branch (`main` / `master`).
pub fn is_protected_default_branch(branch: &str) -> bool {
    let lower = branch.trim().to_ascii_lowercase();
    DEFAULT_PROTECTED_BRANCHES.contains(&lower.as_str())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TaintState {
    pub private: bool,
    pub from_outside: bool,
    pub sources: Vec<String>,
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
}

impl BotCardScope {
    /// Returns true if `target` has capabilities strictly exceeding `self`.
    pub fn has_more_power_than(&self, sender: &BotCardScope) -> bool {
        (self.has_command_line && !sender.has_command_line)
            || (self.has_signed_in_sites && !sender.has_signed_in_sites)
            || (self.can_modify_spaces && !sender.can_modify_spaces)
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
    pub target_is_public_memory: bool,
    /// The teams behind the tasks and the project the input names by id. Only the server knows them, so the host
    /// looks them up first. None when it didn't.
    pub involved_teams: Option<&'a [String]>,
    pub automation_has_script: bool,
    pub script_is_approved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum GateDecision {
    Allow,
    Ask { reason: String },
    Deny { reason: String },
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

    // 1. Validate required fields & reject unknown fields.
    if let Some(obj) = input.params.as_object() {
        for req in spec.required_fields {
            if !obj.contains_key(*req) {
                return GateDecision::Deny {
                    reason: format!("Missing required field '{req}' for {}.", spec.full_name()),
                };
            }
        }
        for key in obj.keys() {
            if !spec.allowed_fields.contains(&key.as_str()) {
                return GateDecision::Deny {
                    reason: format!(
                        "Unknown field '{key}' is not allowed on {}.",
                        spec.full_name()
                    ),
                };
            }
        }
    } else if !spec.required_fields.is_empty() {
        return GateDecision::Deny {
            reason: format!("Expected JSON object arguments for {}.", spec.full_name()),
        };
    }

    // 2. Hardcoded un-bypassable Fixed Limits (checked BEFORE permission mode & card approvals).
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

    // Domain-specific hard limits that hold in EVERY mode including Bypass.
    if let Some(decision) = check_domain_hard_limits(input).or_else(|| check_team_limits(input)) {
        return decision;
    }

    // Automation scripts only allow read tools and owner-private writes (never Space/External).
    if input.caller == CallerKind::AutomationScript {
        if spec.audience != ResultAudience::OwnerOnly {
            return GateDecision::Deny {
                reason: "Automation scripts may only read data or write owner-private state."
                    .into(),
            };
        }
        if !input.script_is_approved {
            return GateDecision::Deny {
                reason: "Script requires owner approval before running.".into(),
            };
        }
    }

    // Always-ask fixed limits (speaking to people, making a file public, adding page to Library).
    if spec.fixed_limit == FixedLimit::AlwaysAsk {
        return GateDecision::Ask {
            reason: format!(
                "{} always requires your approval, even in bypass mode.",
                spec.full_name()
            ),
        };
    }

    // Saving/updating an automation with a script always needs owner approval even in bypass.
    if input.domain == "automations"
        && input.action == "save"
        && input.automation_has_script
        && !input.script_is_approved
    {
        return GateDecision::Ask {
            reason: "Automation scripts require your approval on creation and after every change, even in bypass mode.".into(),
        };
    }

    // Editing a public memory file always asks owner.
    if input.domain == "memory"
        && matches!(input.action, "write" | "move")
        && input.target_is_public_memory
    {
        return GateDecision::Ask {
            reason: "Editing or moving a public memory file asks for your approval.".into(),
        };
    }

    // 3. Two-mark taint rules ("private" and "from outside").
    // Rule A: Showing private text to other people always asks with exact text.
    if input.taint.private
        && matches!(
            spec.audience,
            ResultAudience::SpaceMembers | ResultAudience::External
        )
        && spec.effective_safety(input.params) != ActionSafety::Read
    {
        return GateDecision::Ask {
            reason: "This run read private information and wants to share content with others."
                .into(),
        };
    }

    // Rule B: Open-web search after reading private memory asks.
    if input.domain == "browser" && input.action == "search" && input.taint.private {
        return GateDecision::Ask {
            reason: "This run read private data; sending a web search requires your approval."
                .into(),
        };
    }

    // Rule C: Bot-to-Bot delegation after reading outside text asks when target can do more.
    if input.domain == "bots" && input.action == "delegate" && input.taint.from_outside {
        if let Some(target_card) = input.target_bot_card {
            if target_card.has_more_power_than(input.card) {
                return GateDecision::Ask {
                    reason: "After reading outside text, giving a job to a Bot with greater powers requires your approval.".into(),
                };
            }
        }
    }

    // 4. Permission mode & Bot card approval evaluation.
    let safety = spec.effective_safety(input.params);
    if safety == ActionSafety::Read {
        return evaluate_read_scope(input);
    }

    match input.mode {
        PermissionMode::Bypass => GateDecision::Allow,
        PermissionMode::ApprovedAhead => {
            if is_approved_by_card(input, spec.card_covered) {
                GateDecision::Allow
            } else {
                GateDecision::Ask {
                    reason: format!(
                        "{} is outside this Bot's pre-approved actions.",
                        spec.full_name()
                    ),
                }
            }
        }
        PermissionMode::Ask => {
            if is_covered_by_confirmed_card(input, spec.card_covered) {
                GateDecision::Allow
            } else {
                GateDecision::Ask {
                    reason: format!("Confirm {} before continuing.", spec.full_name()),
                }
            }
        }
    }
}

fn check_domain_hard_limits(input: &GateInput<'_>) -> Option<GateDecision> {
    let obj = input.params.as_object();

    // Only a Bot's own job starts agents this way, and only for the projects on its signed card.
    if input.domain == "helpers" {
        if input.caller != CallerKind::Bot {
            return Some(GateDecision::Deny {
                reason: "Only a Bot's job can use agents this way.".into(),
            });
        }
        if input.action == "start" && input.card.allowed_projects.is_empty() {
            return Some(GateDecision::Deny {
                reason: "This Bot's card lists no project, so it can't start agents.".into(),
            });
        }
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
        && input.action == "branch_push"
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

    // Browser click requires per-site opt-in (look-only by default).
    if input.domain == "browser"
        && input.action == "click"
        && input.caller != CallerKind::OrdinaryChat
        && input.card.click_allowed_sites.is_empty()
    {
        return Some(GateDecision::Deny {
            reason: "This Bot's browser is look-only; clicking is disabled.".into(),
        });
    }

    // Locked command network hosts ask in Ask mode if host is new.
    if input.domain == "command" && input.action == "run" {
        if let Some(hosts) = obj
            .and_then(|o| o.get("networkHosts"))
            .and_then(Value::as_array)
        {
            let unapproved: Vec<&str> = hosts
                .iter()
                .filter_map(Value::as_str)
                .filter(|h| {
                    !input
                        .card
                        .allowed_network_hosts
                        .iter()
                        .any(|a| a.eq_ignore_ascii_case(h))
                })
                .collect();
            if !unapproved.is_empty() && input.mode != PermissionMode::Bypass {
                return Some(GateDecision::Ask {
                    reason: format!(
                        "Command wants to reach new internet host(s): {}.",
                        unapproved.join(", ")
                    ),
                });
            }
        }
    }

    None
}

fn evaluate_read_scope(input: &GateInput<'_>) -> GateDecision {
    // Open-web Bot may read public websites without asking; My-sites Bot checks listed sites.
    if input.domain == "browser" && input.action == "open" {
        let mode = input
            .params
            .get("mode")
            .and_then(Value::as_str)
            .unwrap_or("my_sites");
        if mode == "open_web" && input.card.open_web_enabled {
            return GateDecision::Allow;
        }
        if let Some(url) = input.params.get("url").and_then(Value::as_str) {
            let host = extract_host(url);
            if input
                .card
                .allowed_sites
                .iter()
                .any(|s| host_matches(&host, s))
            {
                return GateDecision::Allow;
            }
            if input.mode != PermissionMode::Bypass {
                return GateDecision::Ask {
                    reason: format!("Site '{host}' is not listed on this Bot's card."),
                };
            }
        }
    }
    GateDecision::Allow
}

fn is_covered_by_confirmed_card(input: &GateInput<'_>, card_covered: bool) -> bool {
    if !card_covered {
        return false;
    }
    // Private memory, private pages, and Bot's own calendar sessions never ask.
    if matches!(input.domain, "memory" | "pages" | "calendar") {
        return true;
    }
    // Writes covered by the confirmed card must target a Space listed on the card. Its teams are checked before.
    if let Some(space_id) = input.params.get("spaceId").and_then(Value::as_str) {
        return input.card.allowed_spaces.iter().any(|s| s == space_id);
    }
    if let Some(project_id) = input.params.get("projectId").and_then(Value::as_str) {
        return input.card.allowed_projects.iter().any(|p| p == project_id);
    }
    true
}

fn is_approved_by_card(input: &GateInput<'_>, card_covered: bool) -> bool {
    if is_covered_by_confirmed_card(input, card_covered) {
        return true;
    }
    let full = format!("{}.{}", input.domain, input.action);
    input
        .card
        .approved_actions
        .iter()
        .any(|a| a == &full || a == input.domain)
}

fn extract_host(url: &str) -> String {
    let trimmed = url.trim();
    let without_scheme = trimmed
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(trimmed);
    let authority = without_scheme.split(['/', '?', '#']).next().unwrap_or("");
    authority
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn host_matches(host: &str, allowed: &str) -> bool {
    let allowed = extract_host(allowed);
    if allowed.is_empty() || host.is_empty() {
        return false;
    }
    host == allowed || host.ends_with(&format!(".{allowed}"))
}
