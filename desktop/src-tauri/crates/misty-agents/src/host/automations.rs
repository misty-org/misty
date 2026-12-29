//! Server-synced Bot automations controller (Milestones 9 & 13).
//!
//! Replaces legacy local-only `bot_worker.rs` schedule loop:
//! - Syncs with server `owner_bot_automations`.
//! - Drains offline queued automation edits BEFORE checking missed runs so
//!   disabled/edited schedules never fire on stale settings.
//! - Atomically claims each scheduled time via server `last_claimed_time`.
//! - Runs missed schedules ONCE on wake (using `cron::last_missed_time`, NO 24h cap).
//! - Retries START failures ONLY at 30s / 2m / 10m (NEVER retries already-started runs!).
//! - Auto-disables an automation after 5 consecutive failures.
//! - Compares page watch snapshots (`watch_snapshot_hash`), staying completely silent
//!   (`"quiet"`) when unchanged and waking the Bot (`"woke_bot"`) when changed.
//! - Runs script automations through `misty_core::shell::script_mode`, verifying owner's
//!   `DOMAIN_AUTOMATION_SCRIPT` signature from a trusted `user_present_jkt`
//!   immediately before EVERY run.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use misty_core::shell::script_mode::{
    run_signed_script, verify_signed_script, ScriptProgram, ScriptToolPipe, SignedScriptRequest,
};

use crate::host::bot_card::CardError;
use crate::host::cron;
use crate::host::device_trust::DeviceTrust;
use crate::host::realtime::Realtime;

/// Backoff delays for retrying START failures ONLY (30s, 2m, 10m).
pub const START_RETRY_DELAYS: [Duration; 3] = [
    Duration::from_secs(30),
    Duration::from_secs(120),
    Duration::from_secs(600),
];
/// Auto-disable an automation after 5 consecutive failures.
pub const AUTO_DISABLE_FAILURES: u32 = 5;

/// This program again, as the one that runs a script.
#[cfg(not(test))]
fn script_program() -> std::io::Result<ScriptProgram> {
    Ok(ScriptProgram {
        path: std::env::current_exe()?,
        args: vec!["script".to_owned()],
    })
}

/// The tests aren't `misty-agents`, so one of them stands in for it.
#[cfg(test)]
pub(crate) fn script_program() -> std::io::Result<ScriptProgram> {
    let stand_in = "automations::tests::the_program_of_a_script";
    Ok(ScriptProgram {
        path: std::env::current_exe()?,
        args: ["--ignored", "--exact", stand_in, "--nocapture"]
            .map(str::to_owned)
            .to_vec(),
    })
}

const OFFLINE_EDITS_FILE: &str = "automation_offline_edits.json";

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerAutomation {
    pub id: String,
    pub bot_id: String,
    pub device_id: String,
    pub name: String,
    pub cron_expr: String,
    #[serde(default = "default_utc")]
    pub timezone: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, alias = "instructions")]
    pub prompt: String,
    #[serde(default)]
    pub script_text: String,
    #[serde(default, alias = "script_tools_json")]
    pub script_tools: Vec<String>,
    #[serde(default)]
    pub script_sha256: String,
    #[serde(default)]
    pub script_approved_sha256: String,
    #[serde(default)]
    pub script_approved_by_device_id: String,
    #[serde(default)]
    pub script_approval_sig: String,
    #[serde(default = "default_time_limit")]
    pub time_limit_seconds: u64,
    #[serde(default = "default_card_version")]
    pub card_version: i64,
    #[serde(default)]
    pub last_claimed_time: Option<String>,
    #[serde(default)]
    pub last_run_at: Option<String>,
    #[serde(default)]
    pub consecutive_failures: u32,
    #[serde(default)]
    pub watch_snapshot_hash: String,
    #[serde(default)]
    pub watch_snapshot_text: String,
    #[serde(default)]
    pub quiet_streak: u32,
    #[serde(default)]
    pub deleted_at: Option<String>,
    /// Someone pressed "Run now", and this computer hasn't taken it yet.
    #[serde(default)]
    pub run_requested_at: Option<String>,
    /// What the agent that wrote this automation had read.
    #[serde(default)]
    pub carried: Carried,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Carried {
    #[serde(default)]
    pub private: bool,
    #[serde(default)]
    pub outside: bool,
    #[serde(default)]
    pub labels: Vec<String>,
}

impl ServerAutomation {
    /// Every run of this automation starts with what was read when it was written.
    pub(crate) fn sources(&self) -> crate::host::wakes::WakeSources {
        crate::host::wakes::WakeSources {
            taint_private: self.carried.private,
            taint_outside: self.carried.outside,
            labels: self.carried.labels.clone(),
            ..crate::host::wakes::WakeSources::default()
        }
    }
}

fn default_utc() -> String {
    "UTC".to_owned()
}
fn default_true() -> bool {
    true
}
fn default_time_limit() -> u64 {
    120
}
fn default_card_version() -> i64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineAutomationEdit {
    pub automation_id: String,
    pub method: String, // "PUT" | "PATCH" | "DELETE"
    pub path: String,
    pub body: Value,
    pub queued_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchComparison {
    QuietUnchanged {
        hash: String,
    },
    ChangedWakeBot {
        new_hash: String,
        previous_hash: String,
    },
}

/// Compares a fresh page/script watch snapshot against the last saved hash.
/// Returns `QuietUnchanged` when identical so the Bot stays completely silent!
pub fn compare_watch_snapshot(previous_hash: &str, fresh_text: &str) -> WatchComparison {
    let normalized = fresh_text.trim();
    let new_hash = hex::encode(Sha256::digest(normalized.as_bytes()));
    if !previous_hash.is_empty() && previous_hash == new_hash {
        WatchComparison::QuietUnchanged { hash: new_hash }
    } else {
        WatchComparison::ChangedWakeBot {
            new_hash,
            previous_hash: previous_hash.to_owned(),
        }
    }
}

/// Takes one run of an automation. Only one computer gets it, once.
async fn claim(
    realtime: &Realtime,
    mut automation: ServerAutomation,
    asked: Value,
    scheduled_for_ms: u64,
    missed_count: u32,
) -> Option<ClaimedAutomationRun> {
    let taken = realtime
        .call(&format!("/me/automations/{}/claim", automation.id), asked)
        .await
        .ok()?;
    let run_id = taken["id"].as_str().filter(|id| !id.is_empty())?.to_owned();
    if let Ok(carried) = serde_json::from_value(taken["carried"].clone()) {
        automation.carried = carried;
    }
    Some(ClaimedAutomationRun {
        run_id,
        automation,
        scheduled_for_ms,
        missed_count,
    })
}

/// Retries ONLY start failures at `START_RETRY_DELAYS` (30s / 2m / 10m).
/// Once `attempt_start` returns `Ok(started)` (the run has started), it NEVER retries!
pub async fn retry_start_only<T, F, Fut>(
    delays: &[Duration],
    mut attempt_start: F,
) -> Result<T, String>
where
    F: FnMut(usize) -> Fut,
    Fut: std::future::Future<Output = Result<T, String>>,
{
    let mut last_err = String::new();
    for attempt in 0..=delays.len() {
        match attempt_start(attempt).await {
            Ok(started) => return Ok(started),
            Err(err) => {
                last_err = err;
                if let Some(&delay) = delays.get(attempt) {
                    tokio::time::sleep(delay).await;
                }
            }
        }
    }
    Err(last_err)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimedAutomationRun {
    pub run_id: String,
    pub automation: ServerAutomation,
    pub scheduled_for_ms: u64,
    pub missed_count: u32,
}

pub struct AutomationController {
    edits_path: PathBuf,
    offline_edits: Mutex<VecDeque<OfflineAutomationEdit>>,
    /// Local record of consecutive failures / local claims while tracking runs.
    local_failures: Mutex<HashMap<String, u32>>,
    trust: Arc<DeviceTrust>,
}

impl AutomationController {
    pub(crate) fn new(dir: &Path, trust: Arc<DeviceTrust>) -> Arc<Self> {
        let edits_path = dir.join(OFFLINE_EDITS_FILE);
        let edits: VecDeque<OfflineAutomationEdit> =
            crate::host::terminal::persist::io::load_json(&edits_path).unwrap_or_default();
        Arc::new(Self {
            edits_path,
            offline_edits: Mutex::new(edits),
            local_failures: Mutex::new(HashMap::new()),
            trust,
        })
    }

    pub fn queue_offline_edit(&self, edit: OfflineAutomationEdit) -> Result<(), String> {
        let mut edits = lock(&self.offline_edits);
        edits.push_back(edit);
        crate::host::terminal::persist::io::save_json_to_path(&self.edits_path, &*edits)
            .map_err(|e| e.to_string())
    }

    pub fn pending_offline_edits_count(&self) -> usize {
        lock(&self.offline_edits).len()
    }

    /// Drains ALL offline queued automation edits to the server BEFORE evaluating
    /// missed runs so a paused/edited schedule never fires on stale configuration!
    pub(crate) async fn drain_offline_edits(&self, realtime: &Realtime) -> Result<usize, String> {
        let mut drained = 0usize;
        loop {
            let next = lock(&self.offline_edits).front().cloned();
            let Some(edit) = next else {
                break;
            };
            let res = match edit.method.as_str() {
                "PUT" => realtime.put(&edit.path, edit.body.clone()).await,
                _ => realtime.call(&edit.path, edit.body.clone()).await,
            };
            match res {
                Ok(_) => {
                    let mut edits = lock(&self.offline_edits);
                    edits.pop_front();
                    let _ =
                        crate::host::terminal::persist::io::save_json_to_path(&self.edits_path, &*edits);
                    drained += 1;
                }
                // An edit the server will never take, for example of an automation that is gone, must not keep all
                // others from running.
                Err(err) if err.is_final() => {
                    tracing::warn!(automation_id = %edit.automation_id, error = %err, "the server refused an automation's edit");
                    let mut edits = lock(&self.offline_edits);
                    edits.pop_front();
                    let _ =
                        crate::host::terminal::persist::io::save_json_to_path(&self.edits_path, &*edits);
                }
                Err(err) => {
                    return Err(format!(
                        "Stopped draining offline automation edits before checking missed runs: {err:?}"
                    ));
                }
            }
        }
        Ok(drained)
    }

    /// Syncs automations for `device_id`, draining offline edits FIRST, then finding
    /// at most ONE missed/due run per automation and atomically claiming `last_claimed_time`
    /// on the server before returning it to run!
    pub(crate) async fn poll_and_claim_due(
        &self,
        realtime: &Realtime,
        device_id: &str,
        now_ms_val: u64,
    ) -> Result<Vec<ClaimedAutomationRun>, String> {
        // Step 1: Drain offline edits FIRST (fail closed if offline edits couldn't sync).
        self.drain_offline_edits(realtime).await?;

        // Step 2: Fetch authoritative automations from server.
        let raw = realtime
            .get("/me/automations")
            .await
            .map_err(|e| format!("Could not fetch automations: {e}"))?;
        let automations: Vec<ServerAutomation> = serde_json::from_value(
            raw.get("automations")
                .cloned()
                .unwrap_or_else(|| Value::Array(Vec::new())),
        )
        .map_err(|e| format!("Invalid automations list from server: {e}"))?;

        let mut claimed = Vec::new();
        for auto in automations {
            if auto.deleted_at.as_deref().is_some_and(|s| !s.is_empty())
                || auto.device_id != device_id
                || self.trust.bot_halted(&auto.bot_id)
            {
                continue;
            }
            if auto.run_requested_at.is_some() {
                // Asked for by hand, so it also runs when it is switched off, and makes up for a time that was missed.
                claimed.extend(
                    claim(realtime, auto, json!({ "requested": true }), now_ms_val, 0).await,
                );
                continue;
            }
            if !auto.enabled || auto.consecutive_failures >= AUTO_DISABLE_FAILURES {
                continue;
            }
            if cron::check(&auto.cron_expr, &auto.timezone).is_err() {
                continue;
            }
            let since_ms = auto
                .last_claimed_time
                .as_deref()
                .and_then(cron::parse_iso_ms)
                .or_else(|| auto.last_run_at.as_deref().and_then(cron::parse_iso_ms))
                .unwrap_or_else(|| now_ms_val.saturating_sub(60_000));

            let Some((scheduled_for_ms, missed_count)) =
                cron::last_missed_time(&auto.cron_expr, &auto.timezone, since_ms, now_ms_val)
            else {
                continue;
            };
            let scheduled_iso = cron::iso(scheduled_for_ms);

            // Step 3: Atomically claim `scheduled_for` via server `last_claimed_time`.
            let asked = json!({
                "scheduled_for": scheduled_iso,
                "missed_count": missed_count,
            });
            claimed.extend(claim(realtime, auto, asked, scheduled_for_ms, missed_count).await);
        }
        Ok(claimed)
    }

    /// Pre-verifies a script automation's SHA-256 and `DOMAIN_AUTOMATION_SCRIPT` signature
    /// before allocating a job or run pass.
    pub(crate) fn verify_script_signature(
        &self,
        auto: &ServerAutomation,
    ) -> Result<String, String> {
        if self.trust.bot_halted(&auto.bot_id) {
            return Err(CardError::BotsHalted.to_string());
        }
        let signer_jkt = self
            .trust
            .user_present_key_of(&auto.script_approved_by_device_id)
            .map_err(|e| format!("Script approver device not trusted: {e}"))?;
        let tools_json = serde_json::to_string(&auto.script_tools).map_err(|e| e.to_string())?;
        verify_signed_script(
            &auto.script_text,
            &tools_json,
            &auto.script_approved_sha256,
            &auto.script_approval_sig,
            &signer_jkt,
        )
        .map_err(|e| e.to_string())?;
        Ok(signer_jkt)
    }

    /// Executes a signed script automation inside `crates/shell::script_mode`, verifying
    /// `SHA-256(script_text + "\n" + canonical_tools_json)` + `DOMAIN_AUTOMATION_SCRIPT`
    /// against `{"script_sha256":"<lowercase_hex>"}` from a confirmed trusted device's
    /// `user_present_jkt` immediately before every run! Dropping the future ends the script.
    pub(crate) async fn run_script_automation(
        &self,
        auto: &ServerAutomation,
        pipe: Arc<dyn ScriptToolPipe>,
    ) -> Result<misty_core::shell::script_mode::ScriptRunOutcome, String> {
        if self.trust.bot_halted(&auto.bot_id) {
            return Err(CardError::BotsHalted.to_string());
        }
        let signer_jkt = self
            .trust
            .user_present_key_of(&auto.script_approved_by_device_id)
            .map_err(|e| format!("Script approver device not trusted: {e}"))?;
        let tools_json = serde_json::to_string(&auto.script_tools).map_err(|e| e.to_string())?;
        let req = SignedScriptRequest {
            script_text: auto.script_text.clone(),
            tools_json,
            expected_sha256: auto.script_approved_sha256.clone(),
            approval_signature: auto.script_approval_sig.clone(),
            signer_user_present_jkt: signer_jkt,
            timeout_secs: Some(auto.time_limit_seconds),
        };
        run_signed_script(&req, pipe, &script_program().map_err(|e| e.to_string())?)
            .await
            .map_err(|e| e.to_string())
    }

    /// Records the outcome of a run, updating `consecutive_failures` and auto-disabling
    /// at 5 consecutive failures!
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn record_run_outcome(
        &self,
        realtime: &Realtime,
        run_id: &str,
        auto: &ServerAutomation,
        job_id: Option<&str>,
        state: &str,
        stdout_excerpt: &str,
        error_text: Option<&str>,
        new_watch_hash: Option<&str>,
    ) -> bool {
        let failed = state == "failed";
        let failures = {
            let mut map = lock(&self.local_failures);
            let count = if failed {
                auto.consecutive_failures
                    .max(*map.get(&auto.id).unwrap_or(&0))
                    .saturating_add(1)
            } else {
                0
            };
            map.insert(auto.id.clone(), count);
            count
        };
        let auto_disabled = failures >= AUTO_DISABLE_FAILURES;
        let next_iso = cron::next_time(&auto.cron_expr, &auto.timezone, now_ms()).map(cron::iso);
        let mut body = json!({
            "state": state,
            "stdout_excerpt": stdout_excerpt,
            "error_text": error_text.unwrap_or(""),
            "next_run_at": next_iso,
            "watch_snapshot_hash": new_watch_hash.unwrap_or(&auto.watch_snapshot_hash),
        });
        if let Some(jid) = job_id.filter(|s| !s.is_empty()) {
            body["job_id"] = json!(jid);
        }
        if let Err(err) = realtime
            .call(&format!("/me/automations/runs/{run_id}/result"), body)
            .await
        {
            tracing::warn!(
                run_id = %run_id,
                automation_id = %auto.id,
                state = %state,
                error = ?err,
                "failed to record automation run outcome on server"
            );
        }
        auto_disabled
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::realtime::{MemoryVault, Vault};
    use misty_core::auth::{ProofKey, DOMAIN_AUTOMATION_SCRIPT};
    use misty_core::shell::script_mode::{canonical_script_approval_payload, script_sha256_hex};

    struct OkPipe;
    impl ScriptToolPipe for OkPipe {
        fn call(&self, _d: &str, _a: &str, _p: &Value) -> Result<Value, String> {
            Ok(json!({ "status": "ok" }))
        }
    }

    #[test]
    fn watch_snapshot_stays_quiet_when_unchanged_and_wakes_on_change() {
        let first = compare_watch_snapshot("", "Grade: 95%");
        let WatchComparison::ChangedWakeBot { new_hash, .. } = first else {
            panic!("expected initial change");
        };
        assert_eq!(
            compare_watch_snapshot(&new_hash, "  Grade: 95% \n"),
            WatchComparison::QuietUnchanged {
                hash: new_hash.clone()
            }
        );
        assert!(matches!(
            compare_watch_snapshot(&new_hash, "Grade: 98%"),
            WatchComparison::ChangedWakeBot { .. }
        ));
    }

    #[tokio::test]
    async fn start_failure_retries_only_before_start_never_after() {
        let mut attempts = 0usize;
        let delays = [Duration::from_millis(1), Duration::from_millis(1)];
        let res = retry_start_only(&delays, |n| {
            attempts += 1;
            async move {
                if n < 2 {
                    Err("transient start error".into())
                } else {
                    Ok("started_run_1")
                }
            }
        })
        .await;
        assert_eq!(res.unwrap(), "started_run_1");
        assert_eq!(attempts, 3);
    }

    #[test]
    #[ignore = "it is what `script_program` starts"]
    fn the_program_of_a_script() {
        assert_eq!(misty_core::shell::script_mode::run_here(), 0);
    }

    #[tokio::test]
    async fn script_automation_verifies_user_present_signature_immediately_before_running() {
        let dir = tempfile::tempdir().unwrap();
        let vault: Arc<dyn Vault> = Arc::new(MemoryVault::new());
        let trust = DeviceTrust::open(dir.path(), "owner_1", vault);
        let up = ProofKey::generate().unwrap();
        let bg = ProofKey::generate().unwrap();
        trust
            .pin_self("dev_mac", up.thumbprint(), bg.thumbprint())
            .unwrap();
        let ctrl = AutomationController::new(dir.path(), trust);

        let script = "echo hello-automation";
        let tools = vec!["calendar.read".to_owned()];
        let tools_json = serde_json::to_string(&tools).unwrap();
        let sha = script_sha256_hex(script, &tools_json);
        let sig = up
            .sign_record(
                DOMAIN_AUTOMATION_SCRIPT,
                &canonical_script_approval_payload(&sha),
                1,
                1_790_000_000,
            )
            .unwrap();

        let auto = ServerAutomation {
            id: "auto_1".into(),
            bot_id: "bot_1".into(),
            device_id: "dev_mac".into(),
            name: "Daily check".into(),
            cron_expr: "@daily".into(),
            timezone: "UTC".into(),
            enabled: true,
            prompt: String::new(),
            script_text: script.into(),
            script_tools: tools,
            script_sha256: sha.clone(),
            script_approved_sha256: sha,
            script_approved_by_device_id: "dev_mac".into(),
            script_approval_sig: sig,
            time_limit_seconds: 30,
            card_version: 1,
            last_claimed_time: None,
            last_run_at: None,
            consecutive_failures: 0,
            watch_snapshot_hash: String::new(),
            watch_snapshot_text: String::new(),
            quiet_streak: 0,
            deleted_at: None,
            run_requested_at: None,
            carried: Carried::default(),
        };
        let out = ctrl
            .run_script_automation(&auto, Arc::new(OkPipe))
            .await
            .unwrap();
        assert_eq!(out.exit_code, 0);
        assert_eq!(out.stdout.trim(), "hello-automation");

        // Tampering the script fails closed before execution!
        let mut tampered = auto;
        tampered.script_text = "echo pwned".into();
        assert!(ctrl
            .run_script_automation(&tampered, Arc::new(OkPipe))
            .await
            .is_err());
    }
}
