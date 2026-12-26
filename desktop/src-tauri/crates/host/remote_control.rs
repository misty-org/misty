use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use protocol::{HostEvent, RemoteAuditEntry};
use serde_json::{json, Value};

use crate::automations::AutomationController;
use crate::bot_card::BotCardVerifier;
use crate::bot_exchanges::BotExchangeCoordinator;
use crate::bot_jobs::{ActiveJobs, LocalJobDb};
use crate::clients::Clients;
use crate::device_trust::DeviceTrust;
use crate::engines::Engines;
use crate::mcp_proxy::McpProxy;
use crate::mcp_server::HostMcpServer;
use crate::project_bridge::ProjectBridge;
use crate::realtime::{Realtime, Vault};
use crate::runs::Runs;
use crate::settings::Settings;
use crate::terminals::Terminals;

#[path = "app_requests.rs"]
mod app_requests;
#[path = "memory_refresh.rs"]
mod memory_refresh;
#[path = "paired_stream.rs"]
mod paired_stream;
#[path = "paired_terminal.rs"]
mod paired_terminal;
#[path = "pieces.rs"]
mod pieces;
#[path = "project_runs.rs"]
mod project_runs;
#[path = "queued.rs"]
mod queued;
#[path = "remote_control_dispatch.rs"]
mod remote_control_dispatch;
#[path = "remote_control_streams.rs"]
mod remote_control_streams;
#[path = "remote_control_turns.rs"]
mod remote_control_turns;
#[path = "remote_control_types.rs"]
mod remote_control_types;
#[path = "remote_projects.rs"]
mod remote_projects;

use remote_control_types::{
    compact_args, host_platform, now_ms, now_secs, requires_two_factor, shown_file, str_arg,
    subject_of, terminal_payload, turn_end, u16_arg, ActiveStream, BufferedStreamState,
    DispatchOutcome, IncomingRequest, StoredLedger, StreamKind, AUDIT_FILE, AUDIT_KEEP_MS,
    LEDGER_FILE, MAX_DIFF_BYTES, MAX_LEDGER_ENTRIES, MAX_LIST_ENTRIES, MAX_READ_BYTES,
    MAX_SEEN_JTIS, VIRTUAL_CLIENT_BASE,
};
pub(crate) use remote_control_types::{
    computer_name, extract_outcome, lock, normalize_and_cap_approval_policy,
    normalize_request_answer, random_id, RemoteTurnStartParams, RemoteTurnStartResult,
    RequestLedgerEntry, REMOTE_ENGINE_CLIENT,
};

/// How long the signed confirmations read for one unknown device count for the next.
const LEARN_AGAIN: std::time::Duration = std::time::Duration::from_secs(2);

pub(crate) struct RemoteControl {
    pub(super) host_dir: PathBuf,
    pub(super) device_id: Mutex<Option<String>>,
    audit_path: PathBuf,
    ledger_path: PathBuf,
    environment_path: Mutex<Option<PathBuf>>,
    pub(super) settings: Arc<Settings>,
    pub(super) clients: Arc<Clients>,
    pub(super) runs: Arc<Runs>,
    pub(super) terminals: Arc<Terminals>,
    pub(super) engines: Arc<Engines>,
    pub(super) project_bridge: Arc<ProjectBridge>,
    pub(super) providers: Arc<crate::provider_probe::ProviderProbeCache>,
    pub(super) bot_worker: Arc<crate::bot_worker::BotWorker>,
    pub(super) bot_turns: Arc<crate::bot_turns::BotTurns>,
    pub(super) device_trust: Arc<DeviceTrust>,
    pub(super) card_verifier: Arc<BotCardVerifier>,
    pub(super) local_db: Arc<LocalJobDb>,
    pub(super) active_jobs: Arc<ActiveJobs>,
    /// The key this computer's app signed in with, told by the app itself and forgotten with this process.
    own_sign_in: Mutex<Option<String>>,
    /// The agents each Bot job started.
    pub(crate) helpers: crate::bot_helpers::BotHelpers,
    pub(super) automations: Arc<AutomationController>,
    pub(super) exchanges: Arc<BotExchangeCoordinator>,
    pub(super) mcp_proxy: Arc<McpProxy>,
    pub(super) mcp_server: Arc<HostMcpServer>,
    pub(super) realtime: Arc<Realtime>,
    pub(super) vault: Arc<dyn Vault>,
    pub(super) runtime: tokio::runtime::Handle,
    pub(super) request_ledger: Mutex<HashMap<String, RequestLedgerEntry>>,
    pub(super) answered_asks: Mutex<HashSet<(String, String)>>,
    seen_jtis: Mutex<VecDeque<(String, u64)>>,
    /// When the account's signed confirmations were last read for a device this computer didn't know.
    learned: tokio::sync::Mutex<Option<std::time::Instant>>,
    streams: Mutex<HashMap<String, ActiveStream>>,
    paired_budget: Mutex<paired_stream::Budget>,
    queue: queued::Queue,
    memory: memory_refresh::MemoryRefresh,
    told_abilities: Mutex<Option<Value>>,
    app_requests: app_requests::AppRequests,
    project_starts: tokio::sync::Mutex<()>,
    project_sessions: Mutex<HashMap<String, project_runs::Started>>,
    pub(super) bridge_routes: Mutex<HashMap<String, u64>>,
    pub(super) next_virtual_client: AtomicU64,
    audit_lock: Mutex<()>,
    #[cfg(test)]
    pub(super) binary_override: Mutex<Option<PathBuf>>,
}

/// What the server keeps about a computer, without paths, accounts or anything else that is private.
fn abilities(agents: &[protocol::HostProviderStatus]) -> Value {
    let known = |state| {
        !matches!(
            state,
            protocol::AuthState::SignedOut | protocol::AuthState::Expired
        )
    };
    let clis: Vec<Value> = agents
        .iter()
        .map(|agent| {
            json!({
                "id": agent.id,
                "installed": agent.installed,
                // An agent that can't say is tried, rather than kept from the owner.
                "signed_in": agent.installed && known(agent.auth_state),
                "version": agent.version.as_deref().unwrap_or("").chars().take(60).collect::<String>(),
            })
        })
        .collect();
    json!({
        "clis": clis,
        "browser_available": cfg!(target_os = "macos"),
        "command_lock_support": true,
        "biometric_step_up": cfg!(target_os = "macos"),
        "misty_version": env!("CARGO_PKG_VERSION"),
    })
}

impl RemoteControl {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        dir: &Path,
        settings: Arc<Settings>,
        clients: Arc<Clients>,
        runs: Arc<Runs>,
        terminals: Arc<Terminals>,
        engines: Arc<Engines>,
        project_bridge: Arc<ProjectBridge>,
        realtime: Arc<Realtime>,
        mcp_proxy: Arc<McpProxy>,
        vault: Arc<dyn Vault>,
        runtime: tokio::runtime::Handle,
    ) -> Arc<Self> {
        let audit_path = dir.join(AUDIT_FILE);
        let ledger_path = dir.join(LEDGER_FILE);
        let stored_ledger: StoredLedger =
            crate::terminal::persist::io::load_json(&ledger_path).unwrap_or_default();
        let account = realtime
            .status()
            .account
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| "default".to_owned());
        let device_trust = DeviceTrust::open(dir, &account, Arc::clone(&vault));
        let card_verifier = BotCardVerifier::new(dir, &account, Arc::clone(&device_trust));
        let local_db = LocalJobDb::open(dir, &account);
        let exchanges = Arc::new(BotExchangeCoordinator::default());
        let mcp_server = HostMcpServer::new(
            Arc::clone(&device_trust),
            Arc::clone(&card_verifier),
            Arc::clone(&local_db),
            Arc::clone(&exchanges),
        );
        mcp_server.attach_mcp_proxy(Arc::clone(&mcp_proxy));
        mcp_proxy.attach_host_server(Arc::clone(&mcp_server));
        let automations = AutomationController::new(dir, Arc::clone(&device_trust));
        let bot_worker = crate::bot_worker::BotWorker::new(dir);

        let control = Arc::new(Self {
            host_dir: dir.to_path_buf(),
            device_id: Mutex::new(None),
            audit_path,
            ledger_path,
            environment_path: Mutex::new(crate::environment::environment_toml_path()),
            settings,
            clients,
            runs,
            terminals,
            engines,
            project_bridge,
            providers: Arc::new(crate::provider_probe::ProviderProbeCache::default()),
            bot_worker,
            bot_turns: crate::bot_turns::BotTurns::new(dir, realtime.clone()),
            device_trust,
            card_verifier,
            local_db,
            active_jobs: Arc::new(ActiveJobs::default()),
            own_sign_in: Mutex::new(None),
            helpers: crate::bot_helpers::BotHelpers::default(),
            automations,
            exchanges,
            mcp_proxy,
            mcp_server,
            realtime,
            vault,
            runtime,
            request_ledger: Mutex::new(stored_ledger.entries),
            answered_asks: Mutex::new(HashSet::new()),
            seen_jtis: Mutex::new(VecDeque::new()),
            learned: tokio::sync::Mutex::new(None),
            streams: Mutex::new(HashMap::new()),
            paired_budget: Mutex::default(),
            told_abilities: Mutex::new(None),
            queue: queued::Queue::new(dir),
            memory: memory_refresh::MemoryRefresh::default(),
            app_requests: app_requests::AppRequests::default(),
            project_starts: tokio::sync::Mutex::new(()),
            project_sessions: Mutex::default(),
            bridge_routes: Mutex::default(),
            next_virtual_client: AtomicU64::new(VIRTUAL_CLIENT_BASE),
            audit_lock: Mutex::new(()),
            #[cfg(test)]
            binary_override: Mutex::new(None),
        });
        control.mcp_server.attach_control(Arc::downgrade(&control));
        control.prune_audit();
        control.spawn_automation_poller();
        control.keep_memory_fresh();
        control
    }

    /// Server-synced automation poller replacing legacy local-only schedule loop (Milestone 9).
    fn spawn_automation_poller(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        self.runtime.spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(30));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                let Some(this) = weak.upgrade() else {
                    break;
                };
                if this.device_trust.bots_halted() || !this.realtime.status().connected {
                    continue;
                }
                let device_id = lock(&this.device_id).clone().unwrap_or_default();
                if device_id.is_empty() {
                    continue;
                }
                if let Ok(claimed) = this
                    .automations
                    .poll_and_claim_due(&this.realtime, &device_id, now_ms())
                    .await
                {
                    for run in claimed {
                        this.execute_claimed_automation(run);
                    }
                }
            }
        });
    }

    fn execute_claimed_automation(
        self: &Arc<Self>,
        claimed: crate::automations::ClaimedAutomationRun,
    ) {
        let this = self.clone();
        self.runtime.spawn(async move {
            let auto = claimed.automation;

            // B8: FAIL CLOSED! Always fetch & verify the Bot's owner-signed card before executing
            // ANY automation (script or prompt). Never run with `verified_card: None` or hardcoded `"claude"`.
            let verified_card = match this
                .fetch_verified_card(
                    &format!("bot:{}", auto.bot_id),
                    Some(&auto.bot_id),
                    Some(auto.card_version),
                )
                .await
            {
                Ok(card) => card,
                Err(problem) => {
                    let why = match problem {
                        queued::Problem::Refused(msg) | queued::Problem::Later(msg) => msg,
                    };
                    tracing::warn!(
                        automation_id = %auto.id,
                        bot_id = %auto.bot_id,
                        reason = %why,
                        "refused claimed automation because Bot card could not be verified"
                    );
                    this.automations
                        .record_run_outcome(
                            &this.realtime,
                            &claimed.run_id,
                            &auto,
                            None,
                            "failed",
                            "",
                            Some(&why),
                            None,
                        )
                        .await;
                    return;
                }
            };

            if let Err(limit_msg) = this.local_db.check_daily_cap(
                &verified_card.bot_id,
                &verified_card.provider,
                verified_card.daily_minutes_limit,
                verified_card.daily_usd_limit_cents,
                None,
            ) {
                this.automations
                    .record_run_outcome(
                        &this.realtime,
                        &claimed.run_id,
                        &auto,
                        None,
                        "failed",
                        "",
                        Some(&limit_msg),
                        None,
                    )
                    .await;
                return;
            }

            if !auto.script_text.trim().is_empty() {
                // Pre-verify script signature & SHA-256 BEFORE creating a job or acquiring a run pass!
                if let Err(why) = this.automations.verify_script_signature(&auto) {
                    this.automations
                        .record_run_outcome(
                            &this.realtime,
                            &claimed.run_id,
                            &auto,
                            None,
                            "failed",
                            "",
                            Some(&why),
                            None,
                        )
                        .await;
                    return;
                }

                let job_id = random_id("sjob_");
                let session_id = if !verified_card.thread_id.trim().is_empty() {
                    verified_card.thread_id.clone()
                } else {
                    format!("bot:{}", verified_card.bot_id)
                };
                let scratch_dir = match crate::bot_jobs::create_job_scratch_dir(
                    &this.host_dir,
                    &verified_card.bot_id,
                    &job_id,
                ) {
                    Ok(dir) => dir,
                    Err(err) => {
                        let why = format!("Could not create script scratch folder: {err}");
                        this.automations
                            .record_run_outcome(
                                &this.realtime,
                                &claimed.run_id,
                                &auto,
                                None,
                                "failed",
                                "",
                                Some(&why),
                                None,
                            )
                            .await;
                        return;
                    }
                };

                // B10: Acquire a real short-lived capability-limited `mrp_` run pass and register an
                // `AutomationScript` run on `this.mcp_server` restricted strictly to `auto.script_tools`!
                let run_pass_token = this
                    .acquire_run_pass(
                        &verified_card.bot_id,
                        &job_id,
                        &session_id,
                        verified_card.card_version,
                        &auto.name,
                        &verified_card.scope.allowed_spaces,
                    )
                    .await;
                if !auto.script_tools.is_empty() && !run_pass_token.starts_with("mrp_") {
                    let why =
                        "Could not acquire capability-limited run pass for script automation.";
                    this.automations
                        .record_run_outcome(
                            &this.realtime,
                            &claimed.run_id,
                            &auto,
                            Some(&job_id),
                            "failed",
                            "",
                            Some(why),
                            None,
                        )
                        .await;
                    return;
                }

                let active_job = this
                    .active_jobs
                    .register(crate::bot_jobs::ActiveBotJob::new(
                        job_id.clone(),
                        verified_card.bot_id.clone(),
                        session_id,
                        claimed.run_id.clone(),
                        verified_card.provider.clone(),
                        "automation".to_owned(),
                        String::new(),
                        scratch_dir,
                        misty_tools::TaintState::default(),
                    ));

                let mcp_run_token = random_id("hmcp_script_");
                this.mcp_server.register_run(crate::mcp_server::HostMcpRun {
                    run_token: mcp_run_token.clone(),
                    job_id: job_id.clone(),
                    bot_id: verified_card.bot_id.clone(),
                    provider: verified_card.provider.clone(),
                    caller: misty_tools::CallerKind::AutomationScript,
                    mode: verified_card.permission_mode,
                    card: verified_card.scope.clone(),
                    daily_minutes_limit: verified_card.daily_minutes_limit,
                    daily_usd_limit_cents: verified_card.daily_usd_limit_cents,
                    run_pass_token,
                    api_base: this.realtime.status().api_base,
                    active_job: Some(Arc::clone(&active_job)),
                    allowed_tools: Some(auto.script_tools.clone()),
                    script_is_approved: true,
                    origin_kind: "automation".to_owned(),
                    parent_job_id: String::new(),
                    inside_ask_turn: false,
                });

                struct ScriptRunGuard {
                    mcp_server: Arc<HostMcpServer>,
                    active_jobs: Arc<ActiveJobs>,
                    mcp_run_token: String,
                    job_id: String,
                }
                impl Drop for ScriptRunGuard {
                    fn drop(&mut self) {
                        self.mcp_server.unregister_run(&self.mcp_run_token);
                        self.active_jobs.remove(&self.job_id);
                    }
                }
                let _run_guard = ScriptRunGuard {
                    mcp_server: Arc::clone(&this.mcp_server),
                    active_jobs: Arc::clone(&this.active_jobs),
                    mcp_run_token: mcp_run_token.clone(),
                    job_id: job_id.clone(),
                };

                struct HostScriptPipe {
                    mcp_server: Arc<HostMcpServer>,
                    run_token: String,
                    runtime: tokio::runtime::Handle,
                    window_open: bool,
                }
                impl shell::script_mode::ScriptToolPipe for HostScriptPipe {
                    fn call(
                        &self,
                        domain: &str,
                        action: &str,
                        params: &Value,
                    ) -> Result<Value, String> {
                        let tool_name = format!("{domain}.{action}");
                        let mcp = Arc::clone(&self.mcp_server);
                        let token = self.run_token.clone();
                        let args = params.clone();
                        let window_open = self.window_open;
                        let result = tokio::task::block_in_place(|| {
                            self.runtime.block_on(mcp.call_tool(
                                &token,
                                &tool_name,
                                &args,
                                window_open,
                            ))
                        });
                        let text = result["content"][0]["text"]
                            .as_str()
                            .unwrap_or("")
                            .to_owned();
                        if result["isError"].as_bool() == Some(true) {
                            return Err(if text.is_empty() {
                                format!("Tool '{tool_name}' failed.")
                            } else {
                                text
                            });
                        }
                        Ok(serde_json::from_str::<Value>(&text).unwrap_or(Value::String(text)))
                    }
                }

                let pipe = Arc::new(HostScriptPipe {
                    mcp_server: Arc::clone(&this.mcp_server),
                    run_token: mcp_run_token,
                    runtime: this.runtime.clone(),
                    window_open: this.mcp_proxy.upstream_port().is_some(),
                });

                let (state, stdout_excerpt, error_text, new_hash) =
                    match this.automations.run_script_automation(&auto, pipe).await {
                        Ok(out) => {
                            let cmp = crate::automations::compare_watch_snapshot(
                                &auto.watch_snapshot_hash,
                                &out.stdout,
                            );
                            let (st, hash) = if out.exit_code != 0 || out.timed_out {
                                ("failed", None)
                            } else {
                                match cmp {
                                    crate::automations::WatchComparison::QuietUnchanged {
                                        hash,
                                    } => ("quiet", Some(hash)),
                                    crate::automations::WatchComparison::ChangedWakeBot {
                                        new_hash,
                                        ..
                                    } => ("completed", Some(new_hash)),
                                }
                            };
                            let err = if out.timed_out {
                                Some("Automation script timed out.".to_owned())
                            } else if out.exit_code != 0 {
                                Some(if out.stderr.trim().is_empty() {
                                    format!("Script exited with code {}", out.exit_code)
                                } else {
                                    out.stderr
                                })
                            } else {
                                None
                            };
                            (st, out.stdout, err, hash)
                        }
                        Err(why) => ("failed", String::new(), Some(why), None),
                    };

                let report = lock(&active_job).build_report(if let Some(ref e) = error_text {
                    format!("Script automation '{}' failed: {e}", auto.name)
                } else {
                    format!("Script automation '{}' finished ({state}).", auto.name)
                });
                let recorded_facts = lock(&active_job).recorded_facts.clone();
                let _ = this.local_db.add_daily_usage(
                    &verified_card.bot_id,
                    &crate::bot_jobs::today_day_key(),
                    report.working_seconds.max(1),
                    report.cost_cents.unwrap_or(0),
                );
                if this.realtime.status().connected {
                    let complete_state = if state == "failed" {
                        "failed"
                    } else {
                        "completed"
                    };
                    if let Err(err) = this
                        .realtime
                        .call(
                            &format!("/me/bots/{}/jobs/{job_id}/complete", verified_card.bot_id),
                            json!({
                                "state": complete_state,
                                "report_json": report,
                                "recorded_facts_json": recorded_facts,
                                "working_seconds": report.working_seconds,
                                "cost_cents": report.cost_cents.unwrap_or(0),
                                "stop_reason": error_text.as_deref().unwrap_or(""),
                            }),
                        )
                        .await
                    {
                        tracing::warn!(
                            bot_id = %verified_card.bot_id,
                            job_id = %job_id,
                            error = ?err,
                            "failed to report script automation job completion"
                        );
                    }
                }
                this.automations
                    .record_run_outcome(
                        &this.realtime,
                        &claimed.run_id,
                        &auto,
                        Some(&job_id),
                        state,
                        &stdout_excerpt,
                        error_text.as_deref(),
                        new_hash.as_deref(),
                    )
                    .await;
                return;
            }

            if !auto.prompt.trim().is_empty() {
                let run_id = random_id("arun_");
                let session_id = if !verified_card.thread_id.trim().is_empty() {
                    verified_card.thread_id.clone()
                } else {
                    format!("bot:{}", verified_card.bot_id)
                };
                let mode_str = match verified_card.permission_mode {
                    misty_tools::PermissionMode::Bypass => "full_access",
                    misty_tools::PermissionMode::ApprovedAhead => "accept_edits",
                    misty_tools::PermissionMode::Ask => "supervised",
                };
                let start_res = crate::automations::retry_start_only(
                    &crate::automations::START_RETRY_DELAYS,
                    |_| {
                        let this = this.clone();
                        let auto = auto.clone();
                        let card = verified_card.clone();
                        let session_id = session_id.clone();
                        let run_id = run_id.clone();
                        async move {
                            let started = this
                                .start_bot_turn(RemoteTurnStartParams {
                                    session: session_id,
                                    run_id: run_id.clone(),
                                    request_id: format!(
                                        "auto:{}:{}",
                                        auto.id, claimed.scheduled_for_ms
                                    ),
                                    client_message_id: run_id,
                                    provider: card.provider.clone(),
                                    model: card.model.clone(),
                                    effort: None,
                                    location: None,
                                    instructions: card.instructions.clone(),
                                    approval_policy: Some(mode_str.to_owned()),
                                    prompt: auto.prompt.clone(),
                                    prompt_prefix: None,
                                    attachments: Vec::new(),
                                    files: Vec::new(),
                                    sender: format!("automation:{}", auto.id),
                                    owner_client: REMOTE_ENGINE_CLIENT,
                                    host_label: computer_name(),
                                    project: false,
                                    approved_here: false,
                                    verified_card: Some(card),
                                    origin_kind: "automation".to_owned(),
                                })
                                .await
                                .map_err(|(_, msg)| msg)?;
                            if let RemoteTurnStartResult::Dispatched { fut, .. } = started {
                                fut.await.map_err(|e| e.to_string())?;
                            }
                            Ok(())
                        }
                    },
                )
                .await;
                let (state, err) = match start_res {
                    Ok(()) => ("completed", None),
                    Err(why) => ("failed", Some(why)),
                };
                this.automations
                    .record_run_outcome(
                        &this.realtime,
                        &claimed.run_id,
                        &auto,
                        Some(&run_id),
                        state,
                        "",
                        err.as_deref(),
                        None,
                    )
                    .await;
            }
        });
    }

    /// Emergency `stop_all_bots()` kill switch (Milestone 2).
    /// Bumps local epoch, cancels all delegated exchanges, force-stops all active Bot runs
    /// immediately (even when server is unreachable!), and revokes all local Bot run passes/tokens.
    pub(crate) async fn stop_all_bots(&self) -> Result<Value, String> {
        let epoch = self
            .device_trust
            .bump_stop_all_bots_epoch()
            .map_err(|e| e.to_string())?;
        let canceled_exchanges = self.exchanges.cancel_all();
        let active_sessions: Vec<String> = self
            .active_jobs
            .all_sessions()
            .into_iter()
            .map(|(job_id, session)| {
                self.active_jobs.remove(&job_id);
                session
            })
            .collect();
        let mut all_bot_sessions = active_sessions;
        for info in self.engines.list() {
            if !all_bot_sessions.contains(&info.session) {
                all_bot_sessions.push(info.session);
            }
        }
        let by = self.owner_actor_id("stop-all-bots");
        let stopped_sessions = self
            .engines
            .force_stop_sessions(&all_bot_sessions, &by)
            .await;
        let revoked_mcp = self.mcp_server.revoke_all_bot_runs().len();
        let revoked_api = self.runs.revoke_all_bot_tokens();
        let canceled_count = canceled_exchanges.len();
        if !canceled_exchanges.is_empty() && self.realtime.status().connected {
            let rt = Arc::clone(&self.realtime);
            self.runtime.spawn(async move {
                for child in canceled_exchanges {
                    if let Err(err) = rt
                        .patch(
                            &format!("/me/bots/exchanges/{}", child.exchange_id),
                            json!({ "state": "canceled" }),
                        )
                        .await
                    {
                        tracing::warn!(
                            exchange_id = %child.exchange_id,
                            error = ?err,
                            "failed to notify server of canceled child delegation during stop_all_bots"
                        );
                    }
                }
            });
        }
        Ok(json!({
            "stopped": true,
            "stop_all_bots_epoch": epoch,
            "stopped_sessions": stopped_sessions,
            "canceled_exchanges": canceled_count,
            "revoked_mcp_tokens": revoked_mcp,
            "revoked_api_tokens": revoked_api,
        }))
    }

    /// Called on wake/reconnect to mark active jobs for lease re-verification before external actions.
    pub(crate) fn on_reconnected(&self) {
        self.active_jobs.mark_all_need_lease_reverify();
    }

    /// Owner-qualified actor identity so any confirmed device of the same owner can stop/steer.
    pub(super) fn owner_actor_id(&self, device_id: &str) -> String {
        let owner = self
            .realtime
            .status()
            .account
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| "owner".to_owned());
        engine::approvals::owner_scoped_sender(&owner, device_id)
    }

    pub(super) fn run_scheduled(self: &Arc<Self>, due: crate::bot_worker::DueRun) {
        let this = self.clone();
        self.runtime.spawn(async move {
            let occurrence = due.run.occurrence_id.clone();
            let (outcome, reply, error) = this.scheduled_turn(due).await;
            this.bot_worker
                .finish_scheduled_run(&occurrence, outcome, reply, error);
            this.clients.broadcast_sinks(this.runs.counts());
        });
    }

    async fn scheduled_turn(
        self: &Arc<Self>,
        due: crate::bot_worker::DueRun,
    ) -> (&'static str, String, Option<String>) {
        let session = due.setup.session_id.clone();
        let (sink, mut hears) = self.hear_session(&session);
        let started = crate::automations::retry_start_only(
            &crate::automations::START_RETRY_DELAYS[..(due.retry_limit as usize).min(3)],
            |_| self.begin_scheduled(&due),
        )
        .await;
        let ended = match started {
            Err(error) => ("failed", String::new(), Some(error)),
            Ok(()) => turn_end(&due.run.run_id, &mut hears).await,
        };
        self.clients.remove_broadcast_sink(sink);
        ended
    }

    async fn begin_scheduled(
        self: &Arc<Self>,
        due: &crate::bot_worker::DueRun,
    ) -> Result<(), String> {
        let setup = &due.setup;
        let started = self
            .start_bot_turn(RemoteTurnStartParams {
                session: setup.session_id.clone(),
                run_id: due.run.run_id.clone(),
                request_id: due.run.occurrence_id.clone(),
                client_message_id: due.run.occurrence_id.clone(),
                provider: setup.provider.clone(),
                model: setup.model.clone(),
                effort: None,
                location: setup.location.clone(),
                instructions: setup.instructions.clone(),
                approval_policy: None,
                prompt: due.run.prompt.clone(),
                prompt_prefix: None,
                attachments: Vec::new(),
                files: Vec::new(),
                sender: "schedule".to_owned(),
                owner_client: REMOTE_ENGINE_CLIENT,
                host_label: computer_name(),
                project: false,
                approved_here: false,
                verified_card: None,
                origin_kind: "automation".to_owned(),
            })
            .await
            .map_err(|(_, message)| message)?;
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
                Err(error.to_string())
            }
        }
    }

    pub(crate) fn send_bot_turns(&self) {
        let device = lock(&self.device_id).clone().unwrap_or_default();
        self.runtime.spawn(self.bot_turns.clone().send_kept(device));
    }

    pub(super) fn hear_session(
        &self,
        session: &str,
    ) -> (u64, tokio::sync::mpsc::UnboundedReceiver<HostEvent>) {
        let sink = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
        let (heard, hears) = tokio::sync::mpsc::unbounded_channel();
        let session = session.to_owned();
        self.clients.insert_broadcast_sink(
            sink,
            Arc::new(move |event| {
                let own = match &event {
                    HostEvent::EngineOutput { session: from, .. }
                    | HostEvent::EngineClosed { session: from } => *from == session,
                    _ => false,
                };
                if own {
                    let _ = heard.send(event);
                }
            }),
        );
        (sink, hears)
    }

    pub(crate) fn set_device_id(&self, device_id: Option<String>) {
        *lock(&self.device_id) = device_id;
        self.sync_account_trust();
    }

    fn rebind_account_from_realtime(&self) {
        if let Some(account) = self.realtime.status().account.filter(|a| !a.is_empty()) {
            self.device_trust.rebind_account(&account);
            self.local_db.rebind_account(&account);
        }
    }

    /// Rebinds sealed trust & local SQLite state to the real authenticated account,
    /// pins this computer's own confirmed keys from `/me/devices` (matched against local
    /// sealed keys!), and reconciles peer confirmations & revocations without blind TOFU.
    pub(crate) fn sync_account_trust(&self) {
        self.rebind_account_from_realtime();
        let device_id = lock(&self.device_id).clone();
        let realtime = Arc::clone(&self.realtime);
        let device_trust = Arc::clone(&self.device_trust);
        let local_db = Arc::clone(&self.local_db);
        let vault = Arc::clone(&self.vault);
        self.runtime.spawn(async move {
            reconcile_account_trust(&realtime, &device_trust, &local_db, &vault, device_id).await;
        });
    }

    pub(crate) async fn sync_account_trust_now(&self) {
        self.rebind_account_from_realtime();
        let device_id = lock(&self.device_id).clone();
        reconcile_account_trust(
            &self.realtime,
            &self.device_trust,
            &self.local_db,
            &self.vault,
            device_id,
        )
        .await;
    }

    /// Whether this computer knows the device by this key. One confirmed on another device since this computer connected
    /// is known by what that device signed, so the signed notes are read again before it is refused.
    pub(super) async fn learn_device(
        &self,
        device_id: &str,
        jkt: &str,
    ) -> Result<(), crate::device_trust::TrustError> {
        use crate::device_trust::TrustError;
        let mut learned = self.learned.lock().await;
        let known = self.verify_request_key(device_id, jkt);
        let new = matches!(
            known,
            Err(TrustError::UnknownDevice(_) | TrustError::KeyMismatch(_))
        );
        if !new || learned.is_some_and(|at| at.elapsed() < LEARN_AGAIN) {
            return known;
        }
        self.sync_account_trust_now().await;
        *learned = Some(std::time::Instant::now());
        self.verify_request_key(device_id, jkt)
    }

    pub(crate) fn send_hello(&self) {
        self.realtime.send_raw(self.hello().to_string());
    }

    fn hello(&self) -> Value {
        json!({
            "type": "host.hello",
            "name": computer_name(),
            "platform": host_platform(),
            "remote_control": self.settings.kept().remote_control,
            "stop_all_bots_epoch": self.device_trust.stop_all_bots_epoch(),
        })
    }

    /// Tells the owner's other devices what this computer can run, so they offer only what works here.
    /// Asking every agent CLI takes seconds, so it has a thread of its own.
    pub(crate) fn tell_abilities(self: &Arc<Self>) {
        let this = self.clone();
        std::thread::spawn(move || {
            let agents = this.providers.probe(&computer_name(), false);
            this.tell_if_new(abilities(&agents));
        });
    }

    fn tell_if_new(&self, abilities: Value) {
        let mut told = lock(&self.told_abilities);
        if told.as_ref() == Some(&abilities) {
            return;
        }
        let mut hello = self.hello();
        hello["capabilities"] = abilities.clone();
        self.realtime.send_raw(hello.to_string());
        *told = Some(abilities);
    }

    /// A new connection may be to a server that never heard it.
    pub(crate) fn forget_told_abilities(&self) {
        *lock(&self.told_abilities) = None;
    }

    /// Explicitly trusts a confirmed device's user-present key in the sealed store.
    pub(crate) fn trust(
        &self,
        device_id: String,
        user_present_jkt: String,
        background_jkt: String,
    ) -> std::io::Result<()> {
        let own = lock(&self.device_id)
            .clone()
            .unwrap_or_else(|| "local".to_owned());
        self.device_trust
            .trust_confirmed_device(device_id, user_present_jkt, background_jkt, own)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::PermissionDenied, err))
    }

    /// The app on this computer says which keys it signs with. Only what they signed counts as signed here.
    pub(crate) fn know_own_keys(
        &self,
        device_id: &str,
        user_present_jkt: &str,
        background_jkt: &str,
    ) -> Result<(), String> {
        if device_id.trim().is_empty() || user_present_jkt.trim().is_empty() {
            return Err("This computer's keys are missing.".to_owned());
        }
        self.rebind_account_from_realtime();
        self.device_trust
            .pin_self(device_id, user_present_jkt, background_jkt)
            .map_err(|error| error.to_string())?;
        self.sync_account_trust();
        Ok(())
    }

    /// The app on this computer says which key it signed in with. It has to give its own keys first.
    pub(crate) fn know_own_sign_in(&self, device_id: &str, jkt: &str) -> Result<(), String> {
        if jkt.trim().is_empty() || !self.device_trust.is_self(device_id) {
            return Err("This computer's keys aren't known yet.".to_owned());
        }
        *lock(&self.own_sign_in) = Some(jkt.to_owned());
        Ok(())
    }

    /// Whether `device_id` signed a request with a key it is known by. The app here signs what it asks this same
    /// computer with its sign-in key. That key counts for nothing else: not for a Bot's card, not for an approval.
    pub(super) fn verify_request_key(
        &self,
        device_id: &str,
        jkt: &str,
    ) -> Result<(), crate::device_trust::TrustError> {
        if self.device_trust.is_self(device_id)
            && !self.device_trust.is_removed(device_id)
            && lock(&self.own_sign_in).as_deref() == Some(jkt)
        {
            return Ok(());
        }
        self.device_trust.verify_device_key(device_id, jkt)
    }

    pub(crate) fn audit(&self, limit: usize) -> Vec<RemoteAuditEntry> {
        let _guard = lock(&self.audit_lock);
        let Ok(raw) = std::fs::read_to_string(&self.audit_path) else {
            return Vec::new();
        };
        let mut entries: Vec<RemoteAuditEntry> = raw
            .lines()
            .filter_map(|line| serde_json::from_str::<RemoteAuditEntry>(line).ok())
            .collect();
        entries.reverse();
        if limit > 0 && entries.len() > limit {
            entries.truncate(limit);
        }
        entries
    }

    pub(crate) fn close_stream(&self, stream_id: &str) {
        let removed = lock(&self.streams).remove(stream_id);
        let Some(active) = removed else {
            return;
        };
        match active.kind {
            StreamKind::Terminal { terminal_id } => {
                match self.over_ssh(&terminal_id) {
                    Some(ssh) => ssh.detach_terminal(active.virtual_client, &terminal_id),
                    None => self.terminals.detach(active.virtual_client, &terminal_id),
                }
                self.clients.remove_sink(active.virtual_client);
            }
            StreamKind::HostEvents | StreamKind::Run => {
                self.clients.remove_broadcast_sink(active.virtual_client);
            }
            StreamKind::Reply => {}
        }
    }

    pub(crate) fn close_all_streams(&self) {
        let ids: Vec<String> = lock(&self.streams).keys().cloned().collect();
        for id in ids {
            if self.over_bridge(&id) {
                self.emit_stream_close(&id);
            }
            self.close_stream(&id);
        }
    }

    pub(crate) fn close_relay_streams(&self) {
        let ids: Vec<String> = lock(&self.streams).keys().cloned().collect();
        for id in ids.iter().filter(|id| !self.over_bridge(id)) {
            self.close_stream(id);
        }
    }

    pub(crate) fn handle_frame(self: &Arc<Self>, frame: &Value) {
        match frame["type"].as_str() {
            Some("host.stream_close") => {
                if let Some(stream_id) = frame["stream_id"].as_str() {
                    self.close_stream(stream_id);
                }
                return;
            }
            Some("host.queue") => {
                self.read_queue();
                self.look_at_memory();
                return;
            }
            Some("host.request") => {}
            _ => return,
        }
        let Ok(request) = serde_json::from_value::<IncomingRequest>(frame.clone()) else {
            return;
        };
        let subject = subject_of(&request.op, &request.args);
        let target_device = lock(&self.device_id).clone().unwrap_or_default();
        // Remote control is about other devices. A Bot's message from this computer comes the same way, and the
        // checks below hold it to this computer's own key.
        let from_here = !target_device.is_empty()
            && request.from_device_id.eq_ignore_ascii_case(&target_device);
        if !from_here && !self.settings.kept().remote_control {
            self.reply_error(
                &request.request_id,
                "remote_control_off",
                "Remote control is off on this device.",
            );
            return;
        }
        let args_bytes = compact_args(&request.args);
        let proof_req = session::HostRequest {
            request_id: &request.request_id,
            target_device_id: &target_device,
            op: &request.op,
            args: &args_bytes,
            issued_at: now_secs(),
        };
        let verified = match session::verify_host_proof(
            &request.proof,
            &proof_req,
            &request.from_jkt,
            now_secs(),
        ) {
            Ok(verified) => verified,
            Err(_) => {
                self.record_audit(
                    &request.from_device_id,
                    &request.op,
                    &subject,
                    "refused",
                    "invalid_proof",
                );
                self.reply_error(
                    &request.request_id,
                    "invalid_proof",
                    "The request's proof is not valid.",
                );
                return;
            }
        };
        if !self.remember_jti(&verified.jti) {
            self.record_audit(
                &request.from_device_id,
                &request.op,
                &subject,
                "refused",
                "replay",
            );
            self.reply_error(
                &request.request_id,
                "invalid_proof",
                "That request was already seen.",
            );
            return;
        }
        // Milestone 2: NO TOFU! Verify against sealed DeviceTrust store + local_removed_devices blocklist.
        if let Err(err) = self.verify_request_key(&request.from_device_id, &verified.jkt) {
            if !self.realtime.status().signed_in {
                return self.refuse_device(&request, &subject, &err);
            }
            let this = self.clone();
            self.runtime.spawn(async move {
                match this
                    .learn_device(&request.from_device_id, &verified.jkt)
                    .await
                {
                    Ok(()) => this.run_known(&request, &subject, &target_device),
                    Err(err) => this.refuse_device(&request, &subject, &err),
                }
            });
            return;
        }
        self.run_known(&request, &subject, &target_device);
    }

    fn refuse_device(
        &self,
        request: &IncomingRequest,
        subject: &str,
        err: &crate::device_trust::TrustError,
    ) {
        let code = match err {
            crate::device_trust::TrustError::RevokedDevice(_) => "device_revoked",
            crate::device_trust::TrustError::UnknownDevice(_) => "device_unconfirmed",
            _ => "device_key_changed",
        };
        self.record_audit(
            &request.from_device_id,
            &request.op,
            subject,
            "refused",
            code,
        );
        self.reply_error(&request.request_id, code, &err.to_string());
    }

    /// Runs what a device this computer trusts asked for.
    fn run_known(self: &Arc<Self>, request: &IncomingRequest, subject: &str, target_device: &str) {
        if requires_two_factor(&request.op)
            && !request.two_factor_verified
            && !request.from_device_id.eq_ignore_ascii_case(target_device)
        {
            self.record_audit(
                &request.from_device_id,
                &request.op,
                subject,
                "refused",
                "two_factor_required",
            );
            self.reply_error(
                &request.request_id,
                "two_factor_required",
                "Turn on two-factor authentication to use terminals, folders, or steering from another device.",
            );
            return;
        }
        self.run_request(request);
    }

    fn run_request(self: &Arc<Self>, request: &IncomingRequest) {
        let subject = subject_of(&request.op, &request.args);
        match self.dispatch(request, &subject) {
            Ok(DispatchOutcome::Now(result)) => {
                self.record_audit(
                    &request.from_device_id,
                    &request.op,
                    &subject,
                    "allowed",
                    "",
                );
                self.reply_ok(&request.request_id, result);
            }
            Ok(DispatchOutcome::Stream {
                result,
                stream_id,
                flush,
            }) => {
                self.record_audit(
                    &request.from_device_id,
                    &request.op,
                    &subject,
                    "allowed",
                    "",
                );
                self.reply_ok_stream(&request.request_id, result, &stream_id);
                flush();
            }
            Ok(DispatchOutcome::Async) => {}
            Err((code, message)) => {
                self.record_audit(
                    &request.from_device_id,
                    &request.op,
                    &subject,
                    "refused",
                    code,
                );
                self.reply_error(&request.request_id, code, &message);
            }
        }
    }

    fn remember_jti(&self, jti: &str) -> bool {
        let now = now_secs();
        let mut seen = lock(&self.seen_jtis);
        while let Some((_, at)) = seen.front() {
            if now.saturating_sub(*at) > session::HOST_PROOF_MAX_AGE_SECS * 2 {
                seen.pop_front();
            } else {
                break;
            }
        }
        if seen.iter().any(|(existing, _)| existing == jti) {
            return false;
        }
        if seen.len() >= MAX_SEEN_JTIS {
            seen.pop_front();
        }
        seen.push_back((jti.to_owned(), now));
        true
    }

    pub(crate) fn providers(&self) -> Arc<crate::provider_probe::ProviderProbeCache> {
        self.providers.clone()
    }

    pub(crate) fn authorized_root_strings(&self) -> Vec<String> {
        self.authorized_roots()
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect()
    }

    pub(crate) fn host_max_approval_policy(&self) -> &'static str {
        if self.settings.kept().remote_control {
            "accept_edits"
        } else {
            "supervised"
        }
    }

    #[cfg(test)]
    pub(crate) fn set_environment_path(&self, path: Option<PathBuf>) {
        *lock(&self.environment_path) = path;
    }

    #[cfg(test)]
    pub(crate) fn set_binary_override(&self, path: Option<PathBuf>) {
        *lock(&self.binary_override) = path;
    }

    fn environment_path(&self) -> Option<PathBuf> {
        lock(&self.environment_path).clone()
    }

    pub(super) fn save_ledger_locked(&self, entries: &HashMap<String, RequestLedgerEntry>) {
        let stored = StoredLedger {
            entries: entries.clone(),
        };
        let _ = crate::terminal::persist::io::save_json_to_path(&self.ledger_path, &stored);
    }

    pub(crate) fn complete_remote_turn_ledger(&self, request_id: &str, outcome: Value) {
        let mut ledger = lock(&self.request_ledger);
        if let Some(entry) = ledger.get_mut(request_id) {
            entry.outcome = Some(outcome);
            self.save_ledger_locked(&ledger);
        }
    }

    pub(crate) fn rollback_remote_turn_ledger(&self, request_id: &str) {
        let mut ledger = lock(&self.request_ledger);
        if ledger.remove(request_id).is_some() {
            self.save_ledger_locked(&ledger);
        }
    }

    pub(crate) fn clear_answered_ask(&self, session: &str, ask_id: &str) {
        lock(&self.answered_asks).remove(&(session.to_owned(), ask_id.to_owned()));
    }

    pub(super) fn authorized_roots(&self) -> Vec<PathBuf> {
        let mut roots = BTreeSet::new();
        for info in self.engines.list() {
            if let Some(folder) = info.folder {
                if let Ok(canon) = std::fs::canonicalize(folder) {
                    roots.insert(canon);
                }
            }
        }
        for term in self.terminals.list() {
            if let Ok(canon) = std::fs::canonicalize(term.folder) {
                roots.insert(canon);
            }
        }
        if let Some(env_path) = self.environment_path() {
            if let Ok(raw) = std::fs::read_to_string(&env_path) {
                if let Ok(parsed) = crate::environment::parse_environment_toml(&raw) {
                    for folder in parsed.sandbox.allowed_folders {
                        let path = Path::new(&folder);
                        if path.is_absolute()
                            && !path
                                .components()
                                .any(|component| matches!(component, Component::ParentDir))
                        {
                            if let Ok(canon) = std::fs::canonicalize(path) {
                                roots.insert(canon);
                            }
                        }
                    }
                }
            }
        }
        roots.into_iter().collect()
    }

    pub(super) fn authorized_path(&self, raw: &str) -> Result<PathBuf, (&'static str, String)> {
        let path = Path::new(raw);
        if !path.is_absolute()
            || path
                .components()
                .any(|component| matches!(component, Component::ParentDir))
        {
            return Err((
                "denied",
                "Path must be absolute without parent traversal.".into(),
            ));
        }
        let canonical = std::fs::canonicalize(path)
            .map_err(|_| ("not_found", "Folder or file not found.".into()))?;
        let roots = self.authorized_roots();
        if roots.iter().any(|root| canonical.starts_with(root)) {
            Ok(canonical)
        } else {
            Err((
                "denied",
                "That path is not inside an active agent folder.".into(),
            ))
        }
    }

    pub(super) fn reply_small(&self, request_id: &str, result: Value) {
        let frame = json!({
            "type": "host.answer",
            "request_id": request_id,
            "ok": true,
            "result": result,
        });
        self.send_back(request_id, None, true, &frame);
    }

    pub(super) fn reply_ok_stream(&self, request_id: &str, result: Value, stream_id: &str) {
        let frame = json!({
            "type": "host.answer",
            "request_id": request_id,
            "ok": true,
            "result": result,
            "stream_id": stream_id,
        });
        self.send_back(request_id, Some(stream_id), true, &frame);
    }

    pub(super) fn reply_error(&self, request_id: &str, code: &str, message: &str) {
        let frame = json!({
            "type": "host.answer",
            "request_id": request_id,
            "ok": false,
            "error": { "code": code, "message": message },
        });
        self.send_back(request_id, None, true, &frame);
    }

    pub(super) fn emit_stream(&self, stream_id: &str, seq: u64, data: Value) {
        let frame = json!({
            "type": "host.stream",
            "stream_id": stream_id,
            "seq": seq,
            "data": data,
        });
        self.send_back(stream_id, None, false, &frame);
    }

    pub(super) fn emit_stream_close(&self, stream_id: &str) {
        let frame = json!({
            "type": "host.stream_close",
            "stream_id": stream_id,
        });
        self.send_back(stream_id, None, true, &frame);
    }

    pub(super) fn record_audit(
        &self,
        from_device_id: &str,
        op: &str,
        subject: &str,
        outcome: &str,
        detail: &str,
    ) {
        let entry = RemoteAuditEntry {
            at_ms: now_ms(),
            from_device_id: from_device_id.to_owned(),
            op: op.to_owned(),
            subject: subject.to_owned(),
            outcome: outcome.to_owned(),
            detail: detail.to_owned(),
        };
        let Ok(line) = serde_json::to_string(&entry) else {
            return;
        };
        let _guard = lock(&self.audit_lock);
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.audit_path)
        {
            let _ = writeln!(file, "{line}");
        }
    }

    fn prune_audit(&self) {
        let _guard = lock(&self.audit_lock);
        let Ok(raw) = std::fs::read_to_string(&self.audit_path) else {
            return;
        };
        let cutoff = now_ms().saturating_sub(AUDIT_KEEP_MS);
        let kept: Vec<String> = raw
            .lines()
            .filter_map(|line| serde_json::from_str::<RemoteAuditEntry>(line).ok())
            .filter(|entry| entry.at_ms >= cutoff)
            .filter_map(|entry| serde_json::to_string(&entry).ok())
            .collect();
        let _ = std::fs::write(
            &self.audit_path,
            kept.join("\n") + if kept.is_empty() { "" } else { "\n" },
        );
    }
}

pub(crate) const AGENT_CONTROL_KEY_SERVICE: &str = "com.mistysys.desktop.agent-control";

fn load_sealed_key_jkt(vault: &Arc<dyn Vault>, service: &str, slot: &str) -> Option<String> {
    use base64::Engine as _;
    let encoded = vault.load(service, slot).ok().flatten()?;
    let bytes = base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(encoded.trim())
        .ok()?;
    let key = session::ProofKey::from_secret(&bytes).ok()?;
    Some(key.thumbprint().to_owned())
}

/// B5: Rebinds trust state to the authenticated account, pins this computer's own confirmed
/// keys from `/me/devices` ONLY after matching against locally sealed keys, and reconciles
/// peer confirmations & revocations strictly via verified signed notes (never blind TOFU!).
pub(super) async fn reconcile_account_trust(
    realtime: &Arc<Realtime>,
    device_trust: &Arc<DeviceTrust>,
    local_db: &Arc<LocalJobDb>,
    vault: &Arc<dyn Vault>,
    device_id: Option<String>,
) {
    let status = realtime.status();
    let Some(account) = status.account.filter(|a| !a.is_empty()) else {
        return;
    };
    device_trust.rebind_account(&account);
    local_db.rebind_account(&account);
    if !status.signed_in {
        return;
    }
    let Some(own_device_id) = device_id.filter(|d| !d.trim().is_empty()) else {
        return;
    };

    let local_up_jkt = load_sealed_key_jkt(
        vault,
        AGENT_CONTROL_KEY_SERVICE,
        &format!("agent-control/{account}:{own_device_id}:user_present"),
    );
    let local_bg_jkt = load_sealed_key_jkt(
        vault,
        AGENT_CONTROL_KEY_SERVICE,
        &format!("agent-control/{account}:{own_device_id}:background"),
    );
    let local_host_jkt = realtime.local_host_jkt();

    // 1. Fetch `/me/devices`, locate this confirmed device, verify against locally sealed keys,
    //    and pin self via `DeviceTrust::pin_self`.
    let mut inline_confirmations: Vec<crate::device_trust::DeviceConfirmNote> = Vec::new();
    match realtime.get("/me/devices").await {
        Ok(devices_val) => {
            if let Some(devices) = devices_val["devices"].as_array() {
                for dev in devices {
                    let id = dev["id"].as_str().unwrap_or("").trim();
                    let confirmed = dev["confirmed_at"].as_str().is_some_and(|s| !s.is_empty());
                    let revoked = dev["revoked_at"].as_str().is_some_and(|s| !s.is_empty());
                    if !confirmed || revoked {
                        continue;
                    }
                    let up_jkt = dev["user_present_jkt"].as_str().unwrap_or("").trim();
                    let bg_jkt = dev["background_jkt"].as_str().unwrap_or("").trim();
                    if id.eq_ignore_ascii_case(&own_device_id) {
                        if up_jkt.is_empty() || device_trust.knows_self(id, up_jkt, bg_jkt) {
                            continue;
                        }
                        let local_matches = if let Some(ref lu) = local_up_jkt {
                            up_jkt == lu
                                && local_bg_jkt
                                    .as_ref()
                                    .is_none_or(|lb| bg_jkt.is_empty() || bg_jkt == lb)
                        } else if let Some(ref lb) = local_bg_jkt {
                            !bg_jkt.is_empty() && bg_jkt == lb
                        } else if let Some(ref lh) = local_host_jkt {
                            up_jkt == lh || (!bg_jkt.is_empty() && bg_jkt == lh)
                        } else {
                            false
                        };
                        if local_matches {
                            if let Err(err) = device_trust.pin_self(id, up_jkt, bg_jkt) {
                                tracing::warn!(
                                    device_id = %id,
                                    error = %err,
                                    "failed to pin self device keys in sealed trust store"
                                );
                            }
                        } else {
                            tracing::warn!(
                                device_id = %id,
                                "refused to pin self keys from /me/devices because they do not match local sealed keys"
                            );
                        }
                    } else if let (Some(signed_note), Some(confirmed_by)) = (
                        dev["signed_note"].as_str().filter(|s| !s.is_empty()),
                        dev["confirmed_by_device_id"]
                            .as_str()
                            .filter(|s| !s.is_empty()),
                    ) {
                        inline_confirmations.push(crate::device_trust::DeviceConfirmNote {
                            confirmation_id: dev["confirmation_id"]
                                .as_str()
                                .unwrap_or("")
                                .to_owned(),
                            target_device_id: id.to_owned(),
                            user_present_jkt: up_jkt.to_owned(),
                            background_jkt: bg_jkt.to_owned(),
                            confirmed_by_device_id: confirmed_by.to_owned(),
                            signed_note: signed_note.to_owned(),
                        });
                    }
                }
            }
        }
        Err(err) => {
            tracing::debug!(error = ?err, "could not fetch /me/devices during trust sync");
        }
    }

    // 2. Fetch `/me/devices/revocations` and apply any immediately verifiable revocations.
    let mut revocations: Vec<crate::device_trust::DeviceRevokeNote> = Vec::new();
    if let Ok(rev_val) = realtime.get("/me/devices/revocations").await {
        if let Some(arr) = rev_val["revocations"].as_array() {
            for item in arr {
                if let Ok(note) =
                    serde_json::from_value::<crate::device_trust::DeviceRevokeNote>(item.clone())
                {
                    if !note.target_device_id.is_empty()
                        && !note.revoked_by_device_id.is_empty()
                        && !note.signed_note.is_empty()
                    {
                        revocations.push(note);
                    }
                }
            }
        }
    }
    for note in &revocations {
        let _ = device_trust.verify_and_apply_revocation(note);
    }

    // 3. Reconcile confirmed peer devices strictly via signed `DOMAIN_DEVICE_CONFIRM` notes
    //    from `/me/devices/confirmations` (fixed-point transitive closure, NEVER blind TOFU!).
    let mut confirmations = inline_confirmations;
    if let Ok(conf_val) = realtime.get("/me/devices/confirmations").await {
        if let Some(arr) = conf_val["confirmations"].as_array() {
            for item in arr {
                if item["state"].as_str() != Some("confirmed") {
                    continue;
                }
                if let Ok(note) =
                    serde_json::from_value::<crate::device_trust::DeviceConfirmNote>(item.clone())
                {
                    if !note.target_device_id.is_empty()
                        && !note.confirmed_by_device_id.is_empty()
                        && !note.signed_note.is_empty()
                    {
                        confirmations.push(note);
                    }
                }
            }
        }
    }
    let max_passes = confirmations.len().max(1);
    let mut applied = vec![false; confirmations.len()];
    for _ in 0..max_passes {
        let mut progress = false;
        for (idx, note) in confirmations.iter().enumerate() {
            if applied[idx] {
                continue;
            }
            if device_trust.verify_and_trust_confirmation(note).is_ok() {
                applied[idx] = true;
                progress = true;
            }
        }
        if !progress {
            break;
        }
    }

    // 4. Re-apply revocations so revocations signed by newly transitively-trusted devices take effect.
    for note in &revocations {
        let _ = device_trust.verify_and_apply_revocation(note);
    }
}

#[cfg(test)]
#[path = "remote_control_tests.rs"]
mod tests;
