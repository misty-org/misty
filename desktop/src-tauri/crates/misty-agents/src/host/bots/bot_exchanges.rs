//! Bot-to-Bot collaboration (`bots.ask` and `bots.delegate`, Milestone 11).
//!
//! - `ask`: runs a small read-only turn **beside the queue** on the asking job's
//!   device (reads memory/calendar/tasks/job history only, never mutates, never asks
//!   the user, never starts another exchange chain, billed to the asking Bot's daily usage).
//! - `delegate`: enforces maximum depth 2 (matching `owner_runs.go`), carries `parent_run_id`,
//!   checks `from_outside` privilege escalation via `crate::tools::evaluate_call`, intersects
//!   `sender_mode.stricter(target_mode)`, releases sender queue lock while waiting,
//!   enqueues signed `bot.delegate` entry on target Bot's `default_device_id` with
//!   24-hour expiry, and links parent Stop to cancel child exchanges immediately!

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::tools::{
    evaluate_call, BotCardScope, CallerKind, DocumentDecision, GateDecision, GateInput,
    PermissionMode, TaintState,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::host::bots::bot_jobs::LocalJobDb;
use crate::host::runs::wakes::{PersistedParentLink, WakeSources, WakeStore};

#[path = "agent_relay.rs"]
pub mod relay;

/// Maximum nesting depth for Bot-to-Bot delegation / child runs (aligned with server `maxRunDepth = 2`).
pub const MAX_DELEGATION_DEPTH: u32 = 2;
/// Delegated jobs expire after 24 hours if not completed.
pub const DELEGATE_EXPIRY_SECS: u64 = 24 * 60 * 60;

/// Strict read-only tool allowlist available during a `bots.ask` beside-the-queue turn,
/// derived directly from `misty_tools`.
pub fn ask_read_only_tools() -> Vec<String> {
    crate::tools::ask_read_only_tools()
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExchangeError {
    SameBot,
    DepthExceeded,
    ApprovalRequired(String),
    Denied(String),
    TargetHasNoDevice(String),
    UsageLimit(String),
}

impl std::fmt::Display for ExchangeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SameBot => write!(f, "A Bot cannot ask or delegate to itself."),
            Self::DepthExceeded => {
                write!(
                    f,
                    "Nested Bot-to-Bot delegation is disallowed (maximum depth is {MAX_DELEGATION_DEPTH})."
                )
            }
            Self::ApprovalRequired(why) => write!(f, "Owner approval required: {why}"),
            Self::Denied(why) => write!(f, "Bot exchange denied: {why}"),
            Self::TargetHasNoDevice(bot) => {
                write!(f, "Target Bot '{bot}' has no assigned default computer.")
            }
            Self::UsageLimit(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for ExchangeError {}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AskRequest {
    pub from_bot_id: String,
    pub from_job_id: String,
    pub from_provider: String,
    pub from_daily_minutes_limit: i64,
    pub from_daily_usd_limit_cents: i64,
    pub to_bot_id: String,
    pub question: String,
    /// True if the asking job itself is already a `bots.ask` turn (chains are forbidden!).
    pub inside_ask_turn: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AskPlan {
    pub exchange_id: String,
    pub from_bot_id: String,
    pub to_bot_id: String,
    pub run_beside_queue: bool,
    pub allowed_tools: Vec<String>,
    pub billed_to_bot_id: String,
    pub may_ask_user: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DelegateRequest {
    pub from_caller: CallerKind,
    /// Empty for an ordinary chat.
    pub from_bot_id: String,
    /// The conversation the answer goes back to.
    #[serde(default)]
    pub from_session_id: String,
    pub from_job_id: String,
    pub from_origin_kind: String,
    pub from_parent_job_id: String,
    /// The first run of the job, which every run it leads to belongs to.
    #[serde(default)]
    pub from_family_id: String,
    /// What the agent calls this request. A repeat of it is the same exchange.
    #[serde(default)]
    pub request_id: String,
    #[serde(default)]
    pub from_depth: u32,
    pub from_mode: PermissionMode,
    pub from_card: BotCardScope,
    pub from_taint: TaintState,
    pub to_bot_id: String,
    pub to_default_device_id: Option<String>,
    pub to_mode: PermissionMode,
    pub to_card: BotCardScope,
    pub prompt: String,
    pub space_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelegatePlan {
    pub exchange_id: String,
    pub from_bot_id: String,
    pub from_job_id: String,
    pub parent_run_id: String,
    pub depth: u32,
    pub to_bot_id: String,
    pub target_device_id: String,
    pub effective_mode: PermissionMode,
    pub release_sender_queue_lock: bool,
    pub expires_at_secs: u64,
    pub taint_private: bool,
    pub taint_outside: bool,
    pub taint_sources: Vec<String>,
}

pub fn mode_to_str(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::Bypass => "bypass",
        PermissionMode::ApprovedAhead => "approved_ahead",
        PermissionMode::Ask => "ask",
    }
}

pub fn parse_permission_mode(raw: &str) -> PermissionMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "bypass" | "full_access" | "full-access" => PermissionMode::Bypass,
        "approved_ahead" | "approved-ahead" | "accept_edits" | "accept-edits" => {
            PermissionMode::ApprovedAhead
        }
        _ => PermissionMode::Ask,
    }
}

/// Signed `bot.delegate` queued message args sent to the target Bot's chosen computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotDelegatePayload {
    pub session: String,
    pub bot_id: String,
    pub exchange_id: String,
    pub from_bot_id: String,
    pub from_job_id: String,
    #[serde(default)]
    pub from_session_id: String,
    #[serde(default)]
    pub from_device_id: String,
    #[serde(default)]
    pub family_id: String,
    #[serde(default)]
    pub parent_run_id: String,
    #[serde(default = "default_depth")]
    pub depth: u32,
    #[serde(default = "default_mode_str")]
    pub effective_mode: String,
    pub text: String,
    #[serde(default)]
    pub taint_private: bool,
    #[serde(default)]
    pub taint_outside: bool,
    #[serde(default)]
    pub taint_sources: Vec<String>,
    /// Everything it read, in full. The three fields above are what older computers read.
    #[serde(default)]
    pub reads: WakeSources,
    #[serde(default)]
    pub expires_at_secs: u64,
}

fn default_depth() -> u32 {
    1
}
fn default_mode_str() -> String {
    "ask".to_owned()
}

fn sources_of(reads: &WakeSources, private: bool, outside: bool, labels: &[String]) -> WakeSources {
    let mut sources = reads.clone();
    sources.merge(&WakeSources {
        taint_private: private,
        taint_outside: outside,
        labels: labels.to_vec(),
        ..WakeSources::default()
    });
    sources
}

impl BotDelegatePayload {
    pub fn wake_sources(&self) -> WakeSources {
        sources_of(
            &self.reads,
            self.taint_private,
            self.taint_outside,
            &self.taint_sources,
        )
    }
}

/// Signed `bot.answer` queued message args sent back to the original Bot's computer when a
/// delegated Bot finishes (so the server alone can NEVER forge a wake/turn).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotAnswerPayload {
    pub session: String,
    pub bot_id: String,
    pub exchange_id: String,
    pub from_bot_id: String,
    pub to_job_id: String,
    pub parent_job_id: String,
    #[serde(default)]
    pub family_id: String,
    pub state: String,
    pub summary: String,
    #[serde(default)]
    pub taint_private: bool,
    #[serde(default)]
    pub taint_outside: bool,
    #[serde(default)]
    pub taint_sources: Vec<String>,
    /// Everything it read, in full. The three fields above are what older computers read.
    #[serde(default)]
    pub reads: WakeSources,
    #[serde(default)]
    pub working_seconds: i64,
    #[serde(default)]
    pub cost_cents: i64,
}

impl BotAnswerPayload {
    pub fn wake_sources(&self) -> WakeSources {
        let mut sources = sources_of(
            &self.reads,
            self.taint_private,
            self.taint_outside,
            &self.taint_sources,
        );
        let label = format!("bot:{}", self.from_bot_id);
        if !self.from_bot_id.is_empty() && !sources.labels.contains(&label) {
            sources.labels.push(label);
        }
        sources
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackedChildDelegation {
    pub exchange_id: String,
    pub parent_job_id: String,
    pub child_bot_id: String,
    pub child_device_id: String,
    pub child_queue_entry_id: String,
    pub canceled: bool,
    pub expires_at_secs: u64,
}

impl From<PersistedParentLink> for TrackedChildDelegation {
    fn from(link: PersistedParentLink) -> Self {
        Self {
            exchange_id: link.exchange_id,
            parent_job_id: link.parent_job_id,
            child_bot_id: link.child_bot_id,
            child_device_id: link.child_device_id,
            child_queue_entry_id: link.child_queue_entry_id,
            canceled: link.canceled,
            expires_at_secs: link.expires_at_secs,
        }
    }
}

pub type DelegateEnqueueHook = Arc<dyn Fn(PersistedParentLink) + Send + Sync>;

#[derive(Default)]
pub struct BotExchangeCoordinator {
    /// Maps parent_job_id -> active child delegations (in-memory cache, backed by SQLite `wakes`).
    children_by_parent: Mutex<HashMap<String, Vec<TrackedChildDelegation>>>,
    /// Pending link details before `bind_child_queue_entry` triggers signed enqueue.
    pending_links: Mutex<HashMap<String, PersistedParentLink>>,
    /// Durable SQLite store so parent links survive host restarts.
    wakes: Option<Arc<WakeStore>>,
    /// Hook called once `bind_child_queue_entry` runs to enqueue a signed `bot.delegate` message.
    enqueue_hook: Mutex<Option<DelegateEnqueueHook>>,
    /// Active inter-agent message hop tracker preventing cycles (`A -> B -> A`) and runaway chains.
    message_cycles: relay::AgentMessageCycleGuard,
}

impl BotExchangeCoordinator {
    pub fn with_store(wakes: Arc<WakeStore>) -> Self {
        Self {
            children_by_parent: Mutex::new(HashMap::new()),
            pending_links: Mutex::new(HashMap::new()),
            wakes: Some(wakes),
            enqueue_hook: Mutex::new(None),
            message_cycles: relay::AgentMessageCycleGuard::default(),
        }
    }

    pub fn message_cycles(&self) -> &relay::AgentMessageCycleGuard {
        &self.message_cycles
    }

    pub fn attach_enqueue_hook(&self, hook: DelegateEnqueueHook) {
        *lock(&self.enqueue_hook) = Some(hook);
    }

    /// Validates and builds a `bots.ask` execution plan that runs read-only BESIDE
    /// the queue on the asking job's device, billed to the asking Bot.
    pub fn plan_ask(
        &self,
        req: &AskRequest,
        local_db: Option<&LocalJobDb>,
    ) -> Result<AskPlan, ExchangeError> {
        if req.from_bot_id == req.to_bot_id {
            return Err(ExchangeError::SameBot);
        }
        if req.inside_ask_turn {
            return Err(ExchangeError::DepthExceeded);
        }
        if req.question.trim().is_empty() {
            return Err(ExchangeError::Denied(
                "Ask question cannot be empty.".into(),
            ));
        }
        if let Some(db) = local_db {
            db.check_daily_cap(
                &req.from_bot_id,
                &req.from_provider,
                req.from_daily_minutes_limit,
                req.from_daily_usd_limit_cents,
                None,
            )
            .map_err(ExchangeError::UsageLimit)?;
        }
        Ok(AskPlan {
            exchange_id: crate::host::remote::remote_control::random_id("bex_"),
            from_bot_id: req.from_bot_id.clone(),
            to_bot_id: req.to_bot_id.clone(),
            run_beside_queue: true,
            allowed_tools: ask_read_only_tools(),
            billed_to_bot_id: req.from_bot_id.clone(),
            may_ask_user: false,
        })
    }

    /// Validates a `bots.delegate` request:
    /// - Enforces depth <= 2 (aligned with server `maxRunDepth = 2`).
    /// - Evaluates `crate::tools::evaluate_call` (enforcing `from_outside` privilege escalation!).
    /// - Intersects `from_mode.stricter(to_mode)`.
    /// - Releases sender queue lock while waiting and sets 24-hour expiry.
    /// - Persists parent link to SQLite so Stop cancels child delegations even after restart!
    ///
    /// `owner_approved_escalation = true` when the owner has already signed an explicit
    /// `DOMAIN_APPROVAL_ANSWER` for this call in `HostMcpServer`, and `document` carrying
    /// the evaluated `Page::Bots` permission decision.
    pub fn plan_delegate_with_approval(
        &self,
        req: &DelegateRequest,
        owner_approved_escalation: bool,
        document: Option<&DocumentDecision>,
    ) -> Result<DelegatePlan, ExchangeError> {
        if req.from_bot_id == req.to_bot_id {
            return Err(ExchangeError::SameBot);
        }
        // Depth <= 2 enforcement (matching server `maxRunDepth = 2`).
        let current_depth = if req.from_depth > 0 {
            req.from_depth
        } else if req.from_origin_kind == "bot" || !req.from_parent_job_id.trim().is_empty() {
            1
        } else {
            0
        };
        let next_depth = current_depth.saturating_add(1);
        if next_depth > MAX_DELEGATION_DEPTH {
            return Err(ExchangeError::DepthExceeded);
        }
        let target_device_id = req
            .to_default_device_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| ExchangeError::TargetHasNoDevice(req.to_bot_id.clone()))?
            .to_owned();

        let params = json!({
            "toBotId": req.to_bot_id,
            "prompt": req.prompt,
            "spaceIds": req.space_ids,
        });
        let gate_input = GateInput {
            caller: req.from_caller,
            mode: req.from_mode,
            domain: "bots",
            action: "delegate",
            params: &params,
            taint: &req.from_taint,
            card: &req.from_card,
            target_bot_card: Some(&req.to_card),
            involved_teams: None,
            script_is_approved: false,
            document,
            tab_url: None,
        };
        match evaluate_call(&gate_input) {
            GateDecision::Allow => {}
            GateDecision::Ask { .. } if owner_approved_escalation => {}
            GateDecision::Ask { reason, .. } => {
                return Err(ExchangeError::ApprovalRequired(reason))
            }
            GateDecision::Deny { reason } | GateDecision::LimitReached { reason } => {
                return Err(ExchangeError::Denied(reason));
            }
            GateDecision::ReadFirst { reason, .. } => return Err(ExchangeError::Denied(reason)),
        }

        let effective_mode = req.from_mode.stricter(req.to_mode);
        let expires_at_secs = now_secs().saturating_add(DELEGATE_EXPIRY_SECS);
        let family_id = [
            &req.from_family_id,
            &req.from_parent_job_id,
            &req.from_job_id,
        ]
        .into_iter()
        .map(|id| id.trim())
        .find(|id| !id.is_empty())
        .unwrap_or_default()
        .to_owned();
        let exchange_id = if req.request_id.is_empty() {
            crate::host::remote::remote_control::random_id("bex_")
        } else {
            let mut named = Sha256::new();
            named.update(family_id.as_bytes());
            named.update([0u8]);
            named.update(req.request_id.as_bytes());
            format!("bex_{}", &hex::encode(named.finalize())[..32])
        };
        let taint_private = req.from_taint.is_private();
        let taint_outside = req.from_taint.from_outside;
        let taint_sources = req.from_taint.labels();
        let plan = DelegatePlan {
            exchange_id: exchange_id.clone(),
            from_bot_id: req.from_bot_id.clone(),
            from_job_id: req.from_job_id.clone(),
            parent_run_id: req.from_job_id.clone(),
            depth: next_depth,
            to_bot_id: req.to_bot_id.clone(),
            target_device_id: target_device_id.clone(),
            effective_mode,
            release_sender_queue_lock: true,
            expires_at_secs,
            taint_private,
            taint_outside,
            taint_sources: taint_sources.clone(),
        };
        let link = PersistedParentLink {
            exchange_id: exchange_id.clone(),
            parent_job_id: req.from_job_id.clone(),
            family_id,
            from_bot_id: req.from_bot_id.clone(),
            from_session_id: req.from_session_id.clone(),
            child_bot_id: req.to_bot_id.clone(),
            child_device_id: target_device_id.clone(),
            child_queue_entry_id: String::new(),
            prompt: req.prompt.clone(),
            effective_mode: mode_to_str(effective_mode).to_owned(),
            depth: next_depth,
            taint_private,
            taint_outside,
            taint_sources,
            enqueued: false,
            canceled: false,
            expires_at_secs,
            reads: WakeSources::from_taint(&req.from_taint),
        };
        if let Some(ref wakes) = self.wakes {
            wakes
                .save_parent_link(&link)
                .map_err(ExchangeError::Denied)?;
        }
        lock(&self.pending_links).insert(exchange_id.clone(), link);
        lock(&self.children_by_parent)
            .entry(req.from_job_id.clone())
            .or_default()
            .push(TrackedChildDelegation {
                exchange_id,
                parent_job_id: req.from_job_id.clone(),
                child_bot_id: req.to_bot_id.clone(),
                child_device_id: target_device_id,
                child_queue_entry_id: String::new(),
                canceled: false,
                expires_at_secs,
            });
        Ok(plan)
    }

    pub fn bind_child_queue_entry(
        &self,
        parent_job_id: &str,
        exchange_id: &str,
        queue_entry_id: String,
    ) {
        if let Some(list) = lock(&self.children_by_parent).get_mut(parent_job_id) {
            if let Some(item) = list.iter_mut().find(|c| c.exchange_id == exchange_id) {
                item.child_queue_entry_id = queue_entry_id.clone();
            }
        }
        let persisted = self
            .wakes
            .as_ref()
            .and_then(|w| {
                w.bind_parent_link_queue_entry(exchange_id, &queue_entry_id)
                    .ok()
            })
            .flatten()
            .or_else(|| {
                let mut map = lock(&self.pending_links);
                let mut link = map.remove(exchange_id)?;
                link.child_queue_entry_id = queue_entry_id;
                Some(link)
            });
        if let Some(link) = persisted {
            lock(&self.pending_links).remove(exchange_id);
            if !link.canceled {
                if let Some(hook) = lock(&self.enqueue_hook).clone() {
                    hook(link);
                }
            }
        }
    }

    /// The other Bot answered, so there is nothing left to cancel.
    pub(crate) fn answered(&self, exchange_id: &str) {
        lock(&self.pending_links).remove(exchange_id);
        lock(&self.children_by_parent).retain(|_, children| {
            children.retain(|child| child.exchange_id != exchange_id);
            !children.is_empty()
        });
        if let Some(wakes) = &self.wakes {
            if let Err(why) = wakes.close_parent_link(exchange_id) {
                tracing::warn!(%exchange_id, %why, "an answered request couldn't be closed");
            }
        }
    }

    /// Cancels all child delegations spawned by `parent_job_id` when the parent job is stopped,
    /// merging both in-memory entries and SQLite-persisted parent links so Stop survives restarts!
    pub(crate) fn cancel_children_of(&self, parent_job_id: &str) -> Vec<TrackedChildDelegation> {
        let mut canceled = Vec::new();
        let mut seen = std::collections::HashSet::new();
        {
            let mut map = lock(&self.children_by_parent);
            if let Some(list) = map.get_mut(parent_job_id) {
                for item in list.iter_mut() {
                    if !item.canceled {
                        item.canceled = true;
                        seen.insert(item.exchange_id.clone());
                        canceled.push(item.clone());
                    }
                }
            }
        }
        if let Some(ref wakes) = self.wakes {
            if let Ok(links) = wakes.cancel_parent_links_of(parent_job_id) {
                for link in links {
                    if seen.insert(link.exchange_id.clone()) {
                        canceled.push(TrackedChildDelegation::from(link));
                    }
                }
            }
        }
        canceled
    }

    pub(crate) fn cancel_all(&self) -> Vec<TrackedChildDelegation> {
        let mut canceled = Vec::new();
        let mut seen = std::collections::HashSet::new();
        {
            let mut map = lock(&self.children_by_parent);
            for list in map.values_mut() {
                for item in list.iter_mut() {
                    if !item.canceled {
                        item.canceled = true;
                        seen.insert(item.exchange_id.clone());
                        canceled.push(item.clone());
                    }
                }
            }
        }
        if let Some(ref wakes) = self.wakes {
            if let Ok(links) = wakes.cancel_all_parent_links() {
                for link in links {
                    if seen.insert(link.exchange_id.clone()) {
                        canceled.push(TrackedChildDelegation::from(link));
                    }
                }
            }
        }
        canceled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ask_runs_beside_queue_read_only_refuses_chains_and_bills_asking_bot() {
        let dir = tempfile::tempdir().unwrap();
        let db = LocalJobDb::open(dir.path(), "owner_1");
        let coord = BotExchangeCoordinator::default();
        let req = AskRequest {
            from_bot_id: "bot_planner".into(),
            from_job_id: "job_1".into(),
            from_provider: "claude".into(),
            from_daily_minutes_limit: 60,
            from_daily_usd_limit_cents: 500,
            to_bot_id: "bot_coder".into(),
            question: "Which test failed yesterday?".into(),
            inside_ask_turn: false,
        };
        let plan = coord.plan_ask(&req, Some(&db)).unwrap();
        assert!(plan.run_beside_queue);
        assert!(!plan.may_ask_user);
        assert_eq!(plan.billed_to_bot_id, "bot_planner");
        assert!(plan.allowed_tools.contains(&"bots.job_history".to_owned()));
        assert!(!plan.allowed_tools.iter().any(|t| t.contains("write")));

        let mut chained = req;
        chained.inside_ask_turn = true;
        assert_eq!(
            coord.plan_ask(&chained, Some(&db)).unwrap_err(),
            ExchangeError::DepthExceeded
        );
    }

    #[test]
    fn delegate_enforces_depth_2_taint_escalation_stricter_mode_and_parent_stop_cancel() {
        use crate::tools::{Page, Verdict};

        let coord = BotExchangeCoordinator::default();
        let low_card = BotCardScope::default();
        let high_card = BotCardScope {
            has_command_line: true,
            ..BotCardScope::default()
        };
        let bots_yes = DocumentDecision {
            page: Page::Bots,
            rule: "ask_bots".into(),
            space_id: String::new(),
            space_name: String::new(),
            verdict: Verdict::Yes,
            reason: String::new(),
            version: "1".into(),
            from: Vec::new(),
            kept: false,
        };

        // Tainted (`from_outside`) delegating to a more powerful Bot asks for approval even when
        // the Bots permissions document allows delegation!
        let mut outside_taint = TaintState::default();
        outside_taint.read_outside("browser.read");
        let escalated = DelegateRequest {
            from_caller: CallerKind::Bot,
            from_session_id: String::new(),
            from_family_id: String::new(),
            request_id: String::new(),
            from_bot_id: "bot_reader".into(),
            from_job_id: "job_parent".into(),
            from_origin_kind: "user".into(),
            from_parent_job_id: String::new(),
            from_depth: 0,
            from_mode: PermissionMode::Bypass,
            from_card: low_card.clone(),
            from_taint: outside_taint,
            to_bot_id: "bot_coder".into(),
            to_default_device_id: Some("dev_mac".into()),
            to_mode: PermissionMode::ApprovedAhead,
            to_card: high_card.clone(),
            prompt: "Run cargo test".into(),
            space_ids: vec![],
        };
        match coord.plan_delegate_with_approval(&escalated, false, Some(&bots_yes)) {
            Err(ExchangeError::ApprovalRequired(why)) => {
                assert!(why.contains("outside text"), "{why}");
            }
            other => panic!("expected outside-text approval prompt, got {other:?}"),
        }

        // Without an evaluated Bots permissions document, even a clean delegation fails closed.
        let mut clean = escalated.clone();
        clean.from_taint = TaintState::default();
        assert!(matches!(
            coord.plan_delegate_with_approval(&clean, false, None),
            Err(ExchangeError::ApprovalRequired(_))
        ));

        // Clean delegation at depth 1 succeeds with an allowing Bots document, intersects stricter
        // mode, releases sender queue lock, and cancels on parent stop.
        let plan = coord
            .plan_delegate_with_approval(&clean, false, Some(&bots_yes))
            .unwrap();
        assert_eq!(plan.effective_mode, PermissionMode::ApprovedAhead);
        assert_eq!(plan.parent_run_id, "job_parent");
        assert_eq!(plan.depth, 1);
        assert!(plan.release_sender_queue_lock);
        assert_eq!(plan.target_device_id, "dev_mac");

        let canceled = coord.cancel_children_of("job_parent");
        assert_eq!(canceled.len(), 1);
        assert_eq!(canceled[0].exchange_id, plan.exchange_id);

        // Depth 2: a depth-1 delegated child job may delegate once more (reaching depth 2).
        let mut level2 = clean.clone();
        level2.from_job_id = "job_child_1".into();
        level2.from_origin_kind = "bot".into();
        level2.from_parent_job_id = "job_parent".into();
        level2.from_depth = 1;
        let plan2 = coord
            .plan_delegate_with_approval(&level2, false, Some(&bots_yes))
            .unwrap();
        assert_eq!(plan2.depth, 2);
        assert_eq!(plan2.parent_run_id, "job_child_1");

        // Depth 3: a depth-2 delegated job cannot delegate again!
        let mut level3 = level2;
        level3.from_job_id = "job_child_2".into();
        level3.from_depth = 2;
        assert_eq!(
            coord.plan_delegate_with_approval(&level3, false, Some(&bots_yes)),
            Err(ExchangeError::DepthExceeded)
        );
    }

    #[test]
    fn persisted_parent_links_survive_restart_for_stop() {
        use crate::tools::{Page, Verdict};
        let dir = tempfile::tempdir().unwrap();
        let bots_yes = DocumentDecision {
            page: Page::Bots,
            rule: "ask_bots".into(),
            space_id: String::new(),
            space_name: String::new(),
            verdict: Verdict::Yes,
            reason: String::new(),
            version: "1".into(),
            from: Vec::new(),
            kept: false,
        };
        let req = DelegateRequest {
            from_caller: CallerKind::Bot,
            from_session_id: String::new(),
            from_family_id: String::new(),
            request_id: String::new(),
            from_bot_id: "bot_a".into(),
            from_job_id: "job_root".into(),
            from_origin_kind: "user".into(),
            from_parent_job_id: String::new(),
            from_depth: 0,
            from_mode: PermissionMode::ApprovedAhead,
            from_card: BotCardScope::default(),
            from_taint: TaintState::default(),
            to_bot_id: "bot_b".into(),
            to_default_device_id: Some("dev_mac".into()),
            to_mode: PermissionMode::Ask,
            to_card: BotCardScope::default(),
            prompt: "Review the PR".into(),
            space_ids: vec![],
        };
        let exchange_id = {
            let wakes = WakeStore::open(dir.path(), "owner_1");
            let coord = BotExchangeCoordinator::with_store(wakes);
            let plan = coord
                .plan_delegate_with_approval(&req, false, Some(&bots_yes))
                .unwrap();
            coord.bind_child_queue_entry("job_root", &plan.exchange_id, "q_child_1".into());
            plan.exchange_id
        };
        // Simulate host restart with fresh coordinator backed by the same SQLite database.
        let reloaded_wakes = WakeStore::open(dir.path(), "owner_1");
        let reloaded_coord = BotExchangeCoordinator::with_store(reloaded_wakes);
        let canceled = reloaded_coord.cancel_children_of("job_root");
        assert_eq!(canceled.len(), 1);
        assert_eq!(canceled[0].exchange_id, exchange_id);
        assert_eq!(canceled[0].child_queue_entry_id, "q_child_1");
        // Calling cancel a second time returns nothing.
        assert!(reloaded_coord.cancel_children_of("job_root").is_empty());
    }
}
