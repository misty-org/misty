//! Bot-to-Bot collaboration (`bots.ask` and `bots.delegate`, Milestone 11).
//!
//! - `ask`: runs a small read-only turn **beside the queue** on the asking job's
//!   device (reads memory/calendar/tasks/job history only, never mutates, never asks
//!   the user, never starts another exchange chain, billed to the asking Bot's daily usage).
//! - `delegate`: enforces depth 1 (refuses nested delegation), checks `from_outside`
//!   privilege escalation via `misty_tools::evaluate_call`, intersects
//!   `sender_mode.stricter(target_mode)`, releases sender queue lock while waiting,
//!   enqueues signed `bot.delegate` entry on target Bot's `default_device_id` with
//!   24-hour expiry, and links parent Stop to cancel child exchanges immediately!

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use misty_tools::{
    evaluate_call, BotCardScope, CallerKind, GateDecision, GateInput, PermissionMode, TaintState,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::bot_jobs::{today_day_key, LocalJobDb};

/// Delegated jobs expire after 24 hours if not completed.
pub const DELEGATE_EXPIRY_SECS: u64 = 24 * 60 * 60;

/// Strict read-only tool allowlist available during a `bots.ask` beside-the-queue turn.
pub const ASK_READ_ONLY_TOOLS: &[&str] = &[
    "memory.list",
    "memory.read",
    "memory.search",
    "calendar.read",
    "calendar.availability",
    "teams.list",
    "teams.get",
    "teams.task_list",
    "teams.task_get",
    "teams.task_search",
    "teams.project_list",
    "teams.project_get",
    "bots.job_history",
];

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
                    "Nested Bot-to-Bot delegation is disallowed (maximum depth is 1)."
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
    pub from_bot_id: String,
    pub from_job_id: String,
    pub from_origin_kind: String,
    pub from_parent_job_id: String,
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
    pub to_bot_id: String,
    pub target_device_id: String,
    pub effective_mode: PermissionMode,
    pub release_sender_queue_lock: bool,
    pub expires_at_secs: u64,
    pub taint_private: bool,
    pub taint_outside: bool,
    pub taint_sources: Vec<String>,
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

#[derive(Default)]
pub struct BotExchangeCoordinator {
    /// Maps parent_job_id -> active child delegations so parent Stop cancels children!
    children_by_parent: Mutex<HashMap<String, Vec<TrackedChildDelegation>>>,
}

impl BotExchangeCoordinator {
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
            exchange_id: crate::remote_control::random_id("bex_"),
            from_bot_id: req.from_bot_id.clone(),
            to_bot_id: req.to_bot_id.clone(),
            run_beside_queue: true,
            allowed_tools: ASK_READ_ONLY_TOOLS
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            billed_to_bot_id: req.from_bot_id.clone(),
            may_ask_user: false,
        })
    }

    /// Bills a completed `bots.ask` turn's duration & cost to the ASKING Bot.
    pub fn record_ask_billing(
        &self,
        local_db: &LocalJobDb,
        asking_bot_id: &str,
        working_seconds: i64,
        cost_cents: i64,
    ) -> Result<(), String> {
        let day = today_day_key();
        local_db
            .add_daily_usage(asking_bot_id, &day, working_seconds, cost_cents)
            .map(|_| ())
    }

    /// Validates a `bots.delegate` request:
    /// - Enforces depth 1 (no nested delegations).
    /// - Evaluates `misty_tools::evaluate_call` (enforcing `from_outside` privilege escalation!).
    /// - Intersects `from_mode.stricter(to_mode)`.
    /// - Releases sender queue lock while waiting and sets 24-hour expiry.
    pub fn plan_delegate(&self, req: &DelegateRequest) -> Result<DelegatePlan, ExchangeError> {
        self.plan_delegate_with_approval(req, false)
    }

    /// Same as `plan_delegate`, with `owner_approved_escalation = true` when the owner has
    /// already signed an explicit `DOMAIN_APPROVAL_ANSWER` for this call in `HostMcpServer`.
    pub fn plan_delegate_with_approval(
        &self,
        req: &DelegateRequest,
        owner_approved_escalation: bool,
    ) -> Result<DelegatePlan, ExchangeError> {
        if req.from_bot_id == req.to_bot_id {
            return Err(ExchangeError::SameBot);
        }
        // Depth 1 enforcement: a job originated by another Bot cannot delegate again!
        if req.from_origin_kind == "bot" || !req.from_parent_job_id.trim().is_empty() {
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
            caller: CallerKind::Bot,
            mode: req.from_mode,
            domain: "bots",
            action: "delegate",
            params: &params,
            taint: &req.from_taint,
            card: &req.from_card,
            target_bot_card: Some(&req.to_card),
            target_is_public_memory: false,
            involved_teams: None,
            automation_has_script: false,
            script_is_approved: false,
        };
        match evaluate_call(&gate_input) {
            GateDecision::Allow => {}
            GateDecision::Ask { .. } if owner_approved_escalation => {}
            GateDecision::Ask { reason } => return Err(ExchangeError::ApprovalRequired(reason)),
            GateDecision::Deny { reason } => return Err(ExchangeError::Denied(reason)),
        }

        let effective_mode = req.from_mode.stricter(req.to_mode);
        let exchange_id = crate::remote_control::random_id("bex_");
        let expires_at_secs = now_secs().saturating_add(DELEGATE_EXPIRY_SECS);
        let plan = DelegatePlan {
            exchange_id: exchange_id.clone(),
            from_bot_id: req.from_bot_id.clone(),
            from_job_id: req.from_job_id.clone(),
            to_bot_id: req.to_bot_id.clone(),
            target_device_id: target_device_id.clone(),
            effective_mode,
            release_sender_queue_lock: true,
            expires_at_secs,
            taint_private: req.from_taint.private,
            taint_outside: req.from_taint.from_outside,
            taint_sources: req.from_taint.sources.clone(),
        };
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
                item.child_queue_entry_id = queue_entry_id;
            }
        }
    }

    /// Cancels all child delegations spawned by `parent_job_id` when the parent job is stopped.
    pub(crate) fn cancel_children_of(&self, parent_job_id: &str) -> Vec<TrackedChildDelegation> {
        let mut map = lock(&self.children_by_parent);
        let Some(list) = map.get_mut(parent_job_id) else {
            return Vec::new();
        };
        let mut canceled = Vec::new();
        for item in list.iter_mut() {
            if !item.canceled {
                item.canceled = true;
                canceled.push(item.clone());
            }
        }
        canceled
    }

    pub(crate) fn cancel_all(&self) -> Vec<TrackedChildDelegation> {
        let mut map = lock(&self.children_by_parent);
        let mut canceled = Vec::new();
        for list in map.values_mut() {
            for item in list.iter_mut() {
                if !item.canceled {
                    item.canceled = true;
                    canceled.push(item.clone());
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

        coord
            .record_ask_billing(&db, "bot_planner", 45, 12)
            .unwrap();
        let usage = db.daily_usage("bot_planner", &today_day_key()).unwrap();
        assert_eq!(usage.working_seconds, 45);
        assert_eq!(usage.cost_cents, 12);

        let mut chained = req;
        chained.inside_ask_turn = true;
        assert_eq!(
            coord.plan_ask(&chained, Some(&db)).unwrap_err(),
            ExchangeError::DepthExceeded
        );
    }

    #[test]
    fn delegate_enforces_depth_1_taint_escalation_stricter_mode_and_parent_stop_cancel() {
        let coord = BotExchangeCoordinator::default();
        let low_card = BotCardScope::default();
        let high_card = BotCardScope {
            has_command_line: true,
            ..BotCardScope::default()
        };

        // Tainted (`from_outside`) delegating to a more powerful Bot asks for approval!
        let escalated = DelegateRequest {
            from_bot_id: "bot_reader".into(),
            from_job_id: "job_parent".into(),
            from_origin_kind: "user".into(),
            from_parent_job_id: String::new(),
            from_mode: PermissionMode::Bypass,
            from_card: low_card.clone(),
            from_taint: TaintState {
                private: false,
                from_outside: true,
                sources: vec!["browser.read".into()],
            },
            to_bot_id: "bot_coder".into(),
            to_default_device_id: Some("dev_mac".into()),
            to_mode: PermissionMode::ApprovedAhead,
            to_card: high_card.clone(),
            prompt: "Run cargo test".into(),
            space_ids: vec![],
        };
        assert!(matches!(
            coord.plan_delegate(&escalated),
            Err(ExchangeError::ApprovalRequired(_))
        ));

        // Clean delegation succeeds, intersects stricter mode, releases sender queue lock, and cancels on parent stop.
        let mut clean = escalated.clone();
        clean.from_taint.from_outside = false;
        let plan = coord.plan_delegate(&clean).unwrap();
        assert_eq!(plan.effective_mode, PermissionMode::ApprovedAhead);
        assert!(plan.release_sender_queue_lock);
        assert_eq!(plan.target_device_id, "dev_mac");

        let canceled = coord.cancel_children_of("job_parent");
        assert_eq!(canceled.len(), 1);
        assert_eq!(canceled[0].exchange_id, plan.exchange_id);

        // Depth 1: a delegated child job cannot delegate again!
        let mut nested = clean;
        nested.from_origin_kind = "bot".into();
        nested.from_parent_job_id = "job_parent".into();
        assert_eq!(
            coord.plan_delegate(&nested),
            Err(ExchangeError::DepthExceeded)
        );
    }
}
