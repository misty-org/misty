use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use misty_core::protocol::{HostEvent, RemoteAuditEntry};
use serde_json::{json, Value};

use crate::host::bots::bot_card::BotCardVerifier;
use crate::host::bots::bot_exchanges::BotExchangeCoordinator;
use crate::host::bots::bot_jobs::{ActiveJobs, LocalJobDb};
use crate::host::clients::Clients;
use crate::host::mcp::mcp_proxy::McpProxy;
use crate::host::mcp::mcp_server::HostMcpServer;
use crate::host::mcp::permission_docs::PermissionDocCache;
use crate::host::projects::project_bridge::ProjectBridge;
use crate::host::remote::app_calls::AppCalls;
use crate::host::remote::device_trust::DeviceTrust;
use crate::host::remote::realtime::{Realtime, Vault};
use crate::host::runs::agent_runs::AgentRuns;
use crate::host::runs::engines::Engines;
use crate::host::runs::run_family::OneAtATime;
use crate::host::runs::run_table::Runs;
use crate::host::settings::Settings;
use crate::host::terminals::Terminals;

#[path = "app_requests.rs"]
mod app_requests;
#[path = "../bots/bot_chat.rs"]
mod bot_chat;
#[path = "../bots/bot_check.rs"]
mod bot_check;
#[path = "../memory/memory_refresh.rs"]
mod memory_refresh;
#[path = "paired_stream.rs"]
mod paired_stream;
#[path = "paired_terminal.rs"]
mod paired_terminal;
#[path = "pieces.rs"]
mod pieces;
#[path = "../projects/project_runs.rs"]
mod project_runs;
#[path = "../projects/project_tools.rs"]
mod project_tools;
#[path = "../runs/queued.rs"]
pub(crate) mod queued;
#[path = "remote_control_dispatch.rs"]
mod remote_control_dispatch;
#[path = "remote_control_streams.rs"]
mod remote_control_streams;
#[path = "remote_control_turns.rs"]
mod remote_control_turns;
pub(crate) use remote_control_turns::{parse_saved_turns, seed_isolated_cli_auth};
#[path = "../bots/bot_computers.rs"]
mod bot_computers;
#[path = "remote_control_types.rs"]
mod remote_control_types;
#[path = "remote_projects.rs"]
mod remote_projects;
pub(crate) use bot_computers::kept_files;
#[path = "../runs/workflows.rs"]
mod hosted_workflows;
#[path = "../projects/shared_turn.rs"]
mod shared_turn;
#[path = "../projects/shared_workspaces.rs"]
mod shared_workspaces;
#[path = "../runs/workflow_tools.rs"]
mod workflow_tools;

use remote_control_types::{
    compact_args, host_platform, now_ms, now_secs, requires_two_factor, shown_file, str_arg,
    subject_of, terminal_payload, u16_arg, ActiveStream, BufferedStreamState, DispatchOutcome,
    IncomingRequest, StoredLedger, StreamKind, AUDIT_FILE, AUDIT_KEEP_MS, LEDGER_FILE,
    MAX_DIFF_BYTES, MAX_LEDGER_ENTRIES, MAX_LIST_ENTRIES, MAX_SEEN_JTIS, VIRTUAL_CLIENT_BASE,
};
pub(crate) use remote_control_types::{
    computer_name, extract_outcome, lock, normalize_and_cap_approval_policy,
    normalize_request_answer, random_id, turn_end, BotTurnExtra, DelegateReplyTarget,
    RemoteTurnStartParams, RemoteTurnStartResult, RequestLedgerEntry, REMOTE_ENGINE_CLIENT,
};

/// How long the signed confirmations read for one unknown device count for the next.
const LEARN_AGAIN: std::time::Duration = std::time::Duration::from_secs(2);

pub(crate) struct RemoteControl {
    pub(crate) host_dir: PathBuf,
    pub(crate) device_id: Mutex<Option<String>>,
    audit_path: PathBuf,
    ledger_path: PathBuf,
    environment_path: Mutex<Option<PathBuf>>,
    pub(in crate::host) settings: Arc<Settings>,
    pub(crate) clients: Arc<Clients>,
    pub(in crate::host) runs: Arc<Runs>,
    pub(in crate::host) terminals: Arc<Terminals>,
    pub(crate) engines: Arc<Engines>,
    pub(crate) project_bridge: Arc<ProjectBridge>,
    pub(crate) providers: Arc<crate::host::runs::provider_probe::ProviderProbeCache>,
    pub(in crate::host) bot_worker: Arc<crate::host::bots::bot_worker::BotWorker>,
    pub(in crate::host) bot_turns: Arc<crate::host::bots::bot_turns::BotTurns>,
    pub(crate) device_trust: Arc<DeviceTrust>,
    pub(in crate::host) card_verifier: Arc<BotCardVerifier>,
    pub(in crate::host) local_db: Arc<LocalJobDb>,
    pub(crate) wakes: Arc<crate::host::runs::wakes::WakeStore>,
    pub(crate) wakes_delivering: crate::host::runs::wakes::WakesDelivering,
    pub(crate) sweeping: OneAtATime,
    pub(crate) delivering_agent_messages: OneAtATime,
    /// When this program started. What was working before then ended with the last one.
    pub(crate) started_at: i64,
    pub(crate) lost_runs_ended: AtomicBool,
    /// Runs begun before the ones of an earlier start were ended, so that they aren't taken for those.
    pub(crate) begun_runs: Mutex<HashSet<String>>,
    pub(crate) threads: Arc<crate::host::threads::Threads>,
    workflows: hosted_workflows::Hosted,
    pub(crate) build: crate::host::build::Build,
    pub(crate) active_jobs: Arc<ActiveJobs>,
    /// The small computers of the Bots whose owner turned them on.
    machines: Arc<crate::host::bots::bot_machine::Machines>,
    /// The key this computer's app signed in with, told by the app itself and forgotten with this process.
    own_sign_in: Mutex<Option<String>>,
    /// The agents each Bot job started.
    pub(crate) helpers: crate::host::bots::bot_helpers::BotHelpers,
    pub(in crate::host) exchanges: Arc<BotExchangeCoordinator>,
    pub(in crate::host) mcp_proxy: Arc<McpProxy>,
    pub(crate) mcp_server: Arc<HostMcpServer>,
    pub(crate) permission_docs: Arc<PermissionDocCache>,
    pub(crate) app_calls: Arc<AppCalls>,
    pub(crate) agent_runs: AgentRuns,
    pub(crate) realtime: Arc<Realtime>,
    pub(in crate::host) vault: Arc<dyn Vault>,
    pub(in crate::host) runtime: tokio::runtime::Handle,
    pub(in crate::host) request_ledger: Mutex<HashMap<String, RequestLedgerEntry>>,
    pub(in crate::host) answered_asks: Mutex<HashSet<(String, String)>>,
    seen_jtis: Mutex<VecDeque<(String, u64)>>,
    /// When the account's signed confirmations were last read for a device this computer didn't know.
    learned: tokio::sync::Mutex<Option<std::time::Instant>>,
    streams: Mutex<HashMap<String, ActiveStream>>,
    paired_budget: Mutex<paired_stream::Budget>,
    queue: queued::Queue,
    memory: memory_refresh::MemoryRefresh,
    /// One Bot's chat is summed up at a time.
    chat_folds: tokio::sync::Mutex<()>,
    shared_workspaces: shared_workspaces::SharedWorkspaces,
    told_abilities: Mutex<Option<Value>>,
    app_requests: app_requests::AppRequests,
    project_starts: tokio::sync::Mutex<()>,
    project_sessions: Mutex<HashMap<String, project_runs::Started>>,
    pub(in crate::host) bridge_routes: Mutex<HashMap<String, u64>>,
    pub(in crate::host) next_virtual_client: AtomicU64,
    audit_lock: Mutex<()>,
    #[cfg(test)]
    pub(in crate::host) binary_override: Mutex<Option<PathBuf>>,
}

const CAPABILITIES_SCHEMA_VERSION: u32 = 1;
const ABILITIES_REFRESH_INTERVAL: Duration = Duration::from_secs(600);

fn normalized_arch() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        other => other,
    }
}

fn command_lock_kind() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos_seatbelt"
    } else if cfg!(target_os = "linux") {
        "linux_landlock"
    } else {
        "none"
    }
}

fn auth_state_label(state: misty_core::protocol::AuthState) -> &'static str {
    match state {
        misty_core::protocol::AuthState::SignedIn => "signed_in",
        misty_core::protocol::AuthState::SignedOut => "signed_out",
        misty_core::protocol::AuthState::Expired => "expired",
        misty_core::protocol::AuthState::Unknown => "unknown",
    }
}

/// What the server keeps about a computer, without paths, accounts or anything else that is private.
fn abilities(
    agents: &[misty_core::protocol::HostProviderStatus],
    desktop_attached: bool,
    mcp_servers: Vec<String>,
) -> Value {
    let known = |state| {
        !matches!(
            state,
            misty_core::protocol::AuthState::SignedOut | misty_core::protocol::AuthState::Expired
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
                "auth_state": auth_state_label(agent.auth_state),
                "version": agent.version.as_deref().unwrap_or("").chars().take(60).collect::<String>(),
            })
        })
        .collect();
    let lock_kind = command_lock_kind();
    let mut supported_ops = vec!["agents", "bots", "terminals", "files"];
    if desktop_attached {
        supported_ops.push("browser");
    }
    json!({
        "schema_version": CAPABILITIES_SCHEMA_VERSION,
        "arch": normalized_arch(),
        "headless": !desktop_attached,
        "clis": clis,
        "mcp_servers": mcp_servers,
        "supported_ops": supported_ops,
        "browser_available": desktop_attached,
        "command_lock": lock_kind,
        "command_lock_support": lock_kind != "none",
        "biometric_step_up": desktop_attached && cfg!(target_os = "macos"),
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
            crate::host::terminal::persist::io::load_json(&ledger_path).unwrap_or_default();
        let account = realtime
            .status()
            .account
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| "default".to_owned());
        let device_trust = DeviceTrust::open(dir, &account, Arc::clone(&vault));
        let card_verifier = BotCardVerifier::new(dir, &account, Arc::clone(&device_trust));
        let local_db = LocalJobDb::open(dir, &account);
        let wakes = crate::host::runs::wakes::WakeStore::open(dir, &account);
        let exchanges = Arc::new(BotExchangeCoordinator::with_store(Arc::clone(&wakes)));
        let mcp_server = HostMcpServer::new(
            Arc::clone(&device_trust),
            Arc::clone(&card_verifier),
            Arc::clone(&local_db),
            Arc::clone(&exchanges),
        );
        mcp_proxy.attach_host_server(Arc::clone(&mcp_server));
        let bot_worker = crate::host::bots::bot_worker::BotWorker::new(dir);

        let threads =
            crate::host::threads::Threads::new(Arc::clone(&engines), &clients, runtime.clone());
        let control = Arc::new(Self {
            host_dir: dir.to_path_buf(),
            device_id: Mutex::new(None),
            audit_path,
            ledger_path,
            environment_path: Mutex::new(crate::host::environment::environment_toml_path()),
            settings,
            clients,
            runs,
            terminals,
            engines,
            project_bridge,
            providers: Arc::new(crate::host::runs::provider_probe::ProviderProbeCache::default()),
            bot_worker,
            bot_turns: crate::host::bots::bot_turns::BotTurns::new(dir, realtime.clone()),
            device_trust,
            card_verifier,
            local_db,
            wakes,
            wakes_delivering: crate::host::runs::wakes::WakesDelivering::default(),
            sweeping: OneAtATime::default(),
            delivering_agent_messages: OneAtATime::default(),
            started_at: i64::try_from(now_secs()).unwrap_or(i64::MAX),
            lost_runs_ended: AtomicBool::new(false),
            begun_runs: Mutex::default(),
            threads,
            workflows: hosted_workflows::Hosted::default(),
            build: crate::host::build::Build::new(dir),
            active_jobs: Arc::new(ActiveJobs::default()),
            machines: crate::host::bots::bot_machine::Machines::new(
                crate::host::bots::bot_machine::machines_folder(dir),
                runtime.clone(),
            ),
            own_sign_in: Mutex::new(None),
            helpers: crate::host::bots::bot_helpers::BotHelpers::default(),
            exchanges,
            mcp_proxy,
            mcp_server,
            permission_docs: Arc::new(PermissionDocCache::default()),
            app_calls: Arc::new(AppCalls::default()),
            agent_runs: AgentRuns::default(),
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
            chat_folds: tokio::sync::Mutex::new(()),
            shared_workspaces: shared_workspaces::SharedWorkspaces::default(),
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
        {
            let weak_ctrl = Arc::downgrade(&control);
            control.exchanges.attach_enqueue_hook(Arc::new(move |link| {
                if let Some(ctrl) = weak_ctrl.upgrade() {
                    let rt = ctrl.runtime.clone();
                    rt.spawn(async move {
                        if let Err(why) = ctrl.enqueue_signed_bot_delegate(&link).await {
                            tracing::warn!(
                                exchange_id = %link.exchange_id,
                                %why,
                                "failed to enqueue signed bot.delegate; will retry on reconnect"
                            );
                        }
                    });
                }
            }));
        }
        control.spawn_wake_poller();
        control.spawn_agent_messages_poller();
        control.keep_memory_fresh();
        control.keep_shared_workspaces();
        control.keep_run_passes();
        control.tidy_up_daily();
        control.keep_workflows();
        control.keep_build();
        control.run_threads();
        control
    }

    /// Stops every Bot on this computer at once, also without the server: their jobs, the agents they started, what waits
    /// to wake them and what they asked each other for. Ordinary chats go on.
    pub(crate) async fn stop_all_bots(self: &Arc<Self>) -> Result<Value, String> {
        // Everything stops also when that can't be written down. No Bot starts again before the program ends either way.
        let epoch = self
            .device_trust
            .bump_stop_all_bots_epoch()
            .map_err(|e| e.to_string());
        if let Err(why) = self.wakes.stop_all_bots_waiting("stop_all_bots") {
            tracing::warn!(%why, "what waits to wake Bots couldn't be stopped");
        }
        let canceled = self.exchanges.cancel_all();
        let jobs = self.active_jobs.all_sessions();
        let helpers = self.helpers.runs_of_bots();
        let revoked_mcp = self.mcp_server.revoke_all_bot_runs().len();
        let revoked_api = self.runs.revoke_all_bot_tokens();
        for run_id in &helpers {
            self.halt_helper(run_id);
        }
        // Their commands end with their computers. Nobody waits for that: a computer takes a moment to stop.
        let machines = Arc::clone(&self.machines);
        self.runtime.spawn(async move { machines.stop_all().await });
        let mut stopped = Vec::new();
        let mut sessions: Vec<String> = Vec::new();
        for (job_id, session) in jobs {
            self.active_jobs.remove(&job_id);
            stopped.push(job_id);
            if !sessions.contains(&session) {
                sessions.push(session);
            }
        }
        let by = self.owner_actor_id("stop-all-bots");
        let stopped_jobs = stopped.len();
        let stopped_sessions = self.engines.force_stop_sessions(&sessions, &by).await;
        let canceled_count = canceled.len();
        let this = self.clone();
        self.runtime.spawn(async move {
            for run_id in stopped.iter().chain(&helpers) {
                this.stop_run_on_server(run_id, false).await;
            }
            this.cancel_exchanges(canceled.into_iter().map(|child| child.exchange_id))
                .await;
        });
        Ok(json!({
            "stopped": true,
            "stop_all_bots_epoch": epoch?,
            "stopped_jobs": stopped_jobs,
            "stopped_sessions": stopped_sessions,
            "canceled_exchanges": canceled_count,
            "revoked_mcp_tokens": revoked_mcp,
            "revoked_api_tokens": revoked_api,
        }))
    }

    /// Clears old rows and forgotten sessions once a day, so nothing grows for as long as the program runs.
    fn tidy_up_daily(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        self.runtime.spawn(async move {
            let mut every = tokio::time::interval(std::time::Duration::from_secs(24 * 60 * 60));
            every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                every.tick().await;
                tokio::task::spawn_blocking(misty_core::files::sandbox::end_left_behind);
                let Some(this) = weak.upgrade() else { break };
                this.prune_audit();
                this.mcp_server.tidy();
                this.helpers
                    .tidy(now_ms().saturating_sub(24 * 60 * 60 * 1000));
                this.forget_deleted_computers().await;
                let now = i64::try_from(now_secs()).unwrap_or(i64::MAX);
                if let Err(why) = this.wakes.tidy(now) {
                    tracing::warn!(%why, "old wake events couldn't be cleared");
                }
            }
        });
    }

    /// Called on wake/reconnect to mark active jobs for lease re-verification and refresh cached permission documents.
    pub(crate) fn on_reconnected(&self) {
        self.active_jobs.mark_all_need_lease_reverify();
        self.permission_docs.invalidate_own(None);
    }

    pub(crate) fn host_dir(&self) -> &Path {
        &self.host_dir
    }

    pub(crate) fn active_jobs(&self) -> &Arc<ActiveJobs> {
        &self.active_jobs
    }

    pub(crate) fn machines(&self) -> &Arc<crate::host::bots::bot_machine::Machines> {
        &self.machines
    }

    pub(crate) fn permission_docs(&self) -> &Arc<PermissionDocCache> {
        &self.permission_docs
    }

    pub(crate) fn app_calls(&self) -> &Arc<AppCalls> {
        &self.app_calls
    }

    pub(crate) fn account_id(&self) -> String {
        self.realtime
            .status()
            .account
            .filter(|a| !a.is_empty())
            .unwrap_or_default()
    }

    /// Owner-qualified actor identity so any confirmed device of the same owner can stop/steer.
    pub(crate) fn owner_actor_id(&self, device_id: &str) -> String {
        let owner = self
            .realtime
            .status()
            .account
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| "owner".to_owned());
        crate::engine::approvals::owner_scoped_sender(&owner, device_id)
    }

    pub(crate) fn send_bot_turns(&self) {
        let device = lock(&self.device_id).clone().unwrap_or_default();
        self.runtime.spawn(self.bot_turns.clone().send_kept(device));
    }

    pub(crate) fn hear_session(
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

    pub(crate) fn rebind_account_from_realtime(&self) {
        if let Some(account) = self.realtime.status().account.filter(|a| !a.is_empty()) {
            self.device_trust.rebind_account(&account);
            self.local_db.rebind_account(&account);
            self.wakes.rebind_account(&account);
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
        let documents = Arc::clone(&self.permission_docs);
        self.runtime.spawn(async move {
            reconcile_account_trust(&realtime, &device_trust, &local_db, &vault, device_id).await;
            // The rules of the person's own pages count by who signed them.
            documents.invalidate_own(None);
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

    /// Whether this computer knows the device by this key.
    pub(in crate::host) async fn learn_device(
        &self,
        device_id: &str,
        jkt: &str,
    ) -> Result<(), crate::host::remote::device_trust::TrustError> {
        self.learn(|| self.verify_request_key(device_id, jkt)).await
    }

    /// Learns the device that signed something, such as a Bot's card, before what it signed is looked at.
    pub(in crate::host) async fn learn_signer(&self, device_id: &str) {
        let known = || self.device_trust.user_present_key_of(device_id).map(drop);
        if let Err(why) = self.learn(known).await {
            tracing::debug!(device = %device_id, %why, "what this device signed doesn't count here");
        }
    }

    /// One confirmed on another device since this computer connected is known by what that device signed, so the signed
    /// notes are read again before it is refused.
    async fn learn(
        &self,
        known: impl Fn() -> Result<(), crate::host::remote::device_trust::TrustError>,
    ) -> Result<(), crate::host::remote::device_trust::TrustError> {
        use crate::host::remote::device_trust::TrustError;
        let mut learned = self.learned.lock().await;
        let now = known();
        let new = matches!(
            now,
            Err(TrustError::UnknownDevice(_) | TrustError::KeyMismatch(_))
        );
        if !new || learned.is_some_and(|at| at.elapsed() < LEARN_AGAIN) {
            return now;
        }
        self.sync_account_trust_now().await;
        *learned = Some(std::time::Instant::now());
        known()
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
        self.tell_abilities_with_refresh(false);
    }

    pub(crate) fn tell_abilities_with_refresh(self: &Arc<Self>, refresh: bool) {
        let this = self.clone();
        std::thread::spawn(move || {
            let agents = this.providers.probe(&computer_name(), refresh);
            let desktop_attached = this.clients.apps() > 0;
            let mcp_servers =
                crate::host::bots::bot_extensions::configured_mcp_server_names(&this.account_id());
            this.tell_if_new(abilities(&agents, desktop_attached, mcp_servers));
        });
    }

    /// Slow background refresh so newly installed or signed-in CLIs show up without restarting the daemon.
    pub(crate) fn start_abilities_refresh_loop(self: &Arc<Self>) {
        let this = Arc::downgrade(self);
        self.runtime.spawn(async move {
            let mut ticker = tokio::time::interval(ABILITIES_REFRESH_INTERVAL);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            ticker.tick().await;
            loop {
                ticker.tick().await;
                let Some(remote) = this.upgrade() else {
                    break;
                };
                if remote.realtime.status().connected {
                    remote.tell_abilities_with_refresh(true);
                }
            }
        });
    }

    fn tell_if_new(&self, abilities: Value) {
        let mut told = lock(&self.told_abilities);
        if told.as_ref() == Some(&abilities) {
            return;
        }
        *told = Some(abilities.clone());
        drop(told);
        let mut payload = abilities;
        if let Some(obj) = payload.as_object_mut() {
            obj.insert(
                "updated_at_ms".to_owned(),
                json!(misty_core::clock::now_ms()),
            );
        }
        let mut hello = self.hello();
        hello["capabilities"] = payload;
        self.realtime.send_raw(hello.to_string());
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
        self.rebind_account_from_realtime();
        let own = lock(&self.device_id)
            .clone()
            .unwrap_or_else(|| "local".to_owned());
        self.device_trust
            .trust_confirmed_device(device_id, user_present_jkt, background_jkt, own)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::PermissionDenied, err))
    }

    /// The app on this computer says which keys it signs with, and hands over the background one. Only what they
    /// signed counts as signed here.
    pub(crate) fn know_own_keys(
        self: &Arc<Self>,
        device_id: &str,
        user_present_jkt: &str,
        background_key: &str,
    ) -> Result<(), String> {
        let background = sealed_key(background_key)
            .filter(|_| !device_id.trim().is_empty() && !user_present_jkt.trim().is_empty())
            .ok_or("This computer's keys are missing.")?;
        self.rebind_account_from_realtime();
        self.device_trust
            .pin_self(device_id, user_present_jkt, background.thumbprint())
            .map_err(|error| error.to_string())?;
        if let Some(account) = self.realtime.status().account.filter(|a| !a.is_empty()) {
            self.vault.store(
                AGENT_CONTROL_KEY_SERVICE,
                &background_slot(&account, device_id),
                background_key,
            )?;
        }
        self.sync_account_trust();
        // What Bots asked each other waits for this key.
        self.sweep_wakes(false);
        Ok(())
    }

    /// The app on this computer says which key it signed in with. It has to give its own keys first.
    pub(crate) fn know_own_sign_in(
        self: &Arc<Self>,
        device_id: &str,
        jkt: &str,
    ) -> Result<(), String> {
        if jkt.trim().is_empty() || !self.device_trust.is_self(device_id) {
            return Err("This computer's keys aren't known yet.".to_owned());
        }
        *lock(&self.own_sign_in) = Some(jkt.to_owned());
        self.read_queue();
        Ok(())
    }

    /// Whether `device_id` signed a request with a key it is known by. The app here signs what it asks this same
    /// computer with its sign-in key. That key counts for nothing else: not for a Bot's card, not for an approval.
    pub(in crate::host) fn verify_request_key(
        &self,
        device_id: &str,
        jkt: &str,
    ) -> Result<(), crate::host::remote::device_trust::TrustError> {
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
                return;
            }
            Some("host.memory") => {
                self.look_at_memory();
                return;
            }
            Some("event") => {
                let event = &frame["event"];
                match event["type"].as_str() {
                    Some("shared_workspace") => self.heard_shared_workspace(event),
                    Some("runs") => {
                        let entity_id = event["entity_id"].as_str().unwrap_or("").to_owned();
                        let this = self.clone();
                        self.runtime.spawn(async move {
                            this.heard_run_changed(&entity_id).await;
                        });
                    }
                    Some("agent_messages") => {
                        self.look_for_agent_messages();
                    }
                    Some("bot_question") => {
                        let question_id = event["entity_id"].as_str().unwrap_or("").to_owned();
                        let this = self.clone();
                        self.runtime.spawn(async move {
                            if let Err(why) = this.handle_late_question_answer(&question_id).await {
                                tracing::warn!(%question_id, %why, "an answer couldn't be used");
                            }
                        });
                    }
                    Some("shared_build_chat" | "shared_build_chat_work") => {
                        self.heard_shared_chat(event["entity_id"].as_str().unwrap_or(""));
                    }
                    Some("permissions") => {
                        // One of the owner's own. Without a page it may be any of them.
                        let page = event["entity_id"].as_str().filter(|page| !page.is_empty());
                        self.permission_docs.invalidate_own(page);
                    }
                    // What another device signs counts from the moment one of the owner's devices confirms it, and no
                    // longer than until one removes it. The signed notes say so, never this event.
                    Some(
                        "security.device_confirmed"
                        | "security.device_revoked"
                        | "security.recovery_completed",
                    ) => self.sync_account_trust(),
                    _ => {}
                }
                return;
            }
            // Someone a chat is shared with, never a device of the owner's. It can ask for one thing only.
            Some("host.shared_chat") => {
                let request_id = frame["request_id"].as_str().unwrap_or("").to_owned();
                if request_id.is_empty() || frame["op"] != "preview" {
                    return;
                }
                let (this, args) = (self.clone(), frame["args"].clone());
                self.runtime.spawn(async move {
                    match this.shared_preview(&args).await {
                        Ok(answer) => this.reply_ok(&request_id, answer),
                        Err((code, why)) => this.reply_error(&request_id, code, &why),
                    }
                });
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
        let proof_req = misty_core::auth::HostRequest {
            request_id: &request.request_id,
            target_device_id: &target_device,
            op: &request.op,
            args: &args_bytes,
            issued_at: now_secs(),
        };
        let verified = match misty_core::auth::verify_host_proof(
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
        err: &crate::host::remote::device_trust::TrustError,
    ) {
        let code = match err {
            crate::host::remote::device_trust::TrustError::RevokedDevice(_) => "device_revoked",
            crate::host::remote::device_trust::TrustError::UnknownDevice(_) => "device_unconfirmed",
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
            if now.saturating_sub(*at) > misty_core::auth::HOST_PROOF_MAX_AGE_SECS * 2 {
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

    pub(crate) fn providers(&self) -> Arc<crate::host::runs::provider_probe::ProviderProbeCache> {
        self.providers.clone()
    }

    pub(crate) fn own_device_id(&self) -> String {
        lock(&self.device_id).clone().unwrap_or_default()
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

    pub(in crate::host) fn save_ledger_locked(
        &self,
        entries: &HashMap<String, RequestLedgerEntry>,
    ) {
        let stored = StoredLedger {
            entries: entries.clone(),
        };
        let _ = crate::host::terminal::persist::io::save_json_to_path(&self.ledger_path, &stored);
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

    pub(in crate::host) fn authorized_roots(&self) -> Vec<PathBuf> {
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
                if let Ok(parsed) = crate::host::environment::parse_environment_toml(&raw) {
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

    pub(in crate::host) fn authorized_path(
        &self,
        raw: &str,
    ) -> Result<PathBuf, (&'static str, String)> {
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

    pub(in crate::host) fn reply_small(&self, request_id: &str, result: Value) {
        let frame = json!({
            "type": "host.answer",
            "request_id": request_id,
            "ok": true,
            "result": result,
        });
        self.send_back(request_id, None, true, &frame);
    }

    pub(in crate::host) fn reply_ok_stream(
        &self,
        request_id: &str,
        result: Value,
        stream_id: &str,
    ) {
        let frame = json!({
            "type": "host.answer",
            "request_id": request_id,
            "ok": true,
            "result": result,
            "stream_id": stream_id,
        });
        self.send_back(request_id, Some(stream_id), true, &frame);
    }

    pub(in crate::host) fn reply_error(&self, request_id: &str, code: &str, message: &str) {
        let frame = json!({
            "type": "host.answer",
            "request_id": request_id,
            "ok": false,
            "error": { "code": code, "message": message },
        });
        self.send_back(request_id, None, true, &frame);
    }

    pub(in crate::host) fn emit_stream(&self, stream_id: &str, seq: u64, data: Value) {
        let frame = json!({
            "type": "host.stream",
            "stream_id": stream_id,
            "seq": seq,
            "data": data,
        });
        self.send_back(stream_id, None, false, &frame);
    }

    pub(in crate::host) fn emit_stream_close(&self, stream_id: &str) {
        let frame = json!({
            "type": "host.stream_close",
            "stream_id": stream_id,
        });
        self.send_back(stream_id, None, true, &frame);
    }

    pub(in crate::host) fn record_audit(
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

/// Where this computer keeps the key its programs sign with when nobody is there.
pub(crate) fn background_slot(account: &str, device_id: &str) -> String {
    format!("agent-control/{account}:{device_id}:background")
}

fn sealed_key(encoded: &str) -> Option<misty_core::auth::ProofKey> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(encoded.trim())
        .ok()?;
    misty_core::auth::ProofKey::from_secret(&bytes).ok()
}

pub(crate) fn load_sealed_key(
    vault: &Arc<dyn Vault>,
    service: &str,
    slot: &str,
) -> Option<misty_core::auth::ProofKey> {
    sealed_key(&vault.load(service, slot).ok().flatten()?)
}

/// B5: Rebinds trust state to the authenticated account, pins this computer's own confirmed
/// keys from `/me/devices` ONLY after matching against locally sealed keys, and reconciles
/// peer confirmations & revocations strictly via verified signed notes (never blind TOFU!).
pub(in crate::host) async fn reconcile_account_trust(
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

    let jkt_of = |slot: &str| {
        load_sealed_key(vault, AGENT_CONTROL_KEY_SERVICE, slot)
            .map(|key| key.thumbprint().to_owned())
    };
    let local_up_jkt = jkt_of(&format!(
        "agent-control/{account}:{own_device_id}:user_present"
    ));
    let local_bg_jkt = jkt_of(&background_slot(&account, &own_device_id));

    // 1. Fetch `/me/devices`, locate this confirmed device, verify against locally sealed keys,
    //    and pin self via `DeviceTrust::pin_self`.
    let mut inline_confirmations: Vec<crate::host::remote::device_trust::DeviceConfirmNote> =
        Vec::new();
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
                        // The server names this computer and its keys here, so only a key that was sealed on this
                        // computer proves anything. Otherwise the app says its keys itself.
                        let local_matches = local_up_jkt.as_deref() == Some(up_jkt)
                            && local_bg_jkt
                                .as_ref()
                                .is_none_or(|lb| bg_jkt.is_empty() || bg_jkt == lb);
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
                        inline_confirmations.push(
                            crate::host::remote::device_trust::DeviceConfirmNote {
                                confirmation_id: dev["confirmation_id"]
                                    .as_str()
                                    .unwrap_or("")
                                    .to_owned(),
                                target_device_id: id.to_owned(),
                                user_present_jkt: up_jkt.to_owned(),
                                background_jkt: bg_jkt.to_owned(),
                                confirmed_by_device_id: confirmed_by.to_owned(),
                                signed_note: signed_note.to_owned(),
                            },
                        );
                    }
                }
            }
        }
        Err(err) => {
            tracing::debug!(error = ?err, "could not fetch /me/devices during trust sync");
        }
    }

    // 2. Fetch `/me/devices/revocations` and apply any immediately verifiable revocations.
    let mut revocations: Vec<crate::host::remote::device_trust::DeviceRevokeNote> = Vec::new();
    if let Ok(rev_val) = realtime.get("/me/devices/revocations").await {
        if let Some(arr) = rev_val["revocations"].as_array() {
            for item in arr {
                if let Ok(note) = serde_json::from_value::<
                    crate::host::remote::device_trust::DeviceRevokeNote,
                >(item.clone())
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
                if let Ok(note) = serde_json::from_value::<
                    crate::host::remote::device_trust::DeviceConfirmNote,
                >(item.clone())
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
pub(crate) mod tests;
