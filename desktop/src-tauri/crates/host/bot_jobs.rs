//! Durable multi-turn Bot job loop, isolated per-job scratch folders,
//! queue heartbeat/lease safety, local SQLite daily usage caps & idempotency,
//! and standardized 5-part job reports with proof verification (Milestones 1 & 5).

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use jiff::Timestamp;
use misty_tools::TaintState;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use storage::store::Store;

use crate::bot_card::VerifiedBotCard;
use crate::memory_index::MemoryStartIndex;

/// Hard wall-clock cap on a single multi-turn Bot job (2 hours).
pub const MAX_JOB_DURATION: Duration = Duration::from_secs(2 * 60 * 60);
/// Consecutive turns with zero checklist/fact progress before marking `"stuck"`.
pub const MAX_STUCK_TURNS: u32 = 3;
/// Queue heartbeat interval (`last_sign_of_life`).
pub const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(30);
/// Maximum time disconnected from the server before halting the local Bot turn.
pub const MAX_OFFLINE_LEASE: Duration = Duration::from_secs(10 * 60);
/// Auto-clean per-job scratch folders 14 days after job ends.
pub const SCRATCH_RETENTION: Duration = Duration::from_secs(14 * 24 * 60 * 60);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn today_day_key() -> String {
    let ts = Timestamp::from_second(now_secs()).unwrap_or(Timestamp::UNIX_EPOCH);
    ts.to_string().chars().take(10).collect()
}

fn safe_segment(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    if clean.is_empty() {
        "job".to_owned()
    } else {
        clean
    }
}

/// Creates a per-job isolated scratch folder `<base_dir>/bots/<bot_id>/<job_id>`,
/// replacing the removed `"first open folder"` fallback.
pub(crate) fn create_job_scratch_dir(
    base_dir: &Path,
    bot_id: &str,
    job_id: &str,
) -> std::io::Result<PathBuf> {
    let dir = base_dir
        .join("bots")
        .join(safe_segment(bot_id))
        .join(safe_segment(job_id));
    std::fs::create_dir_all(&dir)?;
    std::fs::canonicalize(&dir).or(Ok(dir))
}

/// Auto-cleans finished per-job scratch folders older than 14 days (`SCRATCH_RETENTION`).
pub(crate) fn sweep_expired_scratch_dirs(
    base_dir: &Path,
    active_job_dirs: &HashSet<PathBuf>,
    retention: Duration,
) -> usize {
    let bots_root = base_dir.join("bots");
    let Ok(bot_dirs) = std::fs::read_dir(&bots_root) else {
        return 0;
    };
    let canon_active: HashSet<PathBuf> = active_job_dirs
        .iter()
        .map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()))
        .collect();
    let mut removed = 0usize;
    for bot_entry in bot_dirs.flatten() {
        let Ok(job_dirs) = std::fs::read_dir(bot_entry.path()) else {
            continue;
        };
        for job_entry in job_dirs.flatten() {
            let path = job_entry.path();
            let canon = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if canon_active.contains(&canon) {
                continue;
            }
            let expired = job_entry
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|modified| modified.elapsed().is_ok_and(|age| age >= retention));
            if expired && std::fs::remove_dir_all(&path).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

/// SQLite-backed local store for v82 Agent Control tables (`local_finished_queue_entries`,
/// `local_bot_daily_usage`, `local_bot_sites`).
pub struct LocalJobDb {
    account: Mutex<String>,
    store: Store,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyUsage {
    pub working_seconds: i64,
    pub cost_cents: i64,
}

impl LocalJobDb {
    pub(crate) fn open(dir: &Path, account: &str) -> Arc<Self> {
        Arc::new(Self {
            account: Mutex::new(account.to_owned()),
            store: Store::at(dir.join("misty.db")),
        })
    }

    pub(crate) fn rebind_account(&self, new_account: &str) {
        let trimmed = new_account.trim();
        if !trimmed.is_empty() {
            *lock(&self.account) = trimmed.to_owned();
        }
    }

    pub(crate) fn is_queue_entry_finished(&self, entry_id: &str) -> bool {
        let acct = lock(&self.account).clone();
        let Ok(conn) = self.store.connect() else {
            return false;
        };
        conn.query_row(
            "SELECT 1 FROM local_finished_queue_entries WHERE account = ?1 AND entry_id = ?2",
            params![acct, entry_id],
            |_| Ok(()),
        )
        .optional()
        .ok()
        .flatten()
        .is_some()
    }

    pub(crate) fn mark_queue_entry_finished(&self, entry_id: &str) -> Result<(), String> {
        let acct = lock(&self.account).clone();
        let conn = self.store.connect().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR IGNORE INTO local_finished_queue_entries (account, entry_id, finished_at)
             VALUES (?1, ?2, ?3)",
            params![acct, entry_id, now_secs()],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub(crate) fn daily_usage(&self, bot_id: &str, day_key: &str) -> Result<DailyUsage, String> {
        let acct = lock(&self.account).clone();
        let conn = self.store.connect().map_err(|e| e.to_string())?;
        let found = conn
            .query_row(
                "SELECT working_seconds, cost_cents FROM local_bot_daily_usage
                 WHERE account = ?1 AND bot_id = ?2 AND day_key = ?3",
                params![acct, bot_id, day_key],
                |row| {
                    Ok(DailyUsage {
                        working_seconds: row.get(0)?,
                        cost_cents: row.get(1)?,
                    })
                },
            )
            .optional()
            .map_err(|e| e.to_string())?;
        Ok(found.unwrap_or_default())
    }

    pub(crate) fn add_daily_usage(
        &self,
        bot_id: &str,
        day_key: &str,
        add_seconds: i64,
        add_cost_cents: i64,
    ) -> Result<DailyUsage, String> {
        let acct = lock(&self.account).clone();
        let conn = self.store.connect().map_err(|e| e.to_string())?;
        let add_sec = add_seconds.max(0);
        let add_cost = add_cost_cents.max(0);
        conn.execute(
            "INSERT INTO local_bot_daily_usage
                (account, bot_id, day_key, working_seconds, cost_cents, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (account, bot_id, day_key)
             DO UPDATE SET
                working_seconds = working_seconds + excluded.working_seconds,
                cost_cents = cost_cents + excluded.cost_cents,
                updated_at = excluded.updated_at",
            params![acct, bot_id, day_key, add_sec, add_cost, now_secs()],
        )
        .map_err(|e| e.to_string())?;
        self.daily_usage(bot_id, day_key)
    }

    /// Checks local + optional server daily usage against Bot card limits.
    /// Claude enforces both working seconds and dollar cap; Codex enforces working seconds.
    pub(crate) fn check_daily_cap(
        &self,
        bot_id: &str,
        provider: &str,
        daily_minutes_limit: i64,
        daily_usd_limit_cents: i64,
        server_usage: Option<DailyUsage>,
    ) -> Result<(), String> {
        let day = today_day_key();
        let local = self.daily_usage(bot_id, &day)?;
        let effective_secs = server_usage.as_ref().map_or(local.working_seconds, |s| {
            local.working_seconds.max(s.working_seconds)
        });
        let effective_cost = server_usage
            .as_ref()
            .map_or(local.cost_cents, |s| local.cost_cents.max(s.cost_cents));

        let limit_secs = daily_minutes_limit.max(1) * 60;
        if effective_secs >= limit_secs {
            return Err(format!(
                "Bot reached its daily working time limit ({daily_minutes_limit} minutes)."
            ));
        }
        let enforces_usd = !provider.eq_ignore_ascii_case("codex") && daily_usd_limit_cents > 0;
        if enforces_usd && effective_cost >= daily_usd_limit_cents {
            return Err(format!(
                "Bot reached its daily spending limit (${:.2}).",
                daily_usd_limit_cents as f64 / 100.0
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoneWhenItem {
    pub id: String,
    pub label: String,
    pub done: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedFact {
    pub at: String,
    /// `"command" | "test" | "page_open" | "task_write" | "calendar_write" | "skipped" | "refused" | "search"`
    pub kind: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedStep {
    pub step: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NeedsYouItem {
    pub label: String,
    pub action_kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// Standardized 5-part Bot job report (`done`, `proof`, `skipped`, `needs_you`, `working_seconds` + `cost_cents`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotJobReport {
    pub done: String,
    pub proof: Vec<RecordedFact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof_mismatch: Option<String>,
    pub skipped: Vec<SkippedStep>,
    pub needs_you: Vec<NeedsYouItem>,
    pub working_seconds: i64,
    pub cost_cents: Option<i64>,
}

/// Detects contradictions where a Bot's prose claims tests/checks passed even though
/// Misty's last recorded test/command execution exited with a non-zero status.
pub fn detect_proof_mismatch(done_prose: &str, facts: &[RecordedFact]) -> Option<String> {
    let last_test = facts
        .iter()
        .rev()
        .find(|f| matches!(f.kind.as_str(), "test" | "command") && f.exit_code.is_some())?;
    let failed = last_test.passed == Some(false) || last_test.exit_code.is_some_and(|c| c != 0);
    if !failed {
        return None;
    }
    let lower = done_prose.to_ascii_lowercase();
    let claims_pass = [
        "tests pass",
        "all tests passed",
        "tests succeeded",
        "build is green",
        "all green",
        "0 failures",
        "passed without error",
        "suite passed",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase));
    if !claims_pass {
        return None;
    }
    let code = last_test.exit_code.unwrap_or(1);
    Some(format!(
        "Warning: the Bot's summary says checks passed, but Misty recorded exit code {code} for '{}'.",
        last_test.summary
    ))
}

/// Builds a fresh per-job prompt seed containing:
/// 1. Signed Bot card summary
/// 2. Short memory index (marked reference data; omitted for open-web research Bots)
/// 3. User's recent messages
/// 4. Last few job reports
/// 5. Explicit reference to `bots.job_history` lookup tool
pub fn build_fresh_job_seed(
    card: &VerifiedBotCard,
    memory_index: Option<&MemoryStartIndex>,
    recent_user_messages: &[String],
    recent_reports: &[String],
    current_prompt: &str,
) -> String {
    let mut sections = Vec::new();
    sections.push(format!(
        "[BOT CARD — VERSION {}]\nName: {}\nRole: {}\nMode: {:?}\nAllowed spaces: {}\nAllowed projects: {}\n[END BOT CARD]",
        card.card_version,
        card.name,
        card.spec.job,
        card.permission_mode,
        if card.scope.allowed_spaces.is_empty() {
            "none".to_owned()
        } else {
            card.scope.allowed_spaces.join(", ")
        },
        if card.scope.allowed_projects.is_empty() {
            "none".to_owned()
        } else {
            card.scope.allowed_projects.join(", ")
        },
    ));
    if let Some(index) = memory_index {
        sections.push(index.reference_block.clone());
    }
    if !recent_reports.is_empty() {
        let mut block = String::from(
            "[RECENT JOB REPORTS — REFERENCE ONLY; call bots.job_history for older jobs]\n",
        );
        for report in recent_reports.iter().take(5) {
            block.push_str("- ");
            block.push_str(report.trim());
            block.push('\n');
        }
        block.push_str("[END RECENT JOB REPORTS]");
        sections.push(block);
    }
    if !recent_user_messages.is_empty() {
        let mut block = String::from("[RECENT OWNER MESSAGES]\n");
        for msg in recent_user_messages.iter().take(5) {
            block.push_str("- ");
            block.push_str(msg.trim());
            block.push('\n');
        }
        block.push_str("[END RECENT OWNER MESSAGES]");
        sections.push(block);
    }
    sections.push(format!("[CURRENT REQUEST]\n{current_prompt}"));
    sections.join("\n\n")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobStepDecision {
    Continue,
    Complete,
    Stuck,
    TimeCapReached,
    OfflineHalted,
    LeaseLostArrivedLate,
    DeliverUserMessage { text: String, interrupt_now: bool },
}

#[derive(Debug, Clone)]
pub struct PendingUserMessage {
    pub text: String,
    pub interrupt_now: bool,
}

/// Active state of a single multi-turn Bot job on this host.
pub struct ActiveBotJob {
    pub job_id: String,
    pub bot_id: String,
    pub session_id: String,
    /// The turn it is on now. The first one has the job's ID.
    pub turn_id: String,
    pub queue_entry_id: String,
    pub provider: String,
    pub origin_kind: String,
    pub parent_job_id: String,
    pub scratch_dir: PathBuf,
    pub plan: Vec<String>,
    pub done_when: Vec<DoneWhenItem>,
    pub recorded_facts: Vec<RecordedFact>,
    pub skipped: Vec<SkippedStep>,
    pub needs_you: Vec<NeedsYouItem>,
    pub completed_journal_calls: HashSet<String>,
    pub taint: TaintState,
    pub started_at: Instant,
    pub last_heartbeat_ok: Instant,
    pub lease_needs_reverify: bool,
    pub consecutive_no_progress: u32,
    pub partial_output: String,
    pub cost_cents: i64,
    pub pending_user_messages: VecDeque<PendingUserMessage>,
}

impl ActiveBotJob {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        job_id: String,
        bot_id: String,
        session_id: String,
        queue_entry_id: String,
        provider: String,
        origin_kind: String,
        parent_job_id: String,
        scratch_dir: PathBuf,
        initial_taint: TaintState,
    ) -> Self {
        let now = Instant::now();
        Self {
            turn_id: job_id.clone(),
            job_id,
            bot_id,
            session_id,
            queue_entry_id,
            provider,
            origin_kind,
            parent_job_id,
            scratch_dir,
            plan: Vec::new(),
            done_when: Vec::new(),
            recorded_facts: Vec::new(),
            skipped: Vec::new(),
            needs_you: Vec::new(),
            completed_journal_calls: HashSet::new(),
            taint: initial_taint,
            started_at: now,
            last_heartbeat_ok: now,
            lease_needs_reverify: false,
            consecutive_no_progress: 0,
            partial_output: String::new(),
            cost_cents: 0,
            pending_user_messages: VecDeque::new(),
        }
    }

    pub(crate) fn record_fact(&mut self, fact: RecordedFact) {
        self.recorded_facts.push(fact);
    }

    /// Crash-recovery deduplication: returns false if `call_key` was already recorded
    /// in the job's completed call journal before a restart.
    pub(crate) fn mark_journal_call_once(&mut self, call_key: &str) -> bool {
        self.completed_journal_calls.insert(call_key.to_owned())
    }

    /// Evaluates state at the end of a turn (or pause) in the multi-turn job loop.
    pub(crate) fn evaluate_turn_boundary(
        &mut self,
        made_progress: bool,
        lease_valid: Option<bool>,
    ) -> JobStepDecision {
        if self.lease_needs_reverify {
            match lease_valid {
                Some(true) => self.lease_needs_reverify = false,
                Some(false) => {
                    if !self.partial_output.ends_with("arrived late") {
                        if !self.partial_output.is_empty() {
                            self.partial_output.push('\n');
                        }
                        self.partial_output.push_str("arrived late");
                    }
                    return JobStepDecision::LeaseLostArrivedLate;
                }
                None => return JobStepDecision::OfflineHalted,
            }
        }
        if self.last_heartbeat_ok.elapsed() >= MAX_OFFLINE_LEASE {
            return JobStepDecision::OfflineHalted;
        }
        if self.started_at.elapsed() >= MAX_JOB_DURATION {
            return JobStepDecision::TimeCapReached;
        }
        if let Some(msg) = self.pending_user_messages.pop_front() {
            return JobStepDecision::DeliverUserMessage {
                text: msg.text,
                interrupt_now: msg.interrupt_now,
            };
        }
        if !self.done_when.is_empty() && self.done_when.iter().all(|item| item.done) {
            return JobStepDecision::Complete;
        }
        if made_progress {
            self.consecutive_no_progress = 0;
        } else {
            self.consecutive_no_progress += 1;
            if self.consecutive_no_progress >= MAX_STUCK_TURNS {
                return JobStepDecision::Stuck;
            }
        }
        JobStepDecision::Continue
    }

    /// Builds the final standardized 5-part report, flagging any prose/proof mismatch.
    pub fn build_report(&self, done_prose: String) -> BotJobReport {
        let proof_mismatch = detect_proof_mismatch(&done_prose, &self.recorded_facts);
        let working_seconds = self.started_at.elapsed().as_secs() as i64;
        let cost_cents = if self.provider.eq_ignore_ascii_case("codex") {
            None
        } else {
            Some(self.cost_cents)
        };
        BotJobReport {
            done: done_prose,
            proof: self.recorded_facts.clone(),
            proof_mismatch,
            skipped: self.skipped.clone(),
            needs_you: self.needs_you.clone(),
            working_seconds,
            cost_cents,
        }
    }
}

/// Registry tracking live Bot jobs on this host for heartbeats, mid-job user messages,
/// wake lease re-verification, and emergency `stop_all_bots()`.
#[derive(Default)]
pub(crate) struct ActiveJobs {
    by_job: Mutex<HashMap<String, Arc<Mutex<ActiveBotJob>>>>,
    by_bot: Mutex<HashMap<String, String>>,
}

impl ActiveJobs {
    pub(crate) fn register(&self, job: ActiveBotJob) -> Arc<Mutex<ActiveBotJob>> {
        let job_id = job.job_id.clone();
        let bot_id = job.bot_id.clone();
        let shared = Arc::new(Mutex::new(job));
        lock(&self.by_job).insert(job_id.clone(), Arc::clone(&shared));
        lock(&self.by_bot).insert(bot_id, job_id);
        shared
    }

    pub(crate) fn get(&self, job_id: &str) -> Option<Arc<Mutex<ActiveBotJob>>> {
        lock(&self.by_job).get(job_id).cloned()
    }

    pub(crate) fn for_bot(&self, bot_id: &str) -> Option<Arc<Mutex<ActiveBotJob>>> {
        let id = lock(&self.by_bot).get(bot_id).cloned()?;
        self.get(&id)
    }

    pub(crate) fn remove(&self, job_id: &str) {
        if let Some(job) = lock(&self.by_job).remove(job_id) {
            let bot_id = lock(&job).bot_id.clone();
            let mut by_bot = lock(&self.by_bot);
            if by_bot.get(&bot_id).map(String::as_str) == Some(job_id) {
                by_bot.remove(&bot_id);
            }
        }
    }

    pub(crate) fn active_scratch_dirs(&self) -> HashSet<PathBuf> {
        lock(&self.by_job)
            .values()
            .map(|job| lock(job).scratch_dir.clone())
            .collect()
    }

    pub(crate) fn all_sessions(&self) -> Vec<(String, String)> {
        lock(&self.by_job)
            .values()
            .map(|job| {
                let g = lock(job);
                (g.job_id.clone(), g.session_id.clone())
            })
            .collect()
    }

    /// Marks all active jobs as needing lease re-verification after wake/reconnect.
    pub(crate) fn mark_all_need_lease_reverify(&self) {
        for job in lock(&self.by_job).values() {
            lock(job).lease_needs_reverify = true;
        }
    }

    /// Enqueues a mid-job owner message onto an active Bot job (`interrupt_now` = "Tell it now").
    pub(crate) fn enqueue_mid_job_message(
        &self,
        bot_id: &str,
        text: String,
        interrupt_now: bool,
    ) -> Option<String> {
        let job = self.for_bot(bot_id)?;
        let mut guard = lock(&job);
        let msg = PendingUserMessage {
            text,
            interrupt_now,
        };
        if interrupt_now {
            guard.pending_user_messages.push_front(msg);
        } else {
            guard.pending_user_messages.push_back(msg);
        }
        Some(guard.session_id.clone())
    }

    pub(crate) fn snapshot(&self) -> Value {
        let jobs: Vec<Value> = lock(&self.by_job)
            .values()
            .map(|j| {
                let g = lock(j);
                json!({
                    "job_id": g.job_id,
                    "bot_id": g.bot_id,
                    "session_id": g.session_id,
                    "plan": g.plan,
                    "done_when": g.done_when,
                    "stuck_turns": g.consecutive_no_progress,
                    "working_seconds": g.started_at.elapsed().as_secs(),
                })
            })
            .collect();
        json!({ "active_jobs": jobs })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scratch_folders_isolate_per_job_and_sweep_expired() {
        let dir = tempfile::tempdir().unwrap();
        let active = create_job_scratch_dir(dir.path(), "bot_a", "job_1").unwrap();
        let stale = create_job_scratch_dir(dir.path(), "bot_a", "job_old").unwrap();
        assert!(active.ends_with("bots/bot_a/job_1"));
        let keep = HashSet::from([active.clone()]);
        // Retention of 0 secs immediately sweeps non-active folders while keeping active ones.
        let removed = sweep_expired_scratch_dirs(dir.path(), &keep, Duration::ZERO);
        assert_eq!(removed, 1);
        assert!(active.exists());
        assert!(!stale.exists());
    }

    #[test]
    fn local_db_enforces_queue_idempotency_and_daily_caps() {
        let dir = tempfile::tempdir().unwrap();
        let db = LocalJobDb::open(dir.path(), "owner_1");
        assert!(!db.is_queue_entry_finished("q_1"));
        db.mark_queue_entry_finished("q_1").unwrap();
        assert!(db.is_queue_entry_finished("q_1"));

        let day = today_day_key();
        db.add_daily_usage("bot_1", &day, 3600, 250).unwrap();
        // Claude hits USD cap ($2.00) even when minutes remain.
        assert!(db
            .check_daily_cap("bot_1", "claude", 120, 200, None)
            .is_err());
        // Codex ignores USD cap and only enforces working seconds!
        assert!(db.check_daily_cap("bot_1", "codex", 120, 200, None).is_ok());
        assert!(db.check_daily_cap("bot_1", "codex", 60, 200, None).is_err());
    }

    #[test]
    fn proof_mismatch_detects_prose_contradicting_last_test_exit_code() {
        let facts = vec![RecordedFact {
            at: "2026-12-23T00:00:00Z".into(),
            kind: "test".into(),
            summary: "cargo test".into(),
            exit_code: Some(101),
            passed: Some(false),
            url: None,
            details: None,
        }];
        let warn = detect_proof_mismatch("All tests passed and the build is green!", &facts);
        assert!(warn.is_some());
        assert!(warn.unwrap().contains("exit code 101"));
        assert!(detect_proof_mismatch("Tests failed on auth.rs.", &facts).is_none());
    }

    #[test]
    fn multi_turn_job_detects_stuck_lease_loss_and_mid_job_interrupt() {
        let dir = tempfile::tempdir().unwrap();
        let mut job = ActiveBotJob::new(
            "job_1".into(),
            "bot_1".into(),
            "sess_1".into(),
            "q_1".into(),
            "claude".into(),
            "user".into(),
            String::new(),
            dir.path().to_path_buf(),
            TaintState::default(),
        );
        assert!(job.mark_journal_call_once("call_1"));
        assert!(!job.mark_journal_call_once("call_1"));

        // Mid-job user message jumps ahead at next pause.
        job.pending_user_messages.push_back(PendingUserMessage {
            text: "Focus on tests first".into(),
            interrupt_now: true,
        });
        assert_eq!(
            job.evaluate_turn_boundary(true, None),
            JobStepDecision::DeliverUserMessage {
                text: "Focus on tests first".into(),
                interrupt_now: true,
            }
        );

        // 3 consecutive no-progress turns -> Stuck.
        assert_eq!(
            job.evaluate_turn_boundary(false, None),
            JobStepDecision::Continue
        );
        assert_eq!(
            job.evaluate_turn_boundary(false, None),
            JobStepDecision::Continue
        );
        assert_eq!(
            job.evaluate_turn_boundary(false, None),
            JobStepDecision::Stuck
        );

        // Wake lease re-verify failure appends "arrived late".
        job.lease_needs_reverify = true;
        assert_eq!(
            job.evaluate_turn_boundary(true, Some(false)),
            JobStepDecision::LeaseLostArrivedLate
        );
        assert!(job.partial_output.contains("arrived late"));
    }
}
