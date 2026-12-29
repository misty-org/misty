//! What this computer does when an automation's time comes. A script or a prompt begins, waits, stops and is reported
//! like every other run of its Bot.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::queued::Problem;
use super::{computer_name, lock, now_ms, random_id, turn_end, RemoteControl};
use super::{BotTurnExtra, RemoteTurnStartParams, RemoteTurnStartResult, REMOTE_ENGINE_CLIENT};
use crate::host::automations::{
    compare_watch_snapshot, ClaimedAutomationRun, ServerAutomation, WatchComparison,
    START_RETRY_DELAYS,
};
use crate::host::bot_card::VerifiedBotCard;
use crate::host::bot_jobs::{create_job_scratch_dir, today_day_key, ActiveBotJob, ActiveJobs};
use crate::host::mcp_server::{HostMcpRun, HostMcpServer};
use crate::host::run_family::{encoded, NewBotRun, NewRun, NoRun, RunGrant};
use crate::host::wakes::{NewWakeEvent, WakeKind, WakeSources, WakeTargetKind};

/// How long an automation waits for its Bot to finish something else. After that, this time is skipped.
const WAITS_FOR_ITS_BOT: Duration = Duration::from_secs(6 * 60 * 60);
const LOOKS_AGAIN_AFTER: Duration = if cfg!(test) {
    Duration::from_millis(50)
} else {
    Duration::from_secs(15)
};
const RAN_OUT: &str = "Automation script timed out.";

/// How one run of an automation went.
struct Went {
    /// `quiet`, `woke_bot`, `completed`, `failed`, `skipped` or `stopped`.
    state: &'static str,
    job_id: Option<String>,
    excerpt: String,
    error: Option<String>,
    /// What to compare the next run with. None keeps what is known.
    hash: Option<String>,
}

impl Went {
    fn failed(why: impl Into<String>) -> Self {
        Self::without_job("failed", why)
    }

    fn without_job(state: &'static str, why: impl Into<String>) -> Self {
        Self {
            state,
            job_id: None,
            excerpt: String::new(),
            error: Some(why.into()),
            hash: None,
        }
    }

    /// Being stopped, switched off or out of time for today is no fault of the automation, and doesn't count towards
    /// turning it off.
    fn not_started((code, why): NoRun) -> Self {
        let skipped = matches!(
            code,
            "bot_busy" | "bots_halted" | "stopped" | "limit_reached" | "daily_limit"
        );
        Self::without_job(if skipped { "skipped" } else { "failed" }, why)
    }
}

struct ScriptPipe {
    mcp_server: Arc<HostMcpServer>,
    run_token: String,
    runtime: tokio::runtime::Handle,
    window_open: bool,
}

impl misty_core::shell::script_mode::ScriptToolPipe for ScriptPipe {
    fn call(&self, domain: &str, action: &str, params: &Value) -> Result<Value, String> {
        let tool = format!("{domain}.{action}");
        let result = tokio::task::block_in_place(|| {
            self.runtime.block_on(self.mcp_server.call_tool(
                &self.run_token,
                &tool,
                params,
                self.window_open,
            ))
        });
        let text = result["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        if result["isError"].as_bool() != Some(true) {
            return Ok(serde_json::from_str(&text).unwrap_or(Value::String(text)));
        }
        Err(if text.is_empty() {
            format!("Tool '{tool}' failed.")
        } else {
            text
        })
    }
}

/// Takes a script's tools away and its job off the list, however it ends.
struct ScriptJob {
    mcp_server: Arc<HostMcpServer>,
    active_jobs: Arc<ActiveJobs>,
    run_token: String,
    job_id: String,
}

impl Drop for ScriptJob {
    fn drop(&mut self) {
        self.mcp_server.unregister_run(&self.run_token);
        self.active_jobs.remove(&self.job_id);
    }
}

fn session_of(card: &VerifiedBotCard) -> String {
    match card.thread_id.trim() {
        "" => format!("bot:{}", card.bot_id),
        thread => thread.to_owned(),
    }
}

/// Whether a reply says that nothing happened.
fn says_nothing(reply: &str) -> bool {
    ["", "quiet", "no_change", "no change", "nothing changed"]
        .iter()
        .any(|quiet| reply.eq_ignore_ascii_case(quiet))
}

/// Tries to start until it works. A busy Bot is waited for, what may pass is tried again a few times, and a refusal
/// counts at once. Something that has started is never started again.
async fn start_patiently<T, F, Fut>(mut start: F) -> Result<T, NoRun>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, NoRun>>,
{
    let asked = Instant::now();
    let mut delays = START_RETRY_DELAYS.into_iter();
    loop {
        let wait = match start().await {
            Ok(started) => return Ok(started),
            Err(("bot_busy", why)) if asked.elapsed() >= WAITS_FOR_ITS_BOT => {
                return Err(("bot_busy", why));
            }
            Err(("bot_busy", _)) => LOOKS_AGAIN_AFTER,
            Err(refused) if !may_pass(refused.0) => return Err(refused),
            Err(refused) => match delays.next() {
                Some(delay) => delay,
                None => return Err(refused),
            },
        };
        tokio::time::sleep(wait).await;
    }
}

fn may_pass(code: &str) -> bool {
    matches!(
        code,
        "unavailable" | "memory_load_failed" | "card_unavailable" | "failed"
    )
}

impl RemoteControl {
    pub(super) fn spawn_automation_poller(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        self.runtime.spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(30));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                let Some(this) = weak.upgrade() else { break };
                this.look_for_automations().await;
                this.deliver_waiting();
            }
        });
    }

    /// Takes every automation whose time has come, and each "Run now" that waits for this computer.
    pub(super) async fn look_for_automations(self: &Arc<Self>) {
        self.looking_for_automations
            .run(|| async {
                let device_id = self.own_device_id();
                if !self.realtime.status().connected || device_id.is_empty() {
                    return;
                }
                if self.device_trust.bots_halted() {
                    self.look_for_confirmed_bots().await;
                }
                match self
                    .automations
                    .poll_and_claim_due(&self.realtime, &device_id, now_ms())
                    .await
                {
                    Ok(claimed) => {
                        for run in claimed {
                            self.execute_claimed_automation(run);
                        }
                    }
                    Err(why) => tracing::debug!(%why, "automations couldn't be read"),
                }
            })
            .await;
    }

    /// After Stop all Bots, a Bot's automations go on once its owner confirmed it, also when nobody writes to it.
    async fn look_for_confirmed_bots(&self) {
        let Ok(answer) = self.realtime.get("/me/bots").await else {
            return;
        };
        for bot in answer["bots"].as_array().into_iter().flatten() {
            let id = bot["id"].as_str().unwrap_or_default();
            let confirmed = bot["requires_reconfirm"] != true
                && self
                    .card_verifier
                    .is_new(id, bot["card_version"].as_i64().unwrap_or(0));
            if !id.is_empty() && confirmed && self.device_trust.bot_halted(id) {
                if let Err(Problem::Later(why) | Problem::Refused(why)) =
                    self.fetch_verified_card("", Some(id), None).await
                {
                    tracing::debug!(bot = %id, %why, "a Bot stays stopped");
                }
            }
        }
    }

    pub(super) fn execute_claimed_automation(self: &Arc<Self>, claimed: ClaimedAutomationRun) {
        let this = self.clone();
        self.runtime.spawn(async move {
            let went = this.do_automation(&claimed).await;
            this.automations
                .record_run_outcome(
                    &this.realtime,
                    &claimed.run_id,
                    &claimed.automation,
                    went.job_id.as_deref(),
                    went.state,
                    &went.excerpt,
                    went.error.as_deref(),
                    went.hash.as_deref(),
                )
                .await;
        });
    }

    async fn do_automation(self: &Arc<Self>, claimed: &ClaimedAutomationRun) -> Went {
        let auto = &claimed.automation;
        // An automation runs only with what the owner signed for its Bot, whether it is a script or a prompt.
        let read_card = || async {
            self.fetch_verified_card(
                &format!("bot:{}", auto.bot_id),
                Some(&auto.bot_id),
                Some(auto.card_version),
            )
            .await
            .map_err(|problem| match problem {
                Problem::Later(why) => ("card_unavailable", why),
                Problem::Refused(why) => ("refused", why),
            })
        };
        let card = match start_patiently(read_card).await {
            Ok(card) => card,
            Err((_, why)) => {
                tracing::warn!(automation_id = %auto.id, %why, "an automation's Bot can't be trusted now");
                return Went::failed(why);
            }
        };
        let within = self.local_db.check_daily_cap(
            &card.bot_id,
            &card.provider,
            card.daily_minutes_limit,
            card.daily_usd_limit_cents,
            None,
        );
        if let Err(why) = within {
            return Went::not_started(("daily_limit", why));
        }
        if !auto.script_text.trim().is_empty() {
            return self.do_script(claimed, &card).await;
        }
        if auto.prompt.trim().is_empty() {
            return Went::failed("This automation has nothing to do.");
        }
        self.do_prompt(claimed, &card).await
    }

    async fn do_script(
        self: &Arc<Self>,
        claimed: &ClaimedAutomationRun,
        card: &VerifiedBotCard,
    ) -> Went {
        let auto = &claimed.automation;
        // The owner's signature on this exact script comes before everything else.
        if let Err(why) = self.automations.verify_script_signature(auto) {
            return Went::failed(why);
        }
        let job_id = format!("sjob_{}", claimed.run_id);
        let session_id = session_of(card);
        let scratch_dir = match create_job_scratch_dir(&self.host_dir, &card.bot_id, &job_id) {
            Ok(dir) => dir,
            Err(why) => {
                return Went::failed(format!("Could not create script scratch folder: {why}"))
            }
        };
        let begin = || {
            self.begin_run(NewRun {
                id: job_id.clone(),
                session_id: session_id.clone(),
                title: auto.name.clone(),
                spaces: card.scope.allowed_spaces.clone(),
                bot: Some(NewBotRun {
                    bot_id: card.bot_id.clone(),
                    card_version: card.card_version,
                    minutes_limit: card.daily_minutes_limit,
                    cents_limit: card.daily_usd_limit_cents,
                    automation_run_id: claimed.run_id.clone(),
                    origin_kind: "automation".to_owned(),
                    ..NewBotRun::default()
                }),
                ..NewRun::default()
            })
        };
        let granted = match start_patiently(begin).await {
            Ok(granted) => granted,
            Err(refused) => {
                self.end_failed_start(&card.bot_id, &job_id, &refused.1)
                    .await;
                return Went::not_started(refused);
            }
        };
        if !auto.script_tools.is_empty() && !granted.pass.starts_with("mrp_") {
            return Went::failed(
                "Could not acquire capability-limited run pass for script automation.",
            );
        }
        let family_id = granted.family_id.clone();
        let mut went = self
            .run_script_job(claimed, card, &job_id, &session_id, scratch_dir, granted)
            .await;
        went.job_id = Some(job_id.clone());
        if went.state == "stopped" {
            self.stop_run_family(&family_id, "automation_stopped").await;
        }
        // Whatever waited while this script held the conversation goes on, not only what it found itself.
        self.go_on_after_turn(&session_id);
        self.read_queue();
        went
    }

    async fn run_script_job(
        self: &Arc<Self>,
        claimed: &ClaimedAutomationRun,
        card: &VerifiedBotCard,
        job_id: &str,
        session_id: &str,
        scratch_dir: std::path::PathBuf,
        granted: RunGrant,
    ) -> Went {
        let auto = &claimed.automation;
        let mut taint = crate::tools::TaintState::default();
        auto.sources().apply_to_taint(&mut taint);
        let active_job = self.active_jobs.register(ActiveBotJob::new(
            job_id.to_owned(),
            card.bot_id.clone(),
            session_id.to_owned(),
            claimed.run_id.clone(),
            card.provider.clone(),
            "automation".to_owned(),
            String::new(),
            scratch_dir,
            taint,
        ));
        self.keep_job_alive(&active_job);
        let run_token = random_id("hmcp_script_");
        let job = ScriptJob {
            mcp_server: Arc::clone(&self.mcp_server),
            active_jobs: Arc::clone(&self.active_jobs),
            run_token: run_token.clone(),
            job_id: job_id.to_owned(),
        };
        let mut scope = card.scope.clone();
        scope.allowed_spaces = granted.spaces;
        self.mcp_server.register_run(HostMcpRun {
            run_token: run_token.clone(),
            job_id: job_id.to_owned(),
            bot_id: card.bot_id.clone(),
            session_id: session_id.to_owned(),
            provider: card.provider.clone(),
            caller: crate::tools::CallerKind::AutomationScript,
            mode: card.permission_mode,
            card: scope,
            daily_minutes_limit: card.daily_minutes_limit,
            daily_usd_limit_cents: card.daily_usd_limit_cents,
            run_pass_token: granted.pass,
            api_base: self.realtime.status().api_base,
            active_job: Some(Arc::clone(&active_job)),
            // Reading the rules of a page is what every run does first.
            allowed_tools: Some(
                [
                    auto.script_tools.clone(),
                    vec!["permissions.read".to_owned()],
                ]
                .concat(),
            ),
            script_is_approved: true,
            origin_kind: "automation".to_owned(),
            parent_job_id: String::new(),
            family_id: granted.family_id.clone(),
            depth: 0,
            inside_ask_turn: false,
        });
        let pipe = Arc::new(ScriptPipe {
            mcp_server: Arc::clone(&self.mcp_server),
            run_token,
            runtime: self.runtime.clone(),
            window_open: self.clients.apps() > 0,
        });
        let ran = tokio::select! {
            ran = self.automations.run_script_automation(auto, pipe) => Some(ran),
            () = self.job_taken_away(job_id) => None,
        };
        let mut went = match ran {
            // What a stopped script had already printed is no result.
            _ if self.active_jobs.get(job_id).is_none() => {
                return Went::without_job("stopped", "Stopped.");
            }
            None => return Went::without_job("stopped", "Stopped."),
            Some(Err(why)) => Went::failed(why),
            Some(Ok(out)) if out.timed_out || out.exit_code != 0 => Went {
                error: Some(match out.stderr.trim() {
                    _ if out.timed_out => RAN_OUT.to_owned(),
                    "" => format!("Script exited with code {}", out.exit_code),
                    said => said.to_owned(),
                }),
                excerpt: out.stdout,
                ..Went::failed("")
            },
            Some(Ok(out)) => {
                let (state, hash, before) =
                    match compare_watch_snapshot(&auto.watch_snapshot_hash, &out.stdout) {
                        WatchComparison::QuietUnchanged { hash } => ("quiet", hash, String::new()),
                        WatchComparison::ChangedWakeBot {
                            new_hash,
                            previous_hash,
                        } => ("woke_bot", new_hash, previous_hash),
                    };
                let mut went = Went {
                    state,
                    job_id: None,
                    excerpt: out.stdout,
                    error: None,
                    hash: Some(hash),
                };
                if state == "woke_bot" {
                    let sources = WakeSources::from_taint(&lock(&active_job).taint);
                    if let Err(why) = self.save_script_change(
                        claimed,
                        card,
                        job_id,
                        &went,
                        &before,
                        sources,
                        &granted.family_id,
                    ) {
                        // Without the hash the next run finds the same change and tells it.
                        went = Went::failed(why);
                    }
                }
                went
            }
        };
        self.report_script_job(auto, card, job_id, &active_job, &mut went)
            .await;
        drop(job);
        went
    }

    /// Returns once a job was stopped here or somewhere else.
    async fn job_taken_away(&self, job_id: &str) {
        while self.active_jobs.get(job_id).is_some() {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn save_script_change(
        &self,
        claimed: &ClaimedAutomationRun,
        card: &VerifiedBotCard,
        job_id: &str,
        went: &Went,
        before: &str,
        mut sources: WakeSources,
        family_id: &str,
    ) -> Result<(), String> {
        let auto = &claimed.automation;
        let hash = went.hash.as_deref().unwrap_or("");
        let label = format!("script:{}", auto.id);
        if !sources.labels.contains(&label) {
            sources.labels.push(label);
        }
        self.wakes
            .save_event(NewWakeEvent {
                target: session_of(card),
                target_kind: WakeTargetKind::Bot,
                bot_id: card.bot_id.clone(),
                target_device_id: self.own_device_id(),
                kind: WakeKind::ScriptChanged,
                dedup_key: format!("auto_script:{}:{}:{hash}", auto.id, claimed.run_id),
                facts: json!({
                    "automation_id": auto.id,
                    "automation_name": auto.name,
                    "run_id": claimed.run_id,
                    "previous_hash": before,
                    "new_hash": hash,
                    "changed_excerpt": crate::host::wakes::clip_text(&went.excerpt, 1_200),
                })
                .to_string(),
                run: job_id.to_owned(),
                family: family_id.to_owned(),
                sources,
            })
            .map(|_| ())
    }

    async fn report_script_job(
        &self,
        auto: &ServerAutomation,
        card: &VerifiedBotCard,
        job_id: &str,
        active_job: &std::sync::Mutex<ActiveBotJob>,
        went: &mut Went,
    ) {
        let done = match &went.error {
            Some(why) => format!("Script automation '{}' failed: {why}", auto.name),
            None => format!(
                "Script automation '{}' finished ({}).",
                auto.name, went.state
            ),
        };
        let (report, facts, taint) = {
            let job = lock(active_job);
            (
                job.build_report(done),
                job.facts_to_report(),
                job.taint.clone(),
            )
        };
        let used = (report.working_seconds, report.cost_cents.unwrap_or(0));
        let _ =
            self.local_db
                .add_daily_usage(&card.bot_id, &today_day_key(), used.0.max(1), used.1);
        let failed = went.state == "failed";
        let told = self
            .realtime
            .call(
                &format!(
                    "/me/bots/{}/jobs/{}/complete",
                    encoded(&card.bot_id),
                    encoded(job_id)
                ),
                json!({
                    "state": if failed { "failed" } else { "completed" },
                    "report_json": report,
                    "recorded_facts_json": facts,
                    "taint_private": taint.is_private(),
                    "taint_outside": taint.from_outside,
                    "taint_sources": taint.labels(),
                    "working_seconds": used.0,
                    "cost_cents": used.1,
                    "stop_reason": went.error.as_deref().unwrap_or(""),
                }),
            )
            .await;
        if let Err(error) = told {
            tracing::warn!(%job_id, %error, "a script's report didn't reach the server");
        }
        self.end_run_on_server(job_id, if failed { "failed" } else { "done" }, used)
            .await;
    }

    async fn do_prompt(
        self: &Arc<Self>,
        claimed: &ClaimedAutomationRun,
        card: &VerifiedBotCard,
    ) -> Went {
        let auto = &claimed.automation;
        let run_id = format!("job_{}", claimed.run_id);
        let session = session_of(card);
        let policy = match card.permission_mode {
            crate::tools::PermissionMode::Bypass => "full_access",
            crate::tools::PermissionMode::ApprovedAhead => "accept_edits",
            crate::tools::PermissionMode::Ask => "supervised",
        };
        let (sink, mut hears) = self.hear_session(&session);
        let begin = || async {
            let params = RemoteTurnStartParams {
                session: session.clone(),
                run_id: run_id.clone(),
                request_id: run_id.clone(),
                client_message_id: run_id.clone(),
                provider: card.provider.clone(),
                model: card.model.clone(),
                effort: None,
                location: None,
                instructions: card.instructions.clone(),
                approval_policy: Some(policy.to_owned()),
                prompt: auto.prompt.clone(),
                prompt_prefix: None,
                attachments: Vec::new(),
                files: Vec::new(),
                sender: format!("automation:{}", auto.id),
                owner_client: REMOTE_ENGINE_CLIENT,
                host_label: computer_name(),
                project: false,
                approved_here: false,
                verified_card: Some(card.clone()),
                bot_id: Some(card.bot_id.clone()),
                origin_kind: "automation".to_owned(),
            };
            let extra = BotTurnExtra {
                initial_sources: Some(auto.sources()),
                automation_run_id: claimed.run_id.clone(),
                ..BotTurnExtra::default()
            };
            let started = self.start_bot_turn_with_extra(params, extra).await?;
            let RemoteTurnStartResult::Dispatched {
                request_id, fut, ..
            } = started
            else {
                return Ok(());
            };
            match fut.await {
                Ok(_) => {
                    self.complete_remote_turn_ledger(&request_id, json!("started"));
                    Ok(())
                }
                Err(error) => {
                    self.rollback_remote_turn_ledger(&request_id);
                    Err(("failed", error.to_string()))
                }
            }
        };
        let started = start_patiently(begin).await;
        if let Err(refused) = started {
            self.clients.remove_broadcast_sink(sink);
            self.end_failed_start(&card.bot_id, &run_id, &refused.1)
                .await;
            return Went {
                job_id: Some(run_id),
                ..Went::not_started(refused)
            };
        }
        let (outcome, reply, error) = turn_end(&run_id, &mut hears).await;
        self.clients.remove_broadcast_sink(sink);
        let (state, excerpt, hash) = match outcome {
            "failed" => ("failed", reply, None),
            "canceled" => ("stopped", reply, None),
            _ if says_nothing(reply.trim()) => ("quiet", String::new(), None),
            // The Bot has said it in its conversation already, so it isn't woken to hear its own words.
            _ => match compare_watch_snapshot(&auto.watch_snapshot_hash, reply.trim()) {
                WatchComparison::QuietUnchanged { hash } => ("quiet", String::new(), Some(hash)),
                WatchComparison::ChangedWakeBot { new_hash, .. } => {
                    ("woke_bot", reply.trim().to_owned(), Some(new_hash))
                }
            },
        };
        Went {
            state,
            job_id: Some(run_id),
            excerpt,
            error,
            hash,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    async fn tries(answers: &[NoRun]) -> (Result<(), NoRun>, usize) {
        let asked = AtomicUsize::new(0);
        let went = start_patiently(|| {
            let answer = answers.get(asked.fetch_add(1, Ordering::SeqCst)).cloned();
            async move { answer.map_or(Ok(()), Err) }
        })
        .await;
        (went, asked.into_inner())
    }

    #[tokio::test]
    async fn a_busy_bot_is_waited_for_and_a_refusal_counts_at_once() {
        let busy: NoRun = ("bot_busy", "It works on something else.".into());
        assert_eq!(tries(&vec![busy; 5]).await, (Ok(()), 6));
        let refused: NoRun = ("refused", "This Bot is switched off.".into());
        assert_eq!(
            tries(std::slice::from_ref(&refused)).await,
            (Err(refused), 1)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn what_may_pass_is_tried_a_few_times_and_never_after_it_started() {
        let offline: NoRun = ("unavailable", "The server can't be reached.".into());
        assert_eq!(
            tries(&[offline.clone(), offline.clone()]).await,
            (Ok(()), 3)
        );
        assert_eq!(tries(&vec![offline.clone(); 9]).await, (Err(offline), 4));
    }

    #[test]
    fn a_stop_or_a_used_up_day_does_not_count_as_a_failure() {
        for code in [
            "bots_halted",
            "stopped",
            "daily_limit",
            "limit_reached",
            "bot_busy",
        ] {
            assert_eq!(
                Went::not_started((code, String::new())).state,
                "skipped",
                "{code}"
            );
        }
        assert_eq!(
            Went::not_started(("refused", String::new())).state,
            "failed"
        );
    }
}
