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
    pub target_device_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_workspace_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect_marker_file: Option<String>,
    #[serde(default)]
    pub completed_occurrence_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_flight_occurrence_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_occurrence_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_outcome: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ScheduleEffectRecord {
    pub occurrence_id: String,
    pub schedule_id: String,
    pub bot_id: String,
    pub due_iso: String,
    pub executed_at_ms: u64,
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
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
    schedule_effects: Vec<ScheduleEffectRecord>,
    #[serde(default)]
    last_evaluated_ms: u64,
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
    pub target_device_id: Option<String>,
    #[serde(default)]
    pub target_workspace_id: Option<String>,
    #[serde(default)]
    pub effect_marker_file: Option<String>,
}

fn default_utc() -> String {
    "UTC".to_owned()
}

fn default_run_once() -> String {
    "run_once".to_owned()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ScheduleEvaluationOutcome {
    pub schedule_id: String,
    pub occurrence_id: String,
    pub due_iso: String,
    pub executed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped_reason: Option<String>,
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
            crate::herdr::persist::io::load_json(&state_path).unwrap_or_default();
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
            for schedule in loaded.schedules.values_mut() {
                if let Some(in_flight) = schedule.in_flight_occurrence_id.take() {
                    if !schedule.completed_occurrence_ids.contains(&in_flight) {
                        schedule.last_outcome = Some("needs_review".to_owned());
                        schedule.last_error = Some(format!(
                            "Reconcile interrupted occurrence {in_flight} after host restart."
                        ));
                    }
                    schedule.updated_at_ms = now;
                    reconciled = true;
                }
            }
            if reconciled {
                let _ = crate::herdr::persist::io::save_json_to_path(&state_path, &loaded);
            }
        }

        Arc::new(Self {
            state_path,
            state: Mutex::new(loaded),
            reconciled_after_restart: Mutex::new(reconciled),
        })
    }

    fn persist_locked(&self, state: &PersistedBotWorkerState) -> Result<(), String> {
        crate::herdr::persist::io::save_json_to_path(&self.state_path, state)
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

        let effects: Vec<ScheduleEffectRecord> = state
            .schedule_effects
            .iter()
            .filter(|e| bot_id.is_none_or(|id| e.bot_id == id))
            .cloned()
            .collect();

        json!({
            "delegations": delegations,
            "schedules": schedules,
            "schedule_effects": effects,
            "reconciled_after_restart": reconciled,
            "last_evaluated_ms": state.last_evaluated_ms,
        })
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

        state.delegations.insert(delegation_id.clone(), record.clone());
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
        if cron.split_whitespace().count() != 5 {
            return Err("Schedule cron must have exactly 5 fields.".into());
        }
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
            target_device_id: args.target_device_id.filter(|s| !s.trim().is_empty()),
            target_workspace_id: args.target_workspace_id.filter(|s| !s.trim().is_empty()),
            effect_marker_file: args.effect_marker_file.filter(|s| !s.trim().is_empty()),
            completed_occurrence_ids: existing
                .as_ref()
                .map(|e| e.completed_occurrence_ids.clone())
                .unwrap_or_default(),
            in_flight_occurrence_id: existing
                .as_ref()
                .and_then(|e| e.in_flight_occurrence_id.clone()),
            last_run_at_ms: existing.as_ref().and_then(|e| e.last_run_at_ms),
            last_occurrence_id: existing.as_ref().and_then(|e| e.last_occurrence_id.clone()),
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
        sched.enabled = enabled;
        sched.updated_at_ms = now_ms();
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

    /// Evaluates due schedule occurrences in `(from_ms, now_ms]` on host C.
    /// Executes each due occurrence AT MOST ONCE, writing durable state before and after
    /// the effect, and honoring `enabled == false` immediately.
    pub(crate) fn evaluate_due_schedules(
        &self,
        bot_id: Option<&str>,
        from_ms_override: Option<u64>,
        now_ms_val: u64,
        authorized_roots: &[PathBuf],
    ) -> Result<Vec<ScheduleEvaluationOutcome>, String> {
        let mut outcomes = Vec::new();
        let mut state = lock(&self.state);

        let schedule_ids: Vec<String> = state
            .schedules
            .values()
            .filter(|s| bot_id.is_none_or(|id| s.bot_id == id))
            .map(|s| s.id.clone())
            .collect();

        for sched_id in schedule_ids {
            let Some(sched_snapshot) = state.schedules.get(&sched_id).cloned() else {
                continue;
            };
            if !sched_snapshot.enabled {
                continue;
            }
            let from_ms = from_ms_override
                .or(sched_snapshot.last_run_at_ms)
                .unwrap_or_else(|| sched_snapshot.created_at_ms.saturating_sub(60_000));
            let due_isos = compute_due_occurrences(&sched_snapshot, from_ms, now_ms_val);

            for due_iso in due_isos {
                let occurrence_id = format!("{}:{due_iso}", sched_snapshot.id);
                let Some(sched) = state.schedules.get_mut(&sched_id) else {
                    break;
                };
                if !sched.enabled {
                    outcomes.push(ScheduleEvaluationOutcome {
                        schedule_id: sched_id.clone(),
                        occurrence_id,
                        due_iso,
                        executed: false,
                        skipped_reason: Some("disabled".to_owned()),
                    });
                    break;
                }
                if sched.completed_occurrence_ids.contains(&occurrence_id) {
                    outcomes.push(ScheduleEvaluationOutcome {
                        schedule_id: sched_id.clone(),
                        occurrence_id,
                        due_iso,
                        executed: false,
                        skipped_reason: Some("already_completed".to_owned()),
                    });
                    continue;
                }

                // Atomically claim occurrence BEFORE running effect (restart-safe).
                sched.in_flight_occurrence_id = Some(occurrence_id.clone());
                sched.last_occurrence_id = Some(occurrence_id.clone());
                sched.last_outcome = Some("running".to_owned());
                sched.updated_at_ms = now_ms_val;
                let effect_file = sched.effect_marker_file.clone();
                let bot_id_owned = sched.bot_id.clone();
                self.persist_locked(&state)?;

                // Execute authoritative verifiable side effect if a marker path inside an authorized root is configured.
                let effect_result: Result<(), String> = if let Some(ref marker_path_str) = effect_file
                {
                    write_authorized_effect_marker(
                        Path::new(marker_path_str),
                        authorized_roots,
                        &occurrence_id,
                        &sched_id,
                        &due_iso,
                        now_ms_val,
                    )
                } else {
                    Ok(())
                };

                let Some(sched) = state.schedules.get_mut(&sched_id) else {
                    break;
                };
                sched.in_flight_occurrence_id = None;
                sched.last_run_at_ms = Some(now_ms_val);
                sched.updated_at_ms = now_ms_val;
                match effect_result {
                    Ok(()) => {
                        sched.completed_occurrence_ids.push(occurrence_id.clone());
                        sched.last_outcome = Some("completed".to_owned());
                        sched.last_error = None;
                        state.schedule_effects.push(ScheduleEffectRecord {
                            occurrence_id: occurrence_id.clone(),
                            schedule_id: sched_id.clone(),
                            bot_id: bot_id_owned,
                            due_iso: due_iso.clone(),
                            executed_at_ms: now_ms_val,
                            outcome: "completed".to_owned(),
                            error: None,
                        });
                        outcomes.push(ScheduleEvaluationOutcome {
                            schedule_id: sched_id.clone(),
                            occurrence_id,
                            due_iso,
                            executed: true,
                            skipped_reason: None,
                        });
                    }
                    Err(err) => {
                        sched.last_outcome = Some("failed".to_owned());
                        sched.last_error = Some(err.clone());
                        state.schedule_effects.push(ScheduleEffectRecord {
                            occurrence_id: occurrence_id.clone(),
                            schedule_id: sched_id.clone(),
                            bot_id: bot_id_owned,
                            due_iso: due_iso.clone(),
                            executed_at_ms: now_ms_val,
                            outcome: "failed".to_owned(),
                            error: Some(err.clone()),
                        });
                        outcomes.push(ScheduleEvaluationOutcome {
                            schedule_id: sched_id.clone(),
                            occurrence_id,
                            due_iso,
                            executed: false,
                            skipped_reason: Some(err),
                        });
                    }
                }
                self.persist_locked(&state)?;
            }
        }

        state.last_evaluated_ms = now_ms_val;
        self.persist_locked(&state)?;
        Ok(outcomes)
    }
}

fn write_authorized_effect_marker(
    path: &Path,
    authorized_roots: &[PathBuf],
    occurrence_id: &str,
    schedule_id: &str,
    due_iso: &str,
    executed_at_ms: u64,
) -> Result<(), String> {
    if !path.is_absolute() {
        return Err("effect_marker_file must be an absolute path.".into());
    }
    let parent = path
        .parent()
        .ok_or("effect_marker_file has no parent directory.")?;
    let canonical_parent =
        std::fs::canonicalize(parent).map_err(|e| format!("Invalid effect marker parent: {e}"))?;
    let allowed = authorized_roots.iter().any(|root| {
        std::fs::canonicalize(root)
            .map(|r| canonical_parent.starts_with(r))
            .unwrap_or(false)
    });
    if !allowed {
        return Err("effect_marker_file is outside this host's authorized folder grants.".into());
    }
    let line = json!({
        "occurrence_id": occurrence_id,
        "schedule_id": schedule_id,
        "due_iso": due_iso,
        "executed_at_ms": executed_at_ms,
    })
    .to_string();
    use std::io::Write as _;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("Failed to open effect marker file: {e}"))?;
    writeln!(file, "{line}").map_err(|e| format!("Failed to write effect marker: {e}"))?;
    file.sync_all()
        .map_err(|e| format!("Failed to sync effect marker: {e}"))
}

// --- Zero-dependency UTC 5-field cron evaluator ---

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    // Howard Hinnant's algorithm: days since 1970-01-01 -> (year, month 1..=12, day 1..=31)
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = y + i64::from(m <= 2);
    (year, m, d)
}

fn utc_parts_from_ms(ms: u64) -> (i64, u32, u32, u32, u32, u32) {
    let total_secs = (ms / 1000) as i64;
    let days = total_secs.div_euclid(86_400);
    let secs_of_day = total_secs.rem_euclid(86_400) as u32;
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let (year, month, day) = civil_from_days(days);
    // 1970-01-01 was Thursday (4) where Sunday = 0.
    let dow = (days + 4).rem_euclid(7) as u32;
    (year, month, day, hour, minute, dow)
}

fn format_utc_minute_iso(ms: u64) -> String {
    let (year, month, day, hour, minute, _) = utc_parts_from_ms(ms);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:00.000Z")
}

fn match_cron_field(expr: &str, value: u32, min: u32, max: u32) -> bool {
    let trimmed = expr.trim();
    if trimmed == "*" {
        return true;
    }
    for part in trimmed.split(',') {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }
        if let Some(step_str) = token.strip_prefix("*/") {
            if let Ok(step) = step_str.parse::<u32>() {
                if step > 0 && (value - min) % step == 0 {
                    return true;
                }
            }
            continue;
        }
        if let Some((start_str, end_str)) = token.split_once('-') {
            if let (Ok(start), Ok(end)) = (start_str.parse::<u32>(), end_str.parse::<u32>()) {
                if value >= start.max(min) && value <= end.min(max) {
                    return true;
                }
            }
            continue;
        }
        if let Ok(exact) = token.parse::<u32>() {
            if exact == value {
                return true;
            }
        }
    }
    false
}

fn matches_five_field_cron(cron: &str, ms: u64) -> bool {
    let fields: Vec<&str> = cron.split_whitespace().collect();
    if fields.len() != 5 {
        return false;
    }
    let (_, month, day, hour, minute, dow) = utc_parts_from_ms(ms);
    match_cron_field(fields[0], minute, 0, 59)
        && match_cron_field(fields[1], hour, 0, 23)
        && match_cron_field(fields[2], day, 1, 31)
        && match_cron_field(fields[3], month, 1, 12)
        && match_cron_field(fields[4], dow, 0, 6)
}

pub(crate) fn compute_due_occurrences(
    schedule: &DurableBotSchedule,
    from_ms: u64,
    now_ms_val: u64,
) -> Vec<String> {
    if !schedule.enabled || now_ms_val <= from_ms {
        return Vec::new();
    }
    let start_minute = (from_ms / 60_000) * 60_000 + 60_000;
    let end_minute = (now_ms_val / 60_000) * 60_000;
    if start_minute > end_minute {
        return Vec::new();
    }
    let clamped_start = start_minute.max(end_minute.saturating_sub(1440 * 60_000));
    let mut due = Vec::new();
    let mut t = clamped_start;
    while t <= end_minute {
        if matches_five_field_cron(&schedule.cron, t) {
            due.push(format_utc_minute_iso(t));
        }
        t = t.saturating_add(60_000);
    }
    if due.is_empty() {
        return due;
    }
    match schedule.missed_run_policy.as_str() {
        "skip" => {
            let current = format_utc_minute_iso(end_minute);
            if due.contains(&current) {
                vec![current]
            } else {
                Vec::new()
            }
        }
        "run_once" => vec![due.last().cloned().unwrap()],
        _ => due,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durable_worker_restarts_across_due_occurrence_executes_once_and_stops_on_disable() {
        let dir = tempfile::tempdir().unwrap();
        let effect_dir = tempfile::tempdir().unwrap();
        let marker_file = effect_dir.path().join("schedule_effects.jsonl");
        let roots = vec![effect_dir.path().to_path_buf()];

        // 2026-12-21T12:00:00.000Z in ms
        let t0: u64 = 1_797_854_400_000;
        let t_due: u64 = t0 + 60_000; // 12:01:00Z
        let t_next: u64 = t0 + 120_000; // 12:02:00Z

        {
            let worker = BotWorker::new(dir.path());
            let sched = worker
                .upsert_schedule(UpsertScheduleArgs {
                    id: Some("sched_harbor_check".into()),
                    bot_id: "bot_harbor".into(),
                    name: "Minute Check".into(),
                    prompt: "Check Orbit A and B".into(),
                    cron: "* * * * *".into(),
                    timezone: "UTC".into(),
                    retry_limit: 1,
                    missed_run_policy: "run_once".into(),
                    enabled: true,
                    target_device_id: Some("dev_c".into()),
                    target_workspace_id: Some("ws_orbit_a".into()),
                    effect_marker_file: Some(marker_file.to_string_lossy().into_owned()),
                })
                .unwrap();
            assert!(sched.enabled);
        }

        // Simulate restarting host C across the due time with all viewers closed.
        {
            let restarted = BotWorker::new(dir.path());
            let first = restarted
                .evaluate_due_schedules(Some("bot_harbor"), Some(t0), t_due, &roots)
                .unwrap();
            assert_eq!(first.len(), 1);
            assert!(first[0].executed);

            // Re-evaluating the exact same occurrence after another restart does NOT duplicate.
            let restarted2 = BotWorker::new(dir.path());
            let second = restarted2
                .evaluate_due_schedules(Some("bot_harbor"), Some(t0), t_due, &roots)
                .unwrap();
            assert_eq!(second.len(), 1);
            assert!(!second[0].executed);
            assert_eq!(second[0].skipped_reason.as_deref(), Some("already_completed"));

            // Independent file effect observed exactly once.
            let lines: Vec<String> = std::fs::read_to_string(&marker_file)
                .unwrap()
                .lines()
                .map(str::to_owned)
                .collect();
            assert_eq!(lines.len(), 1);

            // Disable schedule; next minute must produce ZERO subsequent execution.
            restarted2
                .set_schedule_enabled("sched_harbor_check", false)
                .unwrap();
            let after_disable = restarted2
                .evaluate_due_schedules(Some("bot_harbor"), Some(t_due), t_next, &roots)
                .unwrap();
            assert!(after_disable.is_empty());
            let lines_after: Vec<String> = std::fs::read_to_string(&marker_file)
                .unwrap()
                .lines()
                .map(str::to_owned)
                .collect();
            assert_eq!(lines_after.len(), 1);
        }
    }

    #[test]
    fn durable_worker_persists_two_child_delegations_reconciles_restart_and_enforces_single_approval() {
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
