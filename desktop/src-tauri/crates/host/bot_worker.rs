//! Authoritative durable Bot controller running on the Bot's dedicated computer (host C).
//!
//! Owns durable scheduling, cross-device delegation tracking, restart recovery,
//! and single-use approval/denial decision enforcement. Persisted atomically to
//! `<host-dir>/bot_controller_state.json` so Bot work continues and recovers
//! cleanly even when all desktop and mobile viewers are closed.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const STATE_FILE: &str = "bot_controller_state.json";
const KEPT_RUNS: usize = 100;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DurableDelegationApproval {
    pub request_id: String,
    pub tool: String,
    pub summary: String,
    pub status: String, // "pending" | "decided"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_at_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DurableBotDelegation {
    pub delegation_id: String,
    pub bot_id: String,
    pub parent_request_id: String,
    pub child_request_id: String,
    pub run_id: String,
    pub target_device_id: String,
    pub target_device_name: String,
    pub target_workspace_id: String,
    pub target_workspace_name: String,
    pub target_session_id: String,
    pub provider: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    pub prompt: String,
    /// accepted | running | needs_input | completed | failed | canceled | offline_blocked
    pub status: String,
    #[serde(default)]
    pub output: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub pending_approvals: Vec<DurableDelegationApproval>,
    #[serde(default)]
    pub needs_review: bool,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// What a schedule needs to start its Bot while Misty is closed everywhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct BotRunSetup {
    pub session_id: String,
    pub provider: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DurableBotSchedule {
    pub id: String,
    pub bot_id: String,
    pub name: String,
    pub prompt: String,
    pub cron: String,
    pub timezone: String,
    #[serde(default)]
    pub retry_limit: u32,
    /// skip | run_once | catch_up
    pub missed_run_policy: String,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<BotRunSetup>,
    /// Times up to here were already looked at.
    #[serde(default)]
    pub checked_until_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_at_ms: Option<u64>,
    /// running | completed | failed | canceled
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_outcome: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// One run a schedule started, kept so the Bot's thread can show it later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ScheduledRun {
    pub occurrence_id: String,
    pub schedule_id: String,
    pub bot_id: String,
    pub run_id: String,
    pub due_iso: String,
    pub prompt: String,
    /// running | completed | failed | canceled
    pub outcome: String,
    #[serde(default)]
    pub reply: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub started_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at_ms: Option<u64>,
}

/// A run to start now.
#[derive(Debug, Clone)]
pub(crate) struct DueRun {
    pub run: ScheduledRun,
    pub setup: BotRunSetup,
    pub retry_limit: u32,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct PersistedBotWorkerState {
    #[serde(default)]
    schedules: HashMap<String, DurableBotSchedule>,
    #[serde(default)]
    delegations: HashMap<String, DurableBotDelegation>,
    #[serde(default)]
    delegations_by_request_id: HashMap<String, String>,
    #[serde(default)]
    answered_approvals: HashSet<String>,
    #[serde(default)]
    scheduled_runs: Vec<ScheduledRun>,
    /// The folder each Bot works in, by its thread. It never leaves this computer.
    #[serde(default)]
    folders: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct DispatchDelegationArgs {
    #[serde(default)]
    pub delegation_id: Option<String>,
    pub bot_id: String,
    pub parent_request_id: String,
    pub child_request_id: String,
    #[serde(default)]
    pub run_id: Option<String>,
    pub target_device_id: String,
    #[serde(default)]
    pub target_device_name: Option<String>,
    pub target_workspace_id: String,
    pub target_workspace_name: String,
    pub target_session_id: String,
    pub provider: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub location: Option<String>,
    pub prompt: String,
    #[serde(default = "default_true")]
    pub target_online: bool,
    #[serde(default)]
    pub target_revoked: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct UpsertScheduleArgs {
    #[serde(default)]
    pub id: Option<String>,
    pub bot_id: String,
    pub name: String,
    pub prompt: String,
    pub cron: String,
    #[serde(default = "default_utc")]
    pub timezone: String,
    #[serde(default)]
    pub retry_limit: u32,
    #[serde(default = "default_run_once")]
    pub missed_run_policy: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub setup: Option<BotRunSetup>,
}

fn default_utc() -> String {
    "UTC".to_owned()
}

fn default_run_once() -> String {
    "run_once".to_owned()
}

pub(crate) struct BotWorker {
    state_path: PathBuf,
    state: Mutex<PersistedBotWorkerState>,
    reconciled_after_restart: Mutex<bool>,
}

impl BotWorker {
    pub(crate) fn new(dir: &Path) -> Arc<Self> {
        let state_path = dir.join(STATE_FILE);
        let existed = state_path.exists();
        let mut loaded: PersistedBotWorkerState =
            crate::terminal::persist::io::load_json(&state_path).unwrap_or_default();
        let mut reconciled = false;

        if existed {
            let now = now_ms();
            for delegation in loaded.delegations.values_mut() {
                // Reconcile uncertain in-flight delegations after a controller restart:
                // pending approvals remain intact; unconfirmed active runs are flagged for review
                // so retries cannot blindly duplicate consequential effects.
                if delegation.status == "accepted" || delegation.status == "running" {
                    delegation.needs_review = true;
                    delegation.updated_at_ms = now;
                    reconciled = true;
                } else if delegation.status == "needs_input" {
                    reconciled = true;
                }
            }
            for index in 0..loaded.scheduled_runs.len() {
                let run = &mut loaded.scheduled_runs[index];
                if run.outcome != "running" {
                    continue;
                }
                run.outcome = "failed".to_owned();
                run.error = Some("This computer's Misty restarted during the run.".to_owned());
                run.finished_at_ms = Some(now);
                let run = run.clone();
                loaded.settle_schedule(&run);
                reconciled = true;
            }
            if reconciled {
                let _ = crate::terminal::persist::io::save_json_to_path(&state_path, &loaded);
            }
        }

        Arc::new(Self {
            state_path,
            state: Mutex::new(loaded),
            reconciled_after_restart: Mutex::new(reconciled),
        })
    }

    fn persist_locked(&self, state: &PersistedBotWorkerState) -> Result<(), String> {
        crate::terminal::persist::io::save_json_to_path(&self.state_path, state)
            .map_err(|err| format!("Failed to persist bot controller state: {err}"))
    }

    pub(crate) fn snapshot(&self, bot_id: Option<&str>) -> Value {
        let state = lock(&self.state);
        let reconciled = *lock(&self.reconciled_after_restart);
        let mut delegations: Vec<DurableBotDelegation> = state
            .delegations
            .values()
            .filter(|d| bot_id.is_none_or(|id| d.bot_id == id))
            .cloned()
            .collect();
        delegations.sort_by(|a, b| b.created_at_ms.cmp(&a.created_at_ms));

        let mut schedules: Vec<DurableBotSchedule> = state
            .schedules
            .values()
            .filter(|s| bot_id.is_none_or(|id| s.bot_id == id))
            .cloned()
            .collect();
        schedules.sort_by(|a, b| b.created_at_ms.cmp(&a.created_at_ms));

        let runs: Vec<&ScheduledRun> = state
            .scheduled_runs
            .iter()
            .filter(|run| bot_id.is_none_or(|id| run.bot_id == id))
            .collect();

        json!({
            "delegations": delegations,
            "schedules": schedules,
            "scheduled_runs": runs,
            "folders": state.folders,
            "reconciled_after_restart": reconciled,
        })
    }

    pub(crate) fn folder_of(&self, session: &str) -> Option<String> {
        lock(&self.state)
            .folders
            .get(session)
            .filter(|folder| !folder.is_empty())
            .cloned()
    }

    pub(crate) fn set_folder(&self, session: &str, folder: Option<String>) -> Result<(), String> {
        let mut state = lock(&self.state);
        // A cleared folder is kept as "", so an app with an older copy doesn't bring it back.
        state
            .folders
            .insert(session.to_owned(), folder.unwrap_or_default());
        self.persist_locked(&state)
    }

    pub(crate) fn dispatch_delegation(
        &self,
        args: DispatchDelegationArgs,
    ) -> Result<(DurableBotDelegation, bool), String> {
        let bot_id = args.bot_id.trim();
        let parent_req = args.parent_request_id.trim();
        let child_req = args.child_request_id.trim();
        let target_dev = args.target_device_id.trim();
        let target_ws = args.target_workspace_id.trim();
        let target_sess = args.target_session_id.trim();
        let prompt = args.prompt.trim();

        if bot_id.is_empty()
            || parent_req.is_empty()
            || child_req.is_empty()
            || target_dev.is_empty()
            || target_ws.is_empty()
            || target_sess.is_empty()
            || prompt.is_empty()
        {
            return Err("Missing required delegation fields.".into());
        }

        let mut state = lock(&self.state);
        let idempotency_key = format!("{bot_id}::{child_req}");
        if let Some(existing_id) = state.delegations_by_request_id.get(&idempotency_key) {
            if let Some(existing) = state.delegations.get(existing_id) {
                return Ok((existing.clone(), true));
            }
        }

        let now = now_ms();
        let delegation_id = args
            .delegation_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("del_{child_req}"));
        let run_id = args
            .run_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("drun_{child_req}"));
        let device_name = args
            .target_device_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(target_dev)
            .to_owned();

        let (status, error) = if args.target_revoked {
            (
                "offline_blocked".to_owned(),
                Some(format!(
                    "Target device \"{device_name}\" has been revoked. Misty will not fall back to another host."
                )),
            )
        } else if !args.target_online {
            (
                "offline_blocked".to_owned(),
                Some(format!(
                    "Target device \"{device_name}\" is offline or remote control is disabled. Misty will not fall back to another host."
                )),
            )
        } else {
            ("accepted".to_owned(), None)
        };

        let record = DurableBotDelegation {
            delegation_id: delegation_id.clone(),
            bot_id: bot_id.to_owned(),
            parent_request_id: parent_req.to_owned(),
            child_request_id: child_req.to_owned(),
            run_id,
            target_device_id: target_dev.to_owned(),
            target_device_name: device_name,
            target_workspace_id: target_ws.to_owned(),
            target_workspace_name: args.target_workspace_name.trim().to_owned(),
            target_session_id: target_sess.to_owned(),
            provider: args.provider.trim().to_lowercase(),
            model: args.model.filter(|m| !m.trim().is_empty()),
            location: args.location.filter(|l| !l.trim().is_empty()),
            prompt: prompt.to_owned(),
            status,
            output: String::new(),
            error,
            pending_approvals: Vec::new(),
            needs_review: false,
            created_at_ms: now,
            updated_at_ms: now,
        };

        state
            .delegations
            .insert(delegation_id.clone(), record.clone());
        state
            .delegations_by_request_id
            .insert(idempotency_key, delegation_id);
        self.persist_locked(&state)?;
        Ok((record, false))
    }

    pub(crate) fn record_delegation_event(
        &self,
        delegation_id: &str,
        kind: &str,
        payload: &Value,
    ) -> Result<DurableBotDelegation, String> {
        let mut state = lock(&self.state);
        let Some(record) = state.delegations.get_mut(delegation_id) else {
            return Err(format!("Delegation `{delegation_id}` not found."));
        };
        let now = now_ms();
        match kind {
            "running" => {
                record.status = "running".to_owned();
                record.needs_review = false;
            }
            "message" => {
                record.status = "running".to_owned();
                record.output = payload["text"].as_str().unwrap_or("").to_owned();
            }
            "text_delta" => {
                if let Some(delta) = payload
                    .get("delta")
                    .or_else(|| payload.get("text"))
                    .and_then(Value::as_str)
                {
                    record.output.push_str(delta);
                }
                if record.status == "accepted" {
                    record.status = "running".to_owned();
                }
                record.needs_review = false;
            }
            "approval_request" => {
                let req_id = payload
                    .get("approval_id")
                    .or_else(|| payload.get("request_id"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("Missing approval_id.")?
                    .to_owned();
                let tool = payload
                    .get("tool")
                    .and_then(Value::as_str)
                    .unwrap_or("permission")
                    .to_owned();
                let summary = payload
                    .get("summary")
                    .and_then(Value::as_str)
                    .unwrap_or("Approval required")
                    .to_owned();
                if !record
                    .pending_approvals
                    .iter()
                    .any(|a| a.request_id == req_id)
                {
                    record.pending_approvals.push(DurableDelegationApproval {
                        request_id: req_id,
                        tool,
                        summary,
                        status: "pending".to_owned(),
                        decision: None,
                        note: None,
                        decided_at_ms: None,
                    });
                }
                record.status = "needs_input".to_owned();
                record.needs_review = false;
            }
            "completed" => {
                if let Some(text) = payload.get("text").and_then(Value::as_str) {
                    if !text.is_empty() && !record.output.contains(text) {
                        record.output = text.to_owned();
                    }
                }
                record.status = "completed".to_owned();
                record.needs_review = false;
            }
            "failed" => {
                record.status = "failed".to_owned();
                record.error = payload
                    .get("error")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .or_else(|| Some("Delegated run failed.".to_owned()));
                record.needs_review = false;
            }
            "canceled" => {
                record.status = "canceled".to_owned();
                record.needs_review = false;
            }
            other => {
                return Err(format!("Unsupported delegation event kind `{other}`."));
            }
        }
        record.updated_at_ms = now;
        let updated = record.clone();
        self.persist_locked(&state)?;
        Ok(updated)
    }

    pub(crate) fn answer_delegation_approval(
        &self,
        delegation_id: &str,
        approval_request_id: &str,
        decision: &str,
        note: Option<String>,
    ) -> Result<DurableBotDelegation, String> {
        let decision = decision.trim();
        if !matches!(
            decision,
            "allow_once" | "allow_thread" | "allow_always" | "deny" | "deny_with_note" | "cancel"
        ) {
            return Err(format!("Invalid approval decision `{decision}`."));
        }
        let mut state = lock(&self.state);
        let answer_key = format!("{delegation_id}::{approval_request_id}");
        if state.answered_approvals.contains(&answer_key) {
            return Err(format!(
                "Approval request `{approval_request_id}` has already been answered."
            ));
        }
        let Some(record) = state.delegations.get_mut(delegation_id) else {
            return Err(format!("Delegation `{delegation_id}` not found."));
        };
        let now = now_ms();
        let mut matched = false;
        for item in &mut record.pending_approvals {
            if item.request_id == approval_request_id {
                if item.status == "decided" {
                    return Err(format!(
                        "Approval request `{approval_request_id}` has already been answered."
                    ));
                }
                item.status = "decided".to_owned();
                item.decision = Some(decision.to_owned());
                item.note = note.clone();
                item.decided_at_ms = Some(now);
                matched = true;
                break;
            }
        }
        if !matched {
            return Err(format!(
                "Approval request `{approval_request_id}` not found on delegation `{delegation_id}`."
            ));
        }
        let still_pending = record
            .pending_approvals
            .iter()
            .any(|item| item.status == "pending");
        record.status = if still_pending {
            "needs_input".to_owned()
        } else {
            "running".to_owned()
        };
        record.needs_review = false;
        record.updated_at_ms = now;
        let updated = record.clone();
        state.answered_approvals.insert(answer_key);
        self.persist_locked(&state)?;
        Ok(updated)
    }

    pub(crate) fn cancel_delegation(
        &self,
        delegation_id: &str,
    ) -> Result<DurableBotDelegation, String> {
        let mut state = lock(&self.state);
        let Some(record) = state.delegations.get_mut(delegation_id) else {
            return Err(format!("Delegation `{delegation_id}` not found."));
        };
        if !matches!(record.status.as_str(), "completed" | "failed" | "canceled") {
            record.status = "canceled".to_owned();
            record.needs_review = false;
            record.updated_at_ms = now_ms();
        }
        let updated = record.clone();
        self.persist_locked(&state)?;
        Ok(updated)
    }

    pub(crate) fn upsert_schedule(
        &self,
        args: UpsertScheduleArgs,
    ) -> Result<DurableBotSchedule, String> {
        let bot_id = args.bot_id.trim();
        let name = args.name.trim();
        let prompt = args.prompt.trim();
        let cron = args.cron.trim();
        if bot_id.is_empty() || name.is_empty() || prompt.is_empty() || cron.is_empty() {
            return Err("Schedule requires bot_id, name, prompt, and cron.".into());
        }
        crate::cron::check(cron, args.timezone.trim())?;
        let policy = match args.missed_run_policy.trim() {
            "skip" | "run_once" | "catch_up" => args.missed_run_policy.trim().to_owned(),
            other => {
                return Err(format!(
                    "Invalid missed_run_policy `{other}`; expected skip, run_once, or catch_up."
                ));
            }
        };

        let mut state = lock(&self.state);
        let now = now_ms();
        let id = args
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("sched_{now}"));
        let existing = state.schedules.get(&id).cloned();
        let record = DurableBotSchedule {
            id: id.clone(),
            bot_id: bot_id.to_owned(),
            name: name.to_owned(),
            prompt: prompt.to_owned(),
            cron: cron.to_owned(),
            timezone: args.timezone.trim().to_owned(),
            retry_limit: args.retry_limit,
            missed_run_policy: policy,
            enabled: args.enabled,
            setup: args
                .setup
                .or_else(|| existing.as_ref().and_then(|e| e.setup.clone())),
            // A new time, or turning it back on, never runs what was missed before.
            checked_until_ms: existing
                .as_ref()
                .filter(|e| e.enabled && e.cron == cron && e.timezone == args.timezone.trim())
                .map_or(now, |e| e.checked_until_ms),
            last_run_at_ms: existing.as_ref().and_then(|e| e.last_run_at_ms),
            last_outcome: existing.as_ref().and_then(|e| e.last_outcome.clone()),
            last_error: existing.as_ref().and_then(|e| e.last_error.clone()),
            created_at_ms: existing.as_ref().map_or(now, |e| e.created_at_ms),
            updated_at_ms: now,
        };
        state.schedules.insert(id, record.clone());
        self.persist_locked(&state)?;
        Ok(record)
    }

    pub(crate) fn set_schedule_enabled(
        &self,
        schedule_id: &str,
        enabled: bool,
    ) -> Result<DurableBotSchedule, String> {
        let mut state = lock(&self.state);
        let Some(sched) = state.schedules.get_mut(schedule_id) else {
            return Err(format!("Schedule `{schedule_id}` not found."));
        };
        let now = now_ms();
        if enabled && !sched.enabled {
            sched.checked_until_ms = now;
        }
        sched.enabled = enabled;
        sched.updated_at_ms = now;
        let updated = sched.clone();
        self.persist_locked(&state)?;
        Ok(updated)
    }

    pub(crate) fn delete_schedule(&self, schedule_id: &str) -> Result<bool, String> {
        let mut state = lock(&self.state);
        let existed = state.schedules.remove(schedule_id).is_some();
        if existed {
            self.persist_locked(&state)?;
        }
        Ok(existed)
    }

    /// Takes every run that is due, recorded as running before it starts, so a
    /// restart never starts the same one twice.
    pub(crate) fn take_due_runs(&self, now: u64) -> Vec<DueRun> {
        let mut state = lock(&self.state);
        let mut taken = Vec::new();
        for id in state.schedules.keys().cloned().collect::<Vec<_>>() {
            let Some(schedule) = state.schedules.get_mut(&id).filter(|s| s.enabled) else {
                continue;
            };
            let mut due = crate::cron::due(
                &schedule.cron,
                &schedule.timezone,
                schedule.checked_until_ms,
                now,
            );
            schedule.checked_until_ms = now;
            match schedule.missed_run_policy.as_str() {
                "skip" => due.retain(|at| at / 60_000 == now / 60_000),
                "run_once" => due = due.pop().into_iter().collect(),
                _ => {}
            }
            let schedule = schedule.clone();
            for at in due {
                taken.extend(state.start_run(&schedule, crate::cron::iso(at), now));
            }
        }
        if !taken.is_empty() {
            if let Err(error) = self.persist_locked(&state) {
                tracing::warn!(%error, "couldn't save a Bot schedule, so its run won't start");
                for due in &taken {
                    state.finish_run(
                        &due.run.occurrence_id,
                        "failed",
                        String::new(),
                        Some(error.clone()),
                    );
                }
                return Vec::new();
            }
        }
        taken
    }

    /// Runs a schedule now, whatever its time and even while it is paused.
    pub(crate) fn take_run_now(&self, schedule_id: &str) -> Result<DueRun, String> {
        let mut state = lock(&self.state);
        let schedule = state
            .schedules
            .get(schedule_id)
            .cloned()
            .ok_or_else(|| format!("Schedule `{schedule_id}` not found."))?;
        let now = now_ms();
        let due = state
            .start_run(&schedule, crate::cron::iso(now), now)
            .ok_or("Open this Bot in Misty once, so its computer knows how to start it.")?;
        self.persist_locked(&state)?;
        Ok(due)
    }

    pub(crate) fn finish_scheduled_run(
        &self,
        occurrence_id: &str,
        outcome: &str,
        reply: String,
        error: Option<String>,
    ) {
        let mut state = lock(&self.state);
        state.finish_run(occurrence_id, outcome, reply, error);
        if let Err(error) = self.persist_locked(&state) {
            tracing::warn!(%error, "couldn't save how a Bot's scheduled run ended");
        }
    }
}

impl PersistedBotWorkerState {
    fn start_run(
        &mut self,
        schedule: &DurableBotSchedule,
        due_iso: String,
        now: u64,
    ) -> Option<DueRun> {
        let occurrence_id = format!("{}:{due_iso}", schedule.id);
        let run = ScheduledRun {
            run_id: crate::remote_control::random_id("brun_"),
            occurrence_id,
            schedule_id: schedule.id.clone(),
            bot_id: schedule.bot_id.clone(),
            due_iso,
            prompt: schedule.prompt.clone(),
            outcome: "running".to_owned(),
            reply: String::new(),
            error: None,
            started_at_ms: now,
            finished_at_ms: None,
        };
        let Some(setup) = schedule.setup.clone() else {
            if let Some(kept) = self.schedules.get_mut(&schedule.id) {
                kept.last_outcome = Some("failed".to_owned());
                kept.last_error = Some(
                    "Open this Bot in Misty once, so its computer knows how to start it."
                        .to_owned(),
                );
            }
            return None;
        };
        self.settle_schedule(&run);
        self.scheduled_runs.push(run.clone());
        let extra = self.scheduled_runs.len().saturating_sub(KEPT_RUNS);
        self.scheduled_runs.drain(..extra);
        Some(DueRun {
            run,
            setup,
            retry_limit: schedule.retry_limit,
        })
    }

    fn finish_run(
        &mut self,
        occurrence_id: &str,
        outcome: &str,
        reply: String,
        error: Option<String>,
    ) {
        let Some(run) = self
            .scheduled_runs
            .iter_mut()
            .rev()
            .find(|run| run.occurrence_id == occurrence_id)
        else {
            return;
        };
        run.outcome = outcome.to_owned();
        run.reply = reply;
        run.error = error;
        run.finished_at_ms = Some(now_ms());
        let run = run.clone();
        self.settle_schedule(&run);
    }

    fn settle_schedule(&mut self, run: &ScheduledRun) {
        if let Some(schedule) = self.schedules.get_mut(&run.schedule_id) {
            schedule.last_run_at_ms = Some(run.started_at_ms);
            schedule.last_outcome = Some(run.outcome.clone());
            schedule.last_error.clone_from(&run.error);
            schedule.updated_at_ms = run.finished_at_ms.unwrap_or(run.started_at_ms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn every_minute(worker: &BotWorker) -> DurableBotSchedule {
        worker
            .upsert_schedule(UpsertScheduleArgs {
                id: Some("sched_1".into()),
                bot_id: "bot_1".into(),
                name: "Minute check".into(),
                prompt: "Check the build".into(),
                cron: "* * * * *".into(),
                timezone: "UTC".into(),
                retry_limit: 1,
                missed_run_policy: "run_once".into(),
                enabled: true,
                setup: Some(BotRunSetup {
                    session_id: "sess_1".into(),
                    provider: "claude".into(),
                    model: None,
                    location: None,
                    instructions: None,
                }),
            })
            .unwrap()
    }

    #[test]
    fn a_due_run_starts_once_across_restarts_and_never_while_paused() {
        let dir = tempfile::tempdir().unwrap();
        let made = every_minute(&BotWorker::new(dir.path())).checked_until_ms;

        // The host was off when several runs came due: it catches up with one.
        let worker = BotWorker::new(dir.path());
        assert!(worker.take_due_runs(made).is_empty());
        let due = worker.take_due_runs(made + 5 * 60_000);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].run.prompt, "Check the build");
        assert_eq!(due[0].setup.session_id, "sess_1");

        // It restarts during the run: the run is marked failed and doesn't start again.
        let restarted = BotWorker::new(dir.path());
        assert!(restarted.take_due_runs(made + 5 * 60_000).is_empty());
        let state = restarted.snapshot(Some("bot_1"));
        assert_eq!(state["scheduled_runs"][0]["outcome"], "failed");
        assert_eq!(state["schedules"][0]["last_outcome"], "failed");

        restarted.set_schedule_enabled("sched_1", false).unwrap();
        assert!(restarted.take_due_runs(made + 9 * 60_000).is_empty());
    }

    #[test]
    fn how_a_run_ended_is_kept_for_the_bots_thread() {
        let dir = tempfile::tempdir().unwrap();
        let worker = BotWorker::new(dir.path());
        every_minute(&worker);
        let due = worker.take_run_now("sched_1").unwrap();
        worker.finish_scheduled_run(
            &due.run.occurrence_id,
            "completed",
            "All green.".into(),
            None,
        );
        let state = BotWorker::new(dir.path()).snapshot(Some("bot_1"));
        assert_eq!(state["scheduled_runs"][0]["reply"], "All green.");
        assert_eq!(state["scheduled_runs"][0]["run_id"], due.run.run_id);
        assert_eq!(state["schedules"][0]["last_outcome"], "completed");
        assert!(worker.snapshot(Some("other"))["scheduled_runs"]
            .as_array()
            .unwrap()
            .is_empty());
        assert!(worker.take_run_now("missing").is_err());
    }

    #[test]
    fn durable_worker_persists_two_child_delegations_reconciles_restart_and_enforces_single_approval(
    ) {
        let dir = tempfile::tempdir().unwrap();
        {
            let worker = BotWorker::new(dir.path());
            let (del_a, replay_a) = worker
                .dispatch_delegation(DispatchDelegationArgs {
                    delegation_id: Some("del_orbit_a".into()),
                    bot_id: "bot_harbor".into(),
                    parent_request_id: "parent_1".into(),
                    child_request_id: "child_req_a".into(),
                    run_id: Some("run_a".into()),
                    target_device_id: "dev_a".into(),
                    target_device_name: Some("Desktop A".into()),
                    target_workspace_id: "ws_orbit_a".into(),
                    target_workspace_name: "Orbit".into(),
                    target_session_id: "sess_a".into(),
                    provider: "claude".into(),
                    model: None,
                    location: Some("/lab/orbit-a".into()),
                    prompt: "Read HOST.txt".into(),
                    target_online: true,
                    target_revoked: false,
                })
                .unwrap();
            assert!(!replay_a);
            assert_eq!(del_a.status, "accepted");

            // Idempotent retry on child_req_a returns original delegation without duplicating.
            let (del_a_dup, replay_dup) = worker
                .dispatch_delegation(DispatchDelegationArgs {
                    delegation_id: Some("del_other".into()),
                    bot_id: "bot_harbor".into(),
                    parent_request_id: "parent_1".into(),
                    child_request_id: "child_req_a".into(),
                    run_id: None,
                    target_device_id: "dev_a".into(),
                    target_device_name: Some("Desktop A".into()),
                    target_workspace_id: "ws_orbit_a".into(),
                    target_workspace_name: "Orbit".into(),
                    target_session_id: "sess_a".into(),
                    provider: "claude".into(),
                    model: None,
                    location: None,
                    prompt: "Read HOST.txt".into(),
                    target_online: true,
                    target_revoked: false,
                })
                .unwrap();
            assert!(replay_dup);
            assert_eq!(del_a_dup.delegation_id, "del_orbit_a");

            // Offline/revoked B is marked offline_blocked without falling back to A.
            let (del_b_off, _) = worker
                .dispatch_delegation(DispatchDelegationArgs {
                    delegation_id: Some("del_orbit_b_off".into()),
                    bot_id: "bot_harbor".into(),
                    parent_request_id: "parent_1".into(),
                    child_request_id: "child_req_b_off".into(),
                    run_id: Some("run_b_off".into()),
                    target_device_id: "dev_b".into(),
                    target_device_name: Some("Remote B".into()),
                    target_workspace_id: "ws_orbit_b".into(),
                    target_workspace_name: "Orbit".into(),
                    target_session_id: "sess_b".into(),
                    provider: "codex".into(),
                    model: None,
                    location: Some("/lab/orbit-b".into()),
                    prompt: "Read HOST.txt".into(),
                    target_online: false,
                    target_revoked: true,
                })
                .unwrap();
            assert_eq!(del_b_off.status, "offline_blocked");
            assert_eq!(del_b_off.target_device_id, "dev_b");

            // Put A into pending approval before restarting C.
            worker
                .record_delegation_event(
                    "del_orbit_a",
                    "approval_request",
                    &json!({
                        "approval_id": "apr_edit_a",
                        "tool": "file.write",
                        "summary": "Add one line to release checklist on A"
                    }),
                )
                .unwrap();
        }

        // Restart host C during pending approval.
        let restarted = BotWorker::new(dir.path());
        let snap = restarted.snapshot(Some("bot_harbor"));
        assert_eq!(snap["reconciled_after_restart"], true);

        // Approve once succeeds.
        let approved = restarted
            .answer_delegation_approval("del_orbit_a", "apr_edit_a", "allow_once", None)
            .unwrap();
        assert_eq!(approved.status, "running");

        // Replaying the exact same approval decision is rejected.
        let replay_err = restarted
            .answer_delegation_approval("del_orbit_a", "apr_edit_a", "allow_once", None)
            .unwrap_err();
        assert!(replay_err.contains("already been answered"));
    }
}
