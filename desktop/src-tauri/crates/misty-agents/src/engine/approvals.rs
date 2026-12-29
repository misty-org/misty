use serde::{Deserialize, Serialize};

use crate::engine::engine::EngineKind;
use crate::engine::ids::ThreadId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RequestKind {
    Command,
    FileRead,
    FileChange,
    McpElicitation,
    Permission,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", content = "note", rename_all = "snake_case")]
pub enum ApprovalDecision {
    AllowOnce,
    AllowThread,
    AllowAlways,
    Deny,
    DenyWithNote(String),
    Cancel,
}

impl ApprovalDecision {
    pub fn allows(&self) -> bool {
        matches!(
            self,
            Self::AllowOnce | Self::AllowThread | Self::AllowAlways
        )
    }

    pub fn note(&self) -> Option<&str> {
        match self {
            Self::DenyWithNote(note) => Some(note.as_str()),
            _ => None,
        }
    }

    pub fn grant_scope(&self) -> Option<GrantScope> {
        match self {
            Self::AllowThread => Some(GrantScope::Thread),
            Self::AllowAlways => Some(GrantScope::Always),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionKind {
    AllowOnce,
    AllowAlways,
    RejectOnce,
    RejectAlways,
    Other,
}

impl OptionKind {
    pub fn from_acp(kind: &str) -> Self {
        match kind {
            "allow_once" => Self::AllowOnce,
            "allow_always" => Self::AllowAlways,
            "reject_once" => Self::RejectOnce,
            "reject_always" => Self::RejectAlways,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalOption {
    pub id: String,
    pub label: String,
    pub kind: OptionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalAnswer {
    #[serde(flatten)]
    pub decision: ApprovalDecision,
    pub by_user: String,
    pub at_ms: i64,
}

pub fn pick_option<'a>(
    options: &'a [ApprovalOption],
    decision: &ApprovalDecision,
) -> Option<&'a ApprovalOption> {
    let wanted: &[OptionKind] = match decision {
        ApprovalDecision::AllowOnce => &[OptionKind::AllowOnce],
        ApprovalDecision::AllowThread | ApprovalDecision::AllowAlways => {
            &[OptionKind::AllowAlways, OptionKind::AllowOnce]
        }
        ApprovalDecision::Deny | ApprovalDecision::DenyWithNote(_) => {
            &[OptionKind::RejectOnce, OptionKind::RejectAlways]
        }
        ApprovalDecision::Cancel => &[],
    };
    wanted.iter().find_map(|kind| {
        let mut alike = options.iter().filter(|option| option.kind == *kind);
        let first = alike.next()?;
        // Autohand calls allowing the whole session "once" too, under another id.
        let once = std::iter::once(first)
            .chain(alike)
            .find(|option| *kind == OptionKind::AllowOnce && option.id == "allow_once");
        Some(once.unwrap_or(first))
    })
}

#[cfg(test)]
mod pick_tests {
    use super::*;

    #[test]
    fn allowing_once_never_picks_the_choice_for_the_whole_session() {
        let option = |id: &str| ApprovalOption {
            id: id.into(),
            label: id.into(),
            kind: OptionKind::AllowOnce,
            warning: None,
        };
        let options = [option("allow_session"), option("allow_once")];
        let picked = pick_option(&options, &ApprovalDecision::AllowOnce).unwrap();
        assert_eq!(picked.id, "allow_once");
        let picked = pick_option(&options[..1], &ApprovalDecision::AllowOnce).unwrap();
        assert_eq!(picked.id, "allow_session");
    }
}

pub const DECLINED: &str = "The person declined this.";

pub fn declined_message(note: Option<&str>) -> String {
    match note.map(str::trim).filter(|note| !note.is_empty()) {
        Some(note) => format!("The person declined this tool call and said:\n{note}"),
        None => DECLINED.to_owned(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantScope {
    Thread,
    Always,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Grant {
    pub scope: GrantScope,
    pub engine: EngineKind,
    pub kind: RequestKind,
    pub rule: String,
    pub thread: Option<ThreadId>,
    pub channel: Option<String>,
    pub member: Option<String>,
    pub created_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskContext {
    pub engine: EngineKind,
    pub thread: ThreadId,
    pub channel: String,
    pub member: String,
    pub kind: RequestKind,
    pub rule: Option<String>,
    pub misty_tool: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Disposition {
    Allow(GrantScope),
    Ask,
    MistyTool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grants {
    grants: Vec<Grant>,
}

impl Grants {
    pub fn new(grants: Vec<Grant>) -> Self {
        Self { grants }
    }

    pub fn all(&self) -> &[Grant] {
        &self.grants
    }

    pub fn find(&self, ask: &AskContext) -> Option<&Grant> {
        let rule = ask.rule.as_deref().filter(|rule| !rule.trim().is_empty())?;
        self.grants.iter().find(|grant| {
            grant.engine == ask.engine
                && grant.kind == ask.kind
                && grant.rule == rule
                && match grant.scope {
                    GrantScope::Thread => grant.thread.as_ref() == Some(&ask.thread),
                    GrantScope::Always => {
                        grant.channel.as_deref() == Some(ask.channel.as_str())
                            && grant.member.as_deref() == Some(ask.member.as_str())
                    }
                }
        })
    }

    pub fn record(
        &mut self,
        ask: &AskContext,
        decision: &ApprovalDecision,
        now_ms: i64,
    ) -> Option<Grant> {
        let scope = decision.grant_scope()?;
        let rule = ask.rule.clone().filter(|rule| !rule.trim().is_empty())?;
        let grant = Grant {
            scope,
            engine: ask.engine,
            kind: ask.kind,
            rule,
            thread: (scope == GrantScope::Thread).then(|| ask.thread.clone()),
            channel: (scope == GrantScope::Always).then(|| ask.channel.clone()),
            member: (scope == GrantScope::Always).then(|| ask.member.clone()),
            created_ms: now_ms,
        };
        if !self.grants.iter().any(|kept| same_grant(kept, &grant)) {
            self.grants.push(grant.clone());
        }
        Some(grant)
    }

    pub fn remove(&mut self, grant: &Grant) -> bool {
        let before = self.grants.len();
        self.grants.retain(|kept| !same_grant(kept, grant));
        before != self.grants.len()
    }

    pub fn drop_thread(&mut self, thread: &ThreadId) {
        self.grants.retain(|grant| {
            grant.scope != GrantScope::Thread || grant.thread.as_ref() != Some(thread)
        });
    }
}

fn same_grant(a: &Grant, b: &Grant) -> bool {
    a.scope == b.scope
        && a.engine == b.engine
        && a.kind == b.kind
        && a.rule == b.rule
        && a.thread == b.thread
        && a.channel == b.channel
        && a.member == b.member
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Policy {
    pub grants: Grants,
}

impl Policy {
    pub fn new(grants: Grants) -> Self {
        Self { grants }
    }

    pub fn disposition(&self, ask: &AskContext) -> Disposition {
        if ask.misty_tool {
            return Disposition::MistyTool;
        }
        match self.grants.find(ask) {
            Some(grant) => Disposition::Allow(grant.scope),
            None => Disposition::Ask,
        }
    }
}

/// Formats an owner-qualified sender identity so any confirmed device of the same
/// owner can stop or steer runs (including scheduled/automation runs) without
/// allowing another person to control them.
pub fn owner_scoped_sender(owner_id: &str, device_id: &str) -> String {
    let owner = owner_id.trim();
    let device = device_id.trim();
    if owner.is_empty() {
        device.to_owned()
    } else if device.is_empty() {
        format!("owner:{owner}")
    } else {
        format!("owner:{owner}:{device}")
    }
}

fn extract_owner(identity: &str) -> Option<&str> {
    let rest = identity.strip_prefix("owner:")?;
    let owner = rest.split(':').next()?;
    (!owner.is_empty()).then_some(owner)
}

fn is_automated_turn_sender(turn_sender: &str) -> bool {
    matches!(turn_sender, "schedule" | "automation" | "bot" | "job")
        || turn_sender.starts_with("bot:")
        || turn_sender.starts_with("automation:")
}

/// Whether both are the same person. The app names its person by account alone, and other devices
/// add the device.
pub fn same_owner(one: &str, other: &str) -> bool {
    let owner = |identity| extract_owner(identity).unwrap_or(identity);
    !one.trim().is_empty() && !other.trim().is_empty() && owner(one) == owner(other)
}

pub fn may_steer_or_stop(turn_sender: &str, user: &str) -> bool {
    if user.trim().is_empty() || turn_sender.trim().is_empty() {
        return false;
    }
    is_automated_turn_sender(turn_sender) || same_owner(turn_sender, user)
}

/// Authorizes stop/steer for single-owner hosts where `same_owner_control` means
/// every confirmed device reaching the session belongs to the same owner account.
pub fn may_owner_steer_or_stop(turn_sender: &str, by: &str, same_owner_control: bool) -> bool {
    if by.trim().is_empty() || turn_sender.trim().is_empty() {
        return false;
    }
    may_steer_or_stop(turn_sender, by) || same_owner_control
}

pub fn may_answer(turn_sender: &str, user: &str, can_approve_agent_actions: bool) -> bool {
    may_steer_or_stop(turn_sender, user) || (!user.is_empty() && can_approve_agent_actions)
}

#[cfg(test)]
#[path = "approvals_tests.rs"]
mod tests;
