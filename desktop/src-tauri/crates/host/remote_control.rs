use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use protocol::{HostEvent, RemoteAuditEntry, Reply};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::clients::Clients;
use crate::engines::Engines;
use crate::project_bridge::{parse_lsp_language, ProjectBridge};
use crate::realtime::Realtime;
use crate::runs::Runs;
use crate::settings::Settings;
use crate::terminals::{OpenRequest as TerminalOpenRequest, Terminals};

#[path = "app_requests.rs"]
mod app_requests;
#[path = "paired_stream.rs"]
mod paired_stream;
#[path = "paired_terminal.rs"]
mod paired_terminal;
#[path = "pieces.rs"]
mod pieces;
#[path = "queued.rs"]
mod queued;

const TRUSTED_FILE: &str = "trusted_devices.json";
const AUDIT_FILE: &str = "remote_control_audit.jsonl";
const LEDGER_FILE: &str = "remote_turn_ledger.json";
const MAX_LEDGER_ENTRIES: usize = 512;
const REMOTE_ENGINE_CLIENT: u64 = 0;
const MEMORY_WAIT: std::time::Duration = std::time::Duration::from_secs(5);
const SCHEDULE_RETRY: std::time::Duration = std::time::Duration::from_secs(30);
const AUDIT_KEEP_MS: u64 = 90 * 24 * 60 * 60 * 1000;
const MAX_SEEN_JTIS: usize = 512;
const MAX_READ_BYTES: usize = 256 * 1024;
const MAX_LIST_ENTRIES: usize = 500;
const MAX_DIFF_BYTES: usize = 128 * 1024;
const VIRTUAL_CLIENT_BASE: u64 = 1 << 62;

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(crate::computer::host_name)
        .unwrap_or_else(|| {
            if cfg!(target_os = "macos") {
                "Mac".to_owned()
            } else if cfg!(target_os = "linux") {
                "Linux".to_owned()
            } else {
                "Windows PC".to_owned()
            }
        })
}

fn host_platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "windows"
    }
}

/// A file as a Bot's thread names it. Only this computer has the file itself.
fn shown_file(path: &Path) -> Value {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // The number in front keeps files with the same name apart in their folder.
    let name = name.split_once('-').map_or(&*name, |(_, name)| name);
    json!({
        "name": name,
        "mime": mime_of(name),
        "size": std::fs::metadata(path).map_or(0, |file| file.len()),
    })
}

fn mime_of(name: &str) -> &'static str {
    match name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "pdf" => "application/pdf",
        "txt" | "md" | "log" | "csv" => "text/plain",
        _ => "application/octet-stream",
    }
}

/// Follows one turn to its end: how it ended, what the agent last said and why it failed.
async fn turn_end(
    run_id: &str,
    events: &mut tokio::sync::mpsc::UnboundedReceiver<HostEvent>,
) -> (&'static str, String, Option<String>) {
    use engine::items::ItemBody;
    use engine::output::{EngineOutput, TerminalOutcome};
    let mut reply = String::new();
    while let Some(event) = events.recv().await {
        let HostEvent::EngineOutput { output, .. } = event else {
            break;
        };
        match serde_json::from_str::<EngineOutput>(&output) {
            Ok(EngineOutput::ItemUpserted(item)) if item.turn_id.as_str() == run_id => {
                if let ItemBody::AssistantMessage { text, .. } = &item.body {
                    reply.clone_from(text);
                }
            }
            Ok(EngineOutput::Terminal(end)) if end.turn_id.as_str() == run_id => {
                return match end.outcome {
                    TerminalOutcome::Completed => ("completed", reply, None),
                    TerminalOutcome::Interrupted | TerminalOutcome::Cancelled => {
                        ("canceled", reply, None)
                    }
                    TerminalOutcome::Failed { failure } => ("failed", reply, Some(failure.message)),
                };
            }
            _ => {}
        }
    }
    (
        "failed",
        reply,
        Some("The agent closed before it finished.".to_owned()),
    )
}

pub(crate) fn random_id(prefix: &str) -> String {
    let mut bytes = [0_u8; 16];
    let _ = getrandom::fill(&mut bytes);
    let mut out = String::with_capacity(prefix.len() + 32);
    out.push_str(prefix);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

#[derive(Deserialize)]
struct IncomingRequest {
    request_id: String,
    from_device_id: String,
    #[serde(default)]
    from_jkt: String,
    op: String,
    #[serde(default)]
    args: Value,
    #[serde(default)]
    proof: String,
    #[serde(default)]
    two_factor_verified: bool,
}

fn requires_two_factor(op: &str) -> bool {
    if app_requests::is_app_op(op) {
        return true;
    }
    matches!(
        op,
        "terminal.list"
            | "terminal.open"
            | "terminal.attach"
            | "terminal.input"
            | "terminal.resize"
            | "terminal.close"
            | "folder.list"
            | "folder.read"
            | "changes.get"
            | "turn.steer"
            | "environment.apply"
            | "remote.turn.start"
            | "remote.turn.answer"
            | "bot.delegation.dispatch"
            | "bot.delegation.event"
            | "bot.delegation.answer"
            | "bot.delegation.cancel"
            | "bot.schedule.upsert"
            | "bot.schedule.set_enabled"
            | "bot.schedule.delete"
            | "bot.schedule.run"
            | "bot.folder.set"
            | "project.call"
            | "project.call.chunk"
            | "project.lsp.status"
            | "project.lsp.start"
            | "project.lsp.send"
            | "project.lsp.send.chunk"
            | "project.lsp.poll"
            | "project.lsp.stop"
            | "project.lsp.install"
    )
}

#[derive(Default, Serialize, Deserialize)]
struct TrustedDevices {
    keys: HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RequestLedgerEntry {
    pub request_id: String,
    pub session: String,
    pub run_id: String,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Value>,
    pub created_at_ms: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct StoredLedger {
    entries: HashMap<String, RequestLedgerEntry>,
}

pub(crate) struct RemoteTurnStartParams {
    pub session: String,
    pub run_id: String,
    pub request_id: String,
    pub client_message_id: String,
    pub provider: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub location: Option<String>,
    pub instructions: Option<String>,
    pub approval_policy: Option<String>,
    pub prompt: String,
    pub attachments: Vec<engine::items::Attachment>,
    /// Other files that go with the prompt. The agent reads them with its own tools.
    pub files: Vec<PathBuf>,
    pub sender: String,
    pub owner_client: u64,
    pub host_label: String,
}

pub(crate) enum RemoteTurnStartResult {
    Replayed(RequestLedgerEntry),
    Dispatched {
        session: String,
        run_id: String,
        request_id: String,
        fut: futures_util::future::BoxFuture<'static, Result<Reply, protocol::HostError>>,
    },
}

pub(crate) fn normalize_and_cap_approval_policy(
    requested: Option<&str>,
    max_policy: &str,
) -> Result<engine::modes::MistyMode, String> {
    let raw = requested
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("supervised");
    let snake = match raw.to_ascii_lowercase().as_str() {
        "plan" => "plan",
        "supervised" => "supervised",
        "accept_edits" | "accept-edits" => "accept_edits",
        "auto" => "auto",
        "full_access" | "full-access" => "full_access",
        other => {
            return Err(format!(
                "Invalid approval_policy `{other}`; expected plan, supervised, accept_edits, auto, or full_access."
            ));
        }
    };
    let req_rank = crate::environment::approval_policy_rank(snake).unwrap_or(1);
    let max_snake = match max_policy.trim().to_ascii_lowercase().as_str() {
        "plan" => "plan",
        "supervised" => "supervised",
        "accept_edits" | "accept-edits" => "accept_edits",
        "auto" => "auto",
        "full_access" | "full-access" => "full_access",
        _ => "supervised",
    };
    let max_rank = crate::environment::approval_policy_rank(max_snake).unwrap_or(1);
    let effective_snake = if req_rank > max_rank {
        max_snake
    } else {
        snake
    };
    let kebab = match effective_snake {
        "plan" => "plan",
        "supervised" => "supervised",
        "accept_edits" => "accept-edits",
        "auto" => "auto",
        "full_access" => "full-access",
        _ => "supervised",
    };
    engine::modes::MistyMode::from_id(kebab)
        .ok_or_else(|| format!("Unsupported approval policy `{effective_snake}`."))
}

pub(crate) fn normalize_request_answer(
    raw: &Value,
) -> Result<engine::adapter::RequestAnswer, String> {
    if let Value::String(text) = raw {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("Answer cannot be empty.".into());
        }
        if trimmed.starts_with('{') {
            let parsed: Value = serde_json::from_str(trimmed)
                .map_err(|err| format!("Invalid answer JSON: {err}"))?;
            return normalize_request_answer(&parsed);
        }
        let decision = match trimmed {
            "allow_once" => engine::approvals::ApprovalDecision::AllowOnce,
            "allow_thread" => engine::approvals::ApprovalDecision::AllowThread,
            "allow_always" => engine::approvals::ApprovalDecision::AllowAlways,
            "deny" => engine::approvals::ApprovalDecision::Deny,
            "cancel" => engine::approvals::ApprovalDecision::Cancel,
            other => {
                return Err(format!(
                    "Invalid answer `{other}`; expected canonical RequestAnswer or approval decision."
                ));
            }
        };
        return Ok(engine::adapter::RequestAnswer::Approval(decision));
    }
    if let Ok(answer) = serde_json::from_value::<engine::adapter::RequestAnswer>(raw.clone()) {
        return Ok(answer);
    }
    if let Ok(decision) = serde_json::from_value::<engine::approvals::ApprovalDecision>(raw.clone())
    {
        return Ok(engine::adapter::RequestAnswer::Approval(decision));
    }
    if let Ok(plan) = serde_json::from_value::<engine::adapter::PlanDecision>(raw.clone()) {
        return Ok(engine::adapter::RequestAnswer::Plan(plan));
    }
    Err("Invalid RequestAnswer payload.".into())
}

pub(crate) fn extract_outcome(raw: &str) -> (Value, String) {
    let parsed = serde_json::from_str::<Value>(raw).unwrap_or(Value::Null);
    if let Some(outcome) = parsed.get("outcome").and_then(Value::as_str) {
        (Value::String(outcome.to_owned()), outcome.to_owned())
    } else if !parsed.is_null() {
        let text = parsed.to_string();
        (parsed, text)
    } else {
        (Value::String("started".to_owned()), "started".to_owned())
    }
}

enum StreamKind {
    Terminal {
        terminal_id: String,
    },
    HostEvents,
    /// One answer too large for a single frame.
    Reply,
}

struct ActiveStream {
    virtual_client: u64,
    kind: StreamKind,
}

enum DispatchOutcome {
    Now(Value),
    Stream {
        result: Value,
        stream_id: String,
        flush: Box<dyn FnOnce() + Send>,
    },
    Async,
}

fn terminal_payload(event: HostEvent) -> Option<(Value, bool)> {
    Some(match event {
        HostEvent::TerminalSnapshot { id, seq, ansi } => (
            json!({
                "event": "snapshot",
                "id": id,
                "terminal_seq": seq,
                "data": base64::engine::general_purpose::STANDARD.encode(ansi),
            }),
            false,
        ),
        HostEvent::TerminalOutput { id, seq, bytes } => (
            json!({
                "event": "output",
                "id": id,
                "terminal_seq": seq,
                "data": base64::engine::general_purpose::STANDARD.encode(bytes),
            }),
            false,
        ),
        HostEvent::TerminalState {
            id,
            agent,
            state,
            title,
            cwd,
            custom_label,
            resume_command,
        } => (
            json!({
                "event": "state",
                "id": id,
                "agent": agent,
                "state": format!("{state:?}").to_lowercase(),
                "title": title,
                "custom_label": custom_label,
                "resume_command": resume_command,
                "cwd": cwd.map(|p| p.to_string_lossy().into_owned()),
            }),
            false,
        ),
        HostEvent::TerminalClosed { id, code } => (
            json!({
                "event": "closed",
                "id": id,
                "code": code,
            }),
            true,
        ),
        _ => return None,
    })
}

struct BufferedStreamState {
    ready: bool,
    closed: bool,
    buffered: Vec<Value>,
}

pub(crate) struct RemoteControl {
    device_id: Mutex<Option<String>>,
    trusted_path: PathBuf,
    audit_path: PathBuf,
    ledger_path: PathBuf,
    environment_path: Mutex<Option<PathBuf>>,
    settings: Arc<Settings>,
    clients: Arc<Clients>,
    runs: Arc<Runs>,
    terminals: Arc<Terminals>,
    engines: Arc<Engines>,
    project_bridge: Arc<ProjectBridge>,
    providers: Arc<crate::provider_probe::ProviderProbeCache>,
    bot_worker: Arc<crate::bot_worker::BotWorker>,
    bot_turns: Arc<crate::bot_turns::BotTurns>,
    realtime: Arc<Realtime>,
    runtime: tokio::runtime::Handle,
    trusted: Mutex<HashMap<String, String>>,
    request_ledger: Mutex<HashMap<String, RequestLedgerEntry>>,
    answered_asks: Mutex<HashSet<(String, String)>>,
    seen_jtis: Mutex<VecDeque<(String, u64)>>,
    streams: Mutex<HashMap<String, ActiveStream>>,
    paired_budget: Mutex<paired_stream::Budget>,
    queue: queued::Queue,
    app_requests: app_requests::AppRequests,
    next_virtual_client: AtomicU64,
    audit_lock: Mutex<()>,
    #[cfg(test)]
    binary_override: Mutex<Option<PathBuf>>,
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
        runtime: tokio::runtime::Handle,
    ) -> Arc<Self> {
        let trusted_path = dir.join(TRUSTED_FILE);
        let audit_path = dir.join(AUDIT_FILE);
        let ledger_path = dir.join(LEDGER_FILE);
        let stored: TrustedDevices =
            crate::terminal::persist::io::load_json(&trusted_path).unwrap_or_default();
        let stored_ledger: StoredLedger =
            crate::terminal::persist::io::load_json(&ledger_path).unwrap_or_default();
        let bot_worker = crate::bot_worker::BotWorker::new(dir);
        let control = Arc::new(Self {
            device_id: Mutex::new(None),
            trusted_path,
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
            realtime,
            runtime,
            trusted: Mutex::new(stored.keys),
            request_ledger: Mutex::new(stored_ledger.entries),
            answered_asks: Mutex::new(HashSet::new()),
            seen_jtis: Mutex::new(VecDeque::new()),
            streams: Mutex::new(HashMap::new()),
            paired_budget: Mutex::default(),
            queue: queued::Queue::new(dir),
            app_requests: app_requests::AppRequests::default(),
            next_virtual_client: AtomicU64::new(VIRTUAL_CLIENT_BASE),
            audit_lock: Mutex::new(()),
            #[cfg(test)]
            binary_override: Mutex::new(None),
        });
        control.prune_audit();
        control.spawn_bot_scheduler();
        control
    }

    fn spawn_bot_scheduler(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        self.runtime.spawn(async move {
            // The first tick catches up with what came due while the host was off.
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                let Some(this) = weak.upgrade() else {
                    break;
                };
                for due in this.bot_worker.take_due_runs(crate::bot_worker::now_ms()) {
                    this.run_scheduled(due);
                }
            }
        });
    }

    /// Starts a schedule's agent and records how its turn ended, with or without
    /// Misty open anywhere.
    fn run_scheduled(self: &Arc<Self>, due: crate::bot_worker::DueRun) {
        let this = self.clone();
        self.runtime.spawn(async move {
            let occurrence = due.run.occurrence_id.clone();
            let (outcome, reply, error) = this.scheduled_turn(due).await;
            this.bot_worker
                .finish_scheduled_run(&occurrence, outcome, reply, error);
            // Tells an open Bot thread to fetch what the run did.
            this.clients.broadcast_sinks(this.runs.counts());
        });
    }

    async fn scheduled_turn(
        self: &Arc<Self>,
        due: crate::bot_worker::DueRun,
    ) -> (&'static str, String, Option<String>) {
        let session = due.setup.session_id.clone();
        let (sink, mut hears) = self.hear_session(&session);
        let mut left = due.retry_limit;
        let started = loop {
            match self.begin_scheduled(&due).await {
                Err(_) if left > 0 => {
                    left -= 1;
                    tokio::time::sleep(SCHEDULE_RETRY).await;
                }
                other => break other,
            }
        };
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
                attachments: Vec::new(),
                files: Vec::new(),
                sender: "schedule".to_owned(),
                owner_client: REMOTE_ENGINE_CLIENT,
                host_label: computer_name(),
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

    /// Sends what the server hasn't seen of this computer's Bots.
    pub(crate) fn send_bot_turns(&self) {
        let device = lock(&self.device_id).clone().unwrap_or_default();
        self.runtime
            .spawn(self.bot_turns.clone().send_kept(device));
    }

    /// Hears everything one agent session sends, until the receiver is dropped.
    fn hear_session(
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

    /// Starts a Bot's turn. A new session is told what its owner and their Spaces remember.
    async fn start_bot_turn(
        self: &Arc<Self>,
        mut params: RemoteTurnStartParams,
    ) -> Result<RemoteTurnStartResult, (&'static str, String)> {
        if self.engines.session_info(params.session.trim()).is_none() {
            let memory =
                tokio::time::timeout(MEMORY_WAIT, crate::bot_memory::notes(&self.realtime))
                    .await
                    .ok()
                    .flatten();
            params.instructions = match (params.instructions.take(), memory) {
                (Some(own), Some(memory)) => Some(format!("{own}\n\n{memory}")),
                (own, memory) => own.or(memory),
            };
        }
        if params
            .location
            .as_deref()
            .is_none_or(|at| at.trim().is_empty())
        {
            params.location = self.bot_worker.folder_of(params.session.trim());
        }
        let session = params.session.trim().to_owned();
        let files = params
            .attachments
            .iter()
            .filter_map(|file| file.path.as_ref().map(PathBuf::from))
            .chain(params.files.iter().cloned())
            .map(|path| shown_file(&path))
            .collect();
        let (provider, prompt) = (params.provider.clone(), params.prompt.clone());
        params.prompt = engine::attached_files::with_attached_files(params.prompt, &params.files);
        let (sink, hears) = self.hear_session(&session);
        let started = self.start_remote_turn(params);
        let Ok(RemoteTurnStartResult::Dispatched {
            session,
            run_id,
            request_id,
            fut,
        }) = started
        else {
            self.clients.remove_broadcast_sink(sink);
            return started;
        };
        let asked = crate::bot_turns::Asked {
            session: session.clone(),
            run_id: run_id.clone(),
            provider,
            prompt,
            files,
        };
        let this = self.clone();
        let fut = Box::pin(async move {
            let accepted = fut.await;
            if accepted.is_err() {
                this.clients.remove_broadcast_sink(sink);
                return accepted;
            }
            let folder = this
                .engines
                .session_info(&asked.session)
                .and_then(|info| info.folder)
                .map(|folder| folder.to_string_lossy().into_owned())
                .unwrap_or_default();
            let device = lock(&this.device_id).clone().unwrap_or_default();
            let runtime = this.runtime.clone();
            runtime.spawn(async move {
                this.bot_turns
                    .clone()
                    .follow(asked, folder, device, hears)
                    .await;
                this.clients.remove_broadcast_sink(sink);
            });
            accepted
        });
        Ok(RemoteTurnStartResult::Dispatched {
            session,
            run_id,
            request_id,
            fut,
        })
    }

    pub(crate) fn set_device_id(&self, device_id: Option<String>) {
        *lock(&self.device_id) = device_id;
    }

    pub(crate) fn send_hello(&self) {
        let frame = json!({
            "type": "host.hello",
            "name": computer_name(),
            "platform": host_platform(),
            "remote_control": self.settings.kept().remote_control,
        });
        self.realtime.send_raw(frame.to_string());
    }

    pub(crate) fn trust(&self, device_id: String, jkt: String) -> std::io::Result<()> {
        let mut trusted = lock(&self.trusted);
        trusted.insert(device_id, jkt);
        let stored = TrustedDevices {
            keys: trusted.clone(),
        };
        crate::terminal::persist::io::save_json_to_path(&self.trusted_path, &stored)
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
                self.terminals.detach(active.virtual_client, &terminal_id);
                self.clients.remove_sink(active.virtual_client);
            }
            StreamKind::HostEvents => {
                self.clients.remove_broadcast_sink(active.virtual_client);
            }
            StreamKind::Reply => {}
        }
    }

    pub(crate) fn close_all_streams(&self) {
        let ids: Vec<String> = lock(&self.streams).keys().cloned().collect();
        for id in ids {
            self.close_stream(&id);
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
            Some("host.request") => {}
            _ => return,
        }
        let Ok(request) = serde_json::from_value::<IncomingRequest>(frame.clone()) else {
            return;
        };
        if !self.settings.kept().remote_control {
            self.reply_error(
                &request.request_id,
                "remote_control_off",
                "Remote control is off on this device.",
            );
            return;
        }
        let subject = subject_of(&request.op, &request.args);
        let target_device = lock(&self.device_id).clone().unwrap_or_default();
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
        // Files keeps its own answer for each device and key, and asks the person about a new key.
        if !self.check_tofu(&request.from_device_id, &verified.jkt)
            && !self.app_checks_key(&request)
        {
            self.record_audit(
                &request.from_device_id,
                &request.op,
                &subject,
                "refused",
                "device_key_changed",
            );
            self.reply_error(
                &request.request_id,
                "device_key_changed",
                "That device's key changed; confirm it on this device first.",
            );
            return;
        }
        if requires_two_factor(&request.op)
            && !request.two_factor_verified
            && !request.from_device_id.eq_ignore_ascii_case(&target_device)
        {
            self.record_audit(
                &request.from_device_id,
                &request.op,
                &subject,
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
        match self.dispatch(&request, &subject) {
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

    fn check_tofu(&self, device_id: &str, jkt: &str) -> bool {
        let mut trusted = lock(&self.trusted);
        match trusted.get(device_id) {
            Some(pinned) => pinned == jkt,
            None => {
                trusted.insert(device_id.to_owned(), jkt.to_owned());
                let stored = TrustedDevices {
                    keys: trusted.clone(),
                };
                let _ =
                    crate::terminal::persist::io::save_json_to_path(&self.trusted_path, &stored);
                true
            }
        }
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

    fn save_ledger_locked(&self, entries: &HashMap<String, RequestLedgerEntry>) {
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

    pub(crate) fn start_remote_turn(
        &self,
        params: RemoteTurnStartParams,
    ) -> Result<RemoteTurnStartResult, (&'static str, String)> {
        let session = params.session.trim().to_owned();
        if session.is_empty() {
            return Err(("invalid", "Missing session.".into()));
        }
        if params.prompt.is_empty() {
            return Err(("invalid", "Missing prompt.".into()));
        }
        let ledger_key = if !params.request_id.trim().is_empty() {
            params.request_id.trim().to_owned()
        } else if !params.client_message_id.trim().is_empty() {
            params.client_message_id.trim().to_owned()
        } else {
            random_id("req_")
        };

        // 1. Check idempotency ledger BEFORE any side effects.
        {
            let ledger = lock(&self.request_ledger);
            if let Some(existing) = ledger.get(&ledger_key) {
                if existing.session == session && existing.prompt == params.prompt {
                    return Ok(RemoteTurnStartResult::Replayed(existing.clone()));
                }
                return Err((
                    "request_conflict",
                    format!(
                        "Request `{ledger_key}` already exists with a different session or prompt."
                    ),
                ));
            }
        }

        let existing_session = self.engines.session_info(&session);

        // 3. Validate provider via EngineKind + ProviderProbeCache.
        let provider = params.provider.trim().to_ascii_lowercase();
        let engine_kind = engine::EngineKind::ALL
            .into_iter()
            .find(|kind| kind.id() == provider)
            .ok_or_else(|| ("invalid", format!("Unsupported provider `{provider}`.")))?;
        let statuses = self.providers.probe(&params.host_label, false);
        if let Some(status) = statuses.iter().find(|s| s.id == provider) {
            if !status.installed {
                return Err((
                    "provider_not_installed",
                    status.setup_hint.clone().unwrap_or_else(|| {
                        format!("Install `{provider}` on {}.", params.host_label)
                    }),
                ));
            }
            if matches!(
                status.auth_state,
                protocol::AuthState::SignedOut | protocol::AuthState::Expired
            ) {
                return Err((
                    "provider_signed_out",
                    status.setup_hint.clone().unwrap_or_else(|| {
                        format!("Sign in to `{provider}` on {}.", params.host_label)
                    }),
                ));
            }
        }

        // 4. Validate canonical location against authorized_roots() (no silent fallback).
        let validated_location = match params
            .location
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) => Some(self.authorized_path(raw)?),
            None => None,
        };

        // 5. Normalize approval_policy and cap by host policy ceiling.
        let mode = normalize_and_cap_approval_policy(
            params.approval_policy.as_deref(),
            self.host_max_approval_policy(),
        )
        .map_err(|msg| ("invalid", msg))?;

        let run_id = if params.run_id.trim().is_empty() {
            random_id("run_")
        } else {
            params.run_id.trim().to_owned()
        };

        // 6. Auto-open a real engine session if not already active.
        if existing_session.is_none() {
            let folder = match validated_location {
                Some(folder) => folder,
                None => self.authorized_roots().into_iter().next().ok_or_else(|| {
                    (
                        "denied",
                        "No authorized folder is active on this device.".into(),
                    )
                })?,
            };
            #[cfg(test)]
            let binary = lock(&self.binary_override).clone().unwrap_or_else(|| {
                crate::provider_probe::find_in_path(engine_kind.binary_name())
                    .unwrap_or_else(|| PathBuf::from(engine_kind.binary_name()))
            });
            #[cfg(not(test))]
            let binary = crate::provider_probe::find_in_path(engine_kind.binary_name())
                .unwrap_or_else(|| PathBuf::from(engine_kind.binary_name()));
            let spec = engine::hosted::HostedSpec {
                engine: engine_kind,
                thread: engine::ThreadId::from(session.as_str()),
                folder: folder.clone(),
                extra_dirs: vec![self.queue.files_of(&session)],
                binary,
                env: engine::run_env::usual_run_env(),
                resume: None,
                selection: engine::adapter::Selection::new(
                    params.model.clone(),
                    params.effort.clone(),
                    None,
                ),
                policy: engine::adapter::RuntimePolicy::of(mode, true),
                mcp: Value::Null,
                system: params.instructions.clone(),
                budget_usd: None,
                args: Vec::new(),
                reported_modes: Vec::new(),
                thread_config: Value::Null,
                writable: vec![folder.clone()],
                observe: Vec::new(),
                caps: engine::turn_runner::Caps::default(),
                interrupt_timeout_ms: None,
            };
            let spec_json =
                serde_json::to_string(&spec).map_err(|err| ("failed", err.to_string()))?;
            self.engines
                .open(
                    params.owner_client,
                    crate::engines::OpenRequest {
                        session: session.clone(),
                        run_id: run_id.clone(),
                        account: params.sender.clone(),
                        spec: spec_json,
                        grants: vec![(folder, true)],
                        wake: false,
                    },
                )
                .map_err(|err| ("failed", err.to_string()))?;
        }

        // 7. Build valid engine::adapter::TurnInput.
        let turn_input = engine::adapter::TurnInput {
            turn: engine::TurnId::from(run_id.as_str()),
            text: params.prompt.clone(),
            attachments: params.attachments,
            sender: params.sender.clone(),
            intent: engine::items::InputIntent::TurnStart,
        };
        let input_json =
            serde_json::to_string(&turn_input).map_err(|err| ("failed", err.to_string()))?;

        // 8. Persist idempotency ledger entry BEFORE dispatching engines.send().
        {
            let mut ledger = lock(&self.request_ledger);
            if let Some(existing) = ledger.get(&ledger_key) {
                if existing.session == session && existing.prompt == params.prompt {
                    return Ok(RemoteTurnStartResult::Replayed(existing.clone()));
                }
                return Err((
                    "request_conflict",
                    format!(
                        "Request `{ledger_key}` already exists with a different session or prompt."
                    ),
                ));
            }
            if ledger.len() >= MAX_LEDGER_ENTRIES {
                if let Some(oldest_key) = ledger
                    .iter()
                    .min_by_key(|(_, entry)| entry.created_at_ms)
                    .map(|(key, _)| key.clone())
                {
                    ledger.remove(&oldest_key);
                }
            }
            ledger.insert(
                ledger_key.clone(),
                RequestLedgerEntry {
                    request_id: ledger_key.clone(),
                    session: session.clone(),
                    run_id: run_id.clone(),
                    prompt: params.prompt.clone(),
                    outcome: None,
                    created_at_ms: now_ms(),
                },
            );
            self.save_ledger_locked(&ledger);
        }
        if let Some(journal) = self.runs.journal().get(&run_id) {
            journal.set_request_id(ledger_key.clone());
        }

        let client_msg_id = if params.client_message_id.trim().is_empty() {
            ledger_key.clone()
        } else {
            params.client_message_id.trim().to_owned()
        };
        let fut = match self.engines.send(
            &session,
            run_id.clone(),
            &input_json,
            client_msg_id,
            Vec::new(),
        ) {
            Ok(fut) => fut,
            Err(err) => {
                self.rollback_remote_turn_ledger(&ledger_key);
                return Err(("failed", err.to_string()));
            }
        };

        Ok(RemoteTurnStartResult::Dispatched {
            session,
            run_id,
            request_id: ledger_key,
            fut,
        })
    }

    pub(crate) fn answer_remote_turn(
        &self,
        session: &str,
        ask_id: String,
        raw_answer: &Value,
        sender: String,
    ) -> Result<
        futures_util::future::BoxFuture<'static, Result<Reply, protocol::HostError>>,
        (&'static str, String),
    > {
        let session = session.trim();
        if session.is_empty() {
            return Err(("invalid", "Missing session.".into()));
        }
        if ask_id.trim().is_empty() {
            return Err(("invalid", "Missing request_id.".into()));
        }
        let normalized = normalize_request_answer(raw_answer).map_err(|msg| ("invalid", msg))?;
        let answer_json =
            serde_json::to_string(&normalized).map_err(|err| ("invalid", err.to_string()))?;
        let key = (session.to_owned(), ask_id.clone());
        {
            let mut answered = lock(&self.answered_asks);
            if answered.contains(&key) {
                return Err((
                    "already_answered",
                    format!("Approval `{ask_id}` for session `{session}` was already answered."),
                ));
            }
            answered.insert(key.clone());
        }
        match self.engines.answer(session, ask_id, &answer_json, sender) {
            Ok(fut) => Ok(fut),
            Err(err) => {
                lock(&self.answered_asks).remove(&key);
                Err(("failed", err.to_string()))
            }
        }
    }

    fn authorized_roots(&self) -> Vec<PathBuf> {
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

    fn status_snapshot(&self) -> Value {
        let (running, waiting) = self.runs.live_count();
        let terminals = self.terminals.list();
        let engines = self.engines.list();
        let folders: Vec<String> = self
            .authorized_roots()
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        json!({
            "remote_control": self.settings.kept().remote_control,
            "running": running,
            "waiting": waiting,
            "terminals": terminals.len(),
            "engines": engines.len(),
            "folders": folders,
        })
    }

    fn runs_snapshot(&self) -> Value {
        let runs: Vec<Value> = self
            .runs
            .list()
            .into_iter()
            .map(|run| {
                json!({
                    "run_id": run.run_id,
                    "state": format!("{:?}", run.state).to_lowercase(),
                    "engine": run.engine,
                    "agent": run.agent,
                    "request": run.request,
                    "started_at_ms": run.started_at_ms,
                })
            })
            .collect();
        let engines: Vec<Value> = self
            .engines
            .list()
            .into_iter()
            .map(|info| {
                json!({
                    "session": info.session,
                    "run_id": info.run_id,
                    "engine": info.engine,
                    "folder": info.folder.map(|p| p.to_string_lossy().into_owned()),
                    "open_turn": info.open_turn,
                    "waiting": info.waiting,
                    "request": info.request,
                })
            })
            .collect();
        json!({ "runs": runs, "engines": engines })
    }

    fn terminals_snapshot(&self) -> Vec<Value> {
        self.terminals
            .list()
            .into_iter()
            .map(|item| {
                json!({
                    "id": item.id,
                    "title": item.title,
                    "folder": item.folder.to_string_lossy(),
                    "seq": item.seq,
                    "created": item.created,
                    "running": item.running,
                })
            })
            .collect()
    }

    fn resolve_engine_session(&self, args: &Value) -> Result<String, (&'static str, String)> {
        let session = args
            .get("session")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty());
        let run = args
            .get("run_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty());
        if session.is_none() && run.is_none() {
            return Err(("invalid", "Missing session or run_id.".into()));
        }
        let target = self
            .engines
            .list()
            .into_iter()
            // A conversation keeps one engine for many turns, so the turn that is open names it too.
            .find(|e| {
                session.is_none_or(|s| s == e.session)
                    && run.is_none_or(|r| r == e.run_id || Some(r) == e.open_turn.as_deref())
            })
            .ok_or((
                "not_found",
                "The engine session is no longer active.".into(),
            ))?;
        Ok(target.session)
    }

    fn dispatch(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
    ) -> Result<DispatchOutcome, (&'static str, String)> {
        let op = request.op.as_str();
        let args = &request.args;
        let mut viewer = None;
        if op.starts_with("terminal.") {
            if args["scope"] == "personal" && matches!(op, "terminal.list" | "terminal.open") {
                return self.paired_terminal(request);
            }
            if op == "terminal.open" && args["kind"] == "terminal" {
                return Err((
                    "denied",
                    "Terminal requires a paired personal project.".into(),
                ));
            }
            if let Some(id) = args["id"]
                .as_str()
                .filter(|id| protocol::private_terminal_id(id))
            {
                viewer = self.check_paired_terminal(request, id)?;
            }
        }
        match op {
            "status.get" => Ok(DispatchOutcome::Now(self.status_snapshot())),
            "runs.list" => Ok(DispatchOutcome::Now(self.runs_snapshot())),
            "host.subscribe" => self.start_host_stream(),
            "terminal.list" => Ok(DispatchOutcome::Now(json!({
                "terminals": self.terminals_snapshot()
            }))),
            "terminal.open" => {
                let folder = match args
                    .get("folder")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    Some(raw) => self.authorized_path(raw)?,
                    None => self.authorized_roots().into_iter().next().ok_or_else(|| {
                        (
                            "denied",
                            "No authorized folder is active on this device.".into(),
                        )
                    })?,
                };
                let id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| random_id("term_"));
                let cols = args
                    .get("cols")
                    .and_then(Value::as_u64)
                    .and_then(|v| u16::try_from(v).ok())
                    .filter(|&v| v >= 2)
                    .unwrap_or(80);
                let rows = args
                    .get("rows")
                    .and_then(Value::as_u64)
                    .and_then(|v| u16::try_from(v).ok())
                    .filter(|&v| v >= 2)
                    .unwrap_or(24);
                let temp_client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
                let info = self
                    .terminals
                    .open(
                        temp_client,
                        TerminalOpenRequest {
                            id: id.clone(),
                            account: None,
                            window: "remote".to_owned(),
                            folder: folder.clone(),
                            lent: vec![(folder, true)],
                            engine_folders: self.authorized_roots(),
                            env: engine::run_env::usual_run_env(),
                            cols,
                            rows,
                        },
                    )
                    .map_err(|err| ("failed", err.to_string()))?;
                self.terminals.detach(temp_client, &id);
                Ok(DispatchOutcome::Now(json!({
                    "id": info.id,
                    "title": info.title,
                    "folder": info.folder.to_string_lossy(),
                    "seq": info.seq,
                    "created": info.created,
                    "running": info.running,
                })))
            }
            "terminal.attach" => {
                let id = str_arg(args, "id")?;
                let since_seq = args.get("since_seq").and_then(Value::as_u64);
                match viewer {
                    Some(viewer) if args["snapshot_chunks"] == true => {
                        self.start_paired_stream(id, since_seq, viewer)
                    }
                    other => self.start_terminal_stream(id, since_seq, other),
                }
            }
            "terminal.input" => {
                let id = str_arg(args, "id")?;
                let input = str_arg(args, "data")?;
                self.terminals
                    .write(id, input.as_bytes().to_vec())
                    .map_err(|err| ("failed", err.to_string()))?;
                Ok(DispatchOutcome::Now(json!({ "written": input.len() })))
            }
            "terminal.resize" => {
                let id = str_arg(args, "id")?;
                let cols = u16_arg(args, "cols")?;
                let rows = u16_arg(args, "rows")?;
                self.terminals
                    .resize(id, cols, rows)
                    .map_err(|err| ("failed", err.to_string()))?;
                Ok(DispatchOutcome::Now(json!({ "ok": true })))
            }
            "terminal.close" => {
                let id = str_arg(args, "id")?;
                self.terminals.close(id);
                Ok(DispatchOutcome::Now(json!({ "ok": true })))
            }
            "approval.answer" => {
                let session = self.resolve_engine_session(args)?;
                if let (Some(ask), Some(verdict)) = (
                    args.get("ask").and_then(Value::as_u64),
                    args.get("verdict").and_then(Value::as_str),
                ) {
                    self.engines
                        .verdict(&session, ask, verdict)
                        .map_err(|err| ("failed", err.to_string()))?;
                    return Ok(DispatchOutcome::Now(json!({ "ok": true })));
                }
                let ask_id = str_arg(args, "request_id")?.to_owned();
                let answer_str = match args.get("answer") {
                    Some(Value::String(s)) => s.clone(),
                    Some(other) => {
                        serde_json::to_string(other).map_err(|err| ("invalid", err.to_string()))?
                    }
                    None => return Err(("invalid", "Missing answer or verdict.".into())),
                };
                let fut = self
                    .engines
                    .answer(
                        &session,
                        ask_id,
                        &answer_str,
                        request.from_device_id.clone(),
                    )
                    .map_err(|err| ("failed", err.to_string()))?;
                self.spawn_async_reply(request, subject, fut);
                Ok(DispatchOutcome::Async)
            }
            "turn.steer" => {
                let session = self.resolve_engine_session(args)?;
                let text = str_arg(args, "text")?;
                let run_id = args
                    .get("run_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let turn_id = if run_id.is_empty() {
                    random_id("turn_")
                } else {
                    run_id.clone()
                };
                let client_msg_id = args
                    .get("client_message_id")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .unwrap_or_else(|| random_id("msg_"));
                let turn_input = engine::adapter::TurnInput {
                    turn: engine::TurnId::from(turn_id.as_str()),
                    text: text.to_owned(),
                    attachments: Vec::new(),
                    sender: request.from_device_id.clone(),
                    intent: engine::items::InputIntent::Steer,
                };
                let input_json = serde_json::to_string(&turn_input)
                    .map_err(|err| ("failed", err.to_string()))?;
                let fut = self
                    .engines
                    .send(&session, run_id, &input_json, client_msg_id, Vec::new())
                    .map_err(|err| ("failed", err.to_string()))?;
                self.spawn_async_reply(request, subject, fut);
                Ok(DispatchOutcome::Async)
            }
            "turn.stop" => {
                let session = self.resolve_engine_session(args)?;
                let force = args.get("force").and_then(Value::as_bool).unwrap_or(false);
                let fut = self
                    .engines
                    .stop(&session, request.from_device_id.clone(), force)
                    .map_err(|err| ("failed", err.to_string()))?;
                self.spawn_async_reply(request, subject, fut);
                Ok(DispatchOutcome::Async)
            }
            "folder.list" => {
                let target = self.authorized_path(str_arg(args, "path")?)?;
                let mut items = Vec::new();
                let entries =
                    std::fs::read_dir(&target).map_err(|err| ("failed", err.to_string()))?;
                for entry in entries.flatten().take(MAX_LIST_ENTRIES) {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let kind = entry
                        .file_type()
                        .ok()
                        .map(|ft| {
                            if ft.is_dir() {
                                "dir"
                            } else if ft.is_symlink() {
                                "link"
                            } else {
                                "file"
                            }
                        })
                        .unwrap_or("other");
                    items.push(json!({ "name": name, "kind": kind }));
                }
                Ok(DispatchOutcome::Now(json!({ "entries": items })))
            }
            "folder.read" => {
                let target = self.authorized_path(str_arg(args, "path")?)?;
                let bytes = std::fs::read(&target).map_err(|err| ("failed", err.to_string()))?;
                let truncated = bytes.len() > MAX_READ_BYTES;
                let slice = if truncated {
                    &bytes[..MAX_READ_BYTES]
                } else {
                    &bytes[..]
                };
                Ok(DispatchOutcome::Now(json!({
                    "text": String::from_utf8_lossy(slice),
                    "truncated": truncated,
                })))
            }
            "changes.get" => {
                let target = self.authorized_path(str_arg(args, "path")?)?;
                let git_meta = match crate::git::info(&target) {
                    Ok(Reply::Git(Some(info))) => json!({
                        "repo_name": info.repo_name,
                        "branch": info.branch,
                        "ahead": info.ahead,
                        "behind": info.behind,
                    }),
                    Ok(_) => Value::Null,
                    Err(err) => return Err(("failed", err.to_string())),
                };
                let status_out = Command::new("git")
                    .arg("-C")
                    .arg(&target)
                    .args(["status", "--porcelain=v1", "-uall"])
                    .output()
                    .map_err(|err| ("failed", err.to_string()))?;
                let mut files = Vec::new();
                if status_out.status.success() {
                    for line in String::from_utf8_lossy(&status_out.stdout)
                        .lines()
                        .take(MAX_LIST_ENTRIES)
                    {
                        if line.len() >= 4 {
                            files.push(json!({
                                "status": line[..2].trim(),
                                "path": line[3..].trim(),
                            }));
                        }
                    }
                }
                let diff_out = Command::new("git")
                    .arg("-C")
                    .arg(&target)
                    .args(["diff", "--no-color"])
                    .output()
                    .ok();
                let (diff_text, truncated) = match diff_out {
                    Some(out) if out.status.success() => {
                        let truncated = out.stdout.len() > MAX_DIFF_BYTES;
                        let slice = if truncated {
                            &out.stdout[..MAX_DIFF_BYTES]
                        } else {
                            &out.stdout[..]
                        };
                        (String::from_utf8_lossy(slice).into_owned(), truncated)
                    }
                    _ => (String::new(), false),
                };
                Ok(DispatchOutcome::Now(json!({
                    "git": git_meta,
                    "files": files,
                    "diff": diff_text,
                    "truncated": truncated,
                })))
            }
            "usage.get" => {
                let runs = self.runs.list();
                Ok(DispatchOutcome::Now(json!({ "runs": runs.len() })))
            }
            "providers.probe" => {
                let refresh = args
                    .get("refresh")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let host_label = computer_name();
                let list = self.providers.probe(&host_label, refresh);
                Ok(DispatchOutcome::Now(json!({ "providers": list })))
            }
            "environment.get" => {
                let path = crate::environment::environment_toml_path()
                    .unwrap_or_else(|| PathBuf::from(".misty/environment.toml"));
                let fallback_id = self
                    .device_id
                    .lock()
                    .ok()
                    .and_then(|g| g.clone())
                    .unwrap_or_else(|| "remote".to_owned());
                let summary =
                    crate::environment::load_summary_at(&path, &fallback_id, &computer_name());
                Ok(DispatchOutcome::Now(json!(summary)))
            }
            "environment.apply" => {
                let raw = str_arg(args, "toml")?;
                let parsed = crate::environment::parse_environment_toml(raw)
                    .map_err(|err| ("invalid", err))?;
                let path = crate::environment::environment_toml_path()
                    .unwrap_or_else(|| PathBuf::from(".misty/environment.toml"));
                let path_display = path.to_string_lossy().into_owned();
                let roots = self.authorized_root_strings();
                let result = crate::environment::intersect_with_host_policy(
                    &parsed,
                    path_display,
                    &roots,
                    self.host_max_approval_policy(),
                );
                if result.accepted {
                    crate::environment::save_environment_toml(&path, &parsed)
                        .map_err(|err| ("failed", err))?;
                }
                Ok(DispatchOutcome::Now(json!(result)))
            }
            "remote.turn.start" => {
                let provider = str_arg(args, "provider")?.to_owned();
                let session = str_arg(args, "session")?.to_owned();
                let prompt = str_arg(args, "prompt")?.to_owned();
                let run_id = args
                    .get("run_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let ledger_request_id = args
                    .get("request_id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        args.get("client_message_id")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                    })
                    .unwrap_or(&request.request_id)
                    .to_owned();
                let client_message_id = args
                    .get("client_message_id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| ledger_request_id.clone());
                let params = RemoteTurnStartParams {
                    session,
                    run_id,
                    request_id: ledger_request_id,
                    client_message_id,
                    provider,
                    model: args.get("model").and_then(Value::as_str).map(str::to_owned),
                    effort: args
                        .get("effort")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    location: args
                        .get("location")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    instructions: args
                        .get("instructions")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    approval_policy: args
                        .get("approval_policy")
                        .or_else(|| args.get("mode"))
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    prompt,
                    attachments: Vec::new(),
                    files: Vec::new(),
                    sender: request.from_device_id.clone(),
                    owner_client: REMOTE_ENGINE_CLIENT,
                    host_label: computer_name(),
                };
                let this = self.clone();
                let envelope_request_id = request.request_id.clone();
                let from_device_id = request.from_device_id.clone();
                let op = request.op.clone();
                let subject = subject.to_owned();
                self.runtime.spawn(async move {
                    let audit = |result: &str, code: &str| {
                        this.record_audit(&from_device_id, &op, &subject, result, code);
                    };
                    let answered =
                        |session: String, run_id: String, request_id: String, outcome: Value| {
                            audit("allowed", "");
                            this.reply_ok(
                                &envelope_request_id,
                                json!({
                                    "accepted": true,
                                    "session": session,
                                    "run_id": run_id,
                                    "request_id": request_id,
                                    "outcome": outcome,
                                }),
                            );
                        };
                    match this.start_bot_turn(params).await {
                        Err((code, message)) => {
                            audit("refused", code);
                            this.reply_error(&envelope_request_id, code, &message);
                        }
                        Ok(RemoteTurnStartResult::Replayed(entry)) => answered(
                            entry.session,
                            entry.run_id,
                            entry.request_id,
                            entry.outcome.unwrap_or_else(|| json!("started")),
                        ),
                        Ok(RemoteTurnStartResult::Dispatched {
                            session,
                            run_id,
                            request_id,
                            fut,
                        }) => match fut.await {
                            Ok(reply) => {
                                let outcome = match reply {
                                    Reply::Engine(raw) => extract_outcome(&raw).0,
                                    _ => json!("started"),
                                };
                                this.complete_remote_turn_ledger(&request_id, outcome.clone());
                                answered(session, run_id, request_id, outcome);
                            }
                            Err(error) => {
                                this.rollback_remote_turn_ledger(&request_id);
                                audit("refused", "failed");
                                this.reply_error(
                                    &envelope_request_id,
                                    "failed",
                                    &error.to_string(),
                                );
                            }
                        },
                    }
                });
                Ok(DispatchOutcome::Async)
            }
            "remote.turn.answer" => {
                let session = str_arg(args, "session")?.to_owned();
                let ask_id = str_arg(args, "request_id")?.to_owned();
                let raw_answer = args
                    .get("answer")
                    .ok_or_else(|| ("invalid", "Missing answer.".into()))?;
                let fut = self.answer_remote_turn(
                    &session,
                    ask_id.clone(),
                    raw_answer,
                    request.from_device_id.clone(),
                )?;
                let this = self.clone();
                let envelope_request_id = request.request_id.clone();
                let from_device_id = request.from_device_id.clone();
                let op = request.op.clone();
                let subject = subject.to_owned();
                self.runtime.spawn(async move {
                    match fut.await {
                        Ok(_) => {
                            this.record_audit(&from_device_id, &op, &subject, "allowed", "");
                            this.reply_ok(
                                &envelope_request_id,
                                json!({
                                    "ok": true,
                                    "session": session,
                                    "request_id": ask_id,
                                }),
                            );
                        }
                        Err(err) => {
                            this.clear_answered_ask(&session, &ask_id);
                            this.record_audit(&from_device_id, &op, &subject, "refused", "failed");
                            this.reply_error(&envelope_request_id, "failed", &err.to_string());
                        }
                    }
                });
                Ok(DispatchOutcome::Async)
            }
            "bot.state.get" => {
                let bot_id = args
                    .get("bot_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                Ok(DispatchOutcome::Now(self.bot_worker.snapshot(bot_id)))
            }
            "bot.delegation.dispatch" => {
                let parsed: crate::bot_worker::DispatchDelegationArgs =
                    serde_json::from_value(args.clone())
                        .map_err(|err| ("invalid", format!("Invalid delegation payload: {err}")))?;
                let (delegation, idempotent_replay) = self
                    .bot_worker
                    .dispatch_delegation(parsed)
                    .map_err(|err| ("invalid", err))?;
                Ok(DispatchOutcome::Now(json!({
                    "delegation": delegation,
                    "idempotent_replay": idempotent_replay,
                })))
            }
            "bot.delegation.event" => {
                let delegation_id = str_arg(args, "delegation_id")?;
                let kind = str_arg(args, "kind")?;
                let payload = args.get("payload").cloned().unwrap_or_else(|| json!({}));
                let delegation = self
                    .bot_worker
                    .record_delegation_event(delegation_id, kind, &payload)
                    .map_err(|err| ("failed", err))?;
                Ok(DispatchOutcome::Now(json!({ "delegation": delegation })))
            }
            "bot.delegation.answer" => {
                let delegation_id = str_arg(args, "delegation_id")?;
                let approval_request_id = str_arg(args, "request_id")?;
                let decision = str_arg(args, "decision")?;
                let note = args
                    .get("note")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                let delegation = self
                    .bot_worker
                    .answer_delegation_approval(delegation_id, approval_request_id, decision, note)
                    .map_err(|err| ("denied", err))?;
                Ok(DispatchOutcome::Now(json!({
                    "ok": true,
                    "delegation": delegation,
                })))
            }
            "bot.delegation.cancel" => {
                let delegation_id = str_arg(args, "delegation_id")?;
                let delegation = self
                    .bot_worker
                    .cancel_delegation(delegation_id)
                    .map_err(|err| ("failed", err))?;
                Ok(DispatchOutcome::Now(json!({
                    "ok": true,
                    "delegation": delegation,
                })))
            }
            "bot.schedule.upsert" => {
                let parsed: crate::bot_worker::UpsertScheduleArgs =
                    serde_json::from_value(args.clone())
                        .map_err(|err| ("invalid", format!("Invalid schedule payload: {err}")))?;
                let schedule = self
                    .bot_worker
                    .upsert_schedule(parsed)
                    .map_err(|err| ("invalid", err))?;
                Ok(DispatchOutcome::Now(json!({ "schedule": schedule })))
            }
            "bot.schedule.set_enabled" => {
                let schedule_id = str_arg(args, "schedule_id")?;
                let enabled = args
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| ("invalid", "Missing enabled boolean.".into()))?;
                let schedule = self
                    .bot_worker
                    .set_schedule_enabled(schedule_id, enabled)
                    .map_err(|err| ("not_found", err))?;
                Ok(DispatchOutcome::Now(json!({ "schedule": schedule })))
            }
            "bot.schedule.delete" => {
                let schedule_id = str_arg(args, "schedule_id")?;
                let deleted = self
                    .bot_worker
                    .delete_schedule(schedule_id)
                    .map_err(|err| ("failed", err))?;
                Ok(DispatchOutcome::Now(json!({ "deleted": deleted })))
            }
            "bot.folder.set" => {
                let session = str_arg(args, "session")?;
                let folder = match args.get("folder").and_then(Value::as_str).map(str::trim) {
                    None | Some("") => None,
                    Some(raw) => Some(self.authorized_path(raw)?.to_string_lossy().into_owned()),
                };
                self.bot_worker
                    .set_folder(session, folder.clone())
                    .map_err(|err| ("failed", err))?;
                Ok(DispatchOutcome::Now(json!({ "folder": folder })))
            }
            "bot.schedule.run" => {
                let due = self
                    .bot_worker
                    .take_run_now(str_arg(args, "schedule_id")?)
                    .map_err(|err| ("not_found", err))?;
                let run = json!({ "run": due.run });
                self.run_scheduled(due);
                Ok(DispatchOutcome::Now(run))
            }
            "project.call" => {
                let root = self.authorized_path(str_arg(args, "root")?)?;
                let req_json = if let Some(raw) = args.get("request_json").and_then(Value::as_str) {
                    raw.to_owned()
                } else {
                    let req = args
                        .get("request")
                        .ok_or(("invalid", "Missing project request.".to_owned()))?;
                    serde_json::to_string(req).map_err(|err| ("invalid", err.to_string()))?
                };
                let response_json = self
                    .project_bridge
                    .execute_project_call(&root, &req_json)
                    .map_err(|err| ("failed", err))?;
                let response: Value = serde_json::from_str(&response_json)
                    .map_err(|err| ("failed", err.to_string()))?;
                Ok(DispatchOutcome::Now(json!({ "response": response })))
            }
            "project.call.chunk" => {
                let root = self.authorized_path(str_arg(args, "root")?)?;
                let transfer_id = str_arg(args, "transfer_id")?;
                let index = args
                    .get("index")
                    .and_then(Value::as_u64)
                    .ok_or(("invalid", "Missing chunk index.".to_owned()))?
                    as usize;
                let total = args
                    .get("total")
                    .and_then(Value::as_u64)
                    .ok_or(("invalid", "Missing chunk total.".to_owned()))?
                    as usize;
                let chunk = str_arg(args, "chunk")?.to_owned();
                match self
                    .project_bridge
                    .push_chunk(transfer_id, index, total, chunk)
                    .map_err(|err| ("invalid", err))?
                {
                    None => Ok(DispatchOutcome::Now(json!({ "accepted": true, "complete": false }))),
                    Some(full_json) => {
                        let response_json = self
                            .project_bridge
                            .execute_project_call(&root, &full_json)
                            .map_err(|err| ("failed", err))?;
                        let response: Value = serde_json::from_str(&response_json)
                            .map_err(|err| ("failed", err.to_string()))?;
                        Ok(DispatchOutcome::Now(json!({
                            "accepted": true,
                            "complete": true,
                            "response": response
                        })))
                    }
                }
            }
            "project.lsp.status" => {
                let root = self.authorized_path(str_arg(args, "root")?)?;
                let lang = parse_lsp_language(str_arg(args, "language")?)
                    .map_err(|err| ("invalid", err))?;
                let status = self.project_bridge.lsp_status(&root, lang);
                Ok(DispatchOutcome::Now(
                    serde_json::to_value(status).map_err(|err| ("failed", err.to_string()))?,
                ))
            }
            "project.lsp.start" => {
                let root = self.authorized_path(str_arg(args, "root")?)?;
                let lang = parse_lsp_language(str_arg(args, "language")?)
                    .map_err(|err| ("invalid", err))?;
                let status = self
                    .project_bridge
                    .lsp_start(None, &root, lang)
                    .map_err(|err| ("failed", err))?;
                Ok(DispatchOutcome::Now(
                    serde_json::to_value(status).map_err(|err| ("failed", err.to_string()))?,
                ))
            }
            "project.lsp.send" => {
                let root = self.authorized_path(str_arg(args, "root")?)?;
                let lang = parse_lsp_language(str_arg(args, "language")?)
                    .map_err(|err| ("invalid", err))?;
                if let Some(batch) = args.get("messages").and_then(Value::as_array) {
                    for item in batch {
                        if let Some(msg) = item.as_str() {
                            self.project_bridge
                                .lsp_send(&root, lang, msg.to_owned())
                                .map_err(|err| ("failed", err))?;
                        }
                    }
                } else {
                    let message = str_arg(args, "message")?.to_owned();
                    self.project_bridge
                        .lsp_send(&root, lang, message)
                        .map_err(|err| ("failed", err))?;
                }
                Ok(DispatchOutcome::Now(json!({ "ok": true })))
            }
            "project.lsp.send.chunk" => {
                let root = self.authorized_path(str_arg(args, "root")?)?;
                let lang = parse_lsp_language(str_arg(args, "language")?)
                    .map_err(|err| ("invalid", err))?;
                let transfer_id = str_arg(args, "transfer_id")?;
                let index = args
                    .get("index")
                    .and_then(Value::as_u64)
                    .ok_or(("invalid", "Missing chunk index.".to_owned()))?
                    as usize;
                let total = args
                    .get("total")
                    .and_then(Value::as_u64)
                    .ok_or(("invalid", "Missing chunk total.".to_owned()))?
                    as usize;
                let chunk = str_arg(args, "chunk")?.to_owned();
                if let Some(full_msg) = self
                    .project_bridge
                    .push_chunk(transfer_id, index, total, chunk)
                    .map_err(|err| ("invalid", err))?
                {
                    self.project_bridge
                        .lsp_send(&root, lang, full_msg)
                        .map_err(|err| ("failed", err))?;
                    Ok(DispatchOutcome::Now(json!({ "complete": true })))
                } else {
                    Ok(DispatchOutcome::Now(json!({ "complete": false })))
                }
            }
            "project.lsp.poll" => {
                let root = self.authorized_path(str_arg(args, "root")?)?;
                let lang = parse_lsp_language(str_arg(args, "language")?)
                    .map_err(|err| ("invalid", err))?;
                let max = args
                    .get("max")
                    .and_then(Value::as_u64)
                    .unwrap_or(32) as usize;
                let events = self.project_bridge.lsp_poll(&root, lang, max);
                Ok(DispatchOutcome::Now(json!({ "events": events })))
            }
            "project.lsp.stop" => {
                let root = self.authorized_path(str_arg(args, "root")?)?;
                let lang = parse_lsp_language(str_arg(args, "language")?)
                    .map_err(|err| ("invalid", err))?;
                self.project_bridge.lsp_stop(&root, lang);
                Ok(DispatchOutcome::Now(json!({ "ok": true })))
            }
            "project.lsp.install" => {
                let root = self.authorized_path(str_arg(args, "root")?)?;
                let lang = parse_lsp_language(str_arg(args, "language")?)
                    .map_err(|err| ("invalid", err))?;
                let result = self
                    .project_bridge
                    .lsp_install(&root, lang)
                    .map_err(|err| ("failed", err))?;
                Ok(DispatchOutcome::Now(
                    serde_json::to_value(result).map_err(|err| ("failed", err.to_string()))?,
                ))
            }
            op if app_requests::is_app_op(op) => {
                self.ask_app(request, subject)?;
                Ok(DispatchOutcome::Async)
            }
            _ => Err(("unsupported", format!("Operation {op} is not supported."))),
        }
    }

    fn spawn_async_reply(
        self: &Arc<Self>,
        request: &IncomingRequest,
        subject: &str,
        fut: futures_util::future::BoxFuture<'static, Result<Reply, protocol::HostError>>,
    ) {
        let this = self.clone();
        let request_id = request.request_id.clone();
        let from_device_id = request.from_device_id.clone();
        let op = request.op.clone();
        let subject = subject.to_owned();
        self.runtime.spawn(async move {
            match fut.await {
                Ok(Reply::Engine(raw)) => {
                    let parsed = serde_json::from_str::<Value>(&raw)
                        .unwrap_or_else(|_| json!({ "raw": raw }));
                    this.record_audit(&from_device_id, &op, &subject, "allowed", "");
                    this.reply_ok(&request_id, parsed);
                }
                Ok(_) => {
                    this.record_audit(&from_device_id, &op, &subject, "allowed", "");
                    this.reply_ok(&request_id, json!({ "ok": true }));
                }
                Err(err) => {
                    this.record_audit(&from_device_id, &op, &subject, "refused", "failed");
                    this.reply_error(&request_id, "failed", &err.to_string());
                }
            }
        });
    }

    fn start_host_stream(self: &Arc<Self>) -> Result<DispatchOutcome, (&'static str, String)> {
        let stream_id = random_id("str_");
        let virtual_client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
        // Events wait here until the answer has left, and a device that can't keep up is cut off.
        let (queue, items) = pieces::StreamQueue::new();
        let overflow = queue.overflow.clone();
        let this = Arc::downgrade(self);
        self.clients.insert_broadcast_sink(
            virtual_client,
            Arc::new(move |event| {
                let payload = match event {
                    HostEvent::TerminalState { ref id, .. }
                    | HostEvent::TerminalClosed { ref id, .. }
                        if protocol::private_terminal_id(id) =>
                    {
                        return
                    }
                    HostEvent::RunsChanged { running, waiting } => {
                        let Some(this) = this.upgrade() else {
                            return;
                        };
                        json!({
                            "event": "runs.changed",
                            "running": running,
                            "waiting": waiting,
                            "runs": this.runs_snapshot(),
                        })
                    }
                    HostEvent::TerminalState {
                        id,
                        agent,
                        state,
                        title,
                        cwd,
                        custom_label,
                        resume_command,
                    } => json!({
                        "event": "terminal.state",
                        "id": id,
                        "agent": agent,
                        "state": format!("{state:?}").to_lowercase(),
                        "title": title,
                        "custom_label": custom_label,
                        "resume_command": resume_command,
                        "cwd": cwd.map(|p| p.to_string_lossy().into_owned()),
                    }),
                    HostEvent::TerminalClosed { id, code } => json!({
                        "event": "terminal.closed",
                        "id": id,
                        "code": code,
                    }),
                    HostEvent::RunInterrupted { run_id } => json!({
                        "event": "run.interrupted",
                        "run_id": run_id,
                    }),
                    HostEvent::EngineOutput {
                        session,
                        seq,
                        output,
                    } => json!({
                        "event": "engine.output",
                        "session": session,
                        "engine_seq": seq,
                        "output": serde_json::from_str::<Value>(&output).unwrap_or(Value::String(output)),
                    }),
                    HostEvent::EngineGate { session, ask, gate } => json!({
                        "event": "engine.gate",
                        "session": session,
                        "ask": ask,
                        "gate": serde_json::from_str::<Value>(&gate).unwrap_or(Value::String(gate)),
                    }),
                    HostEvent::EngineGranted { session, grant } => json!({
                        "event": "engine.granted",
                        "session": session,
                        "grant": serde_json::from_str::<Value>(&grant).unwrap_or(Value::String(grant)),
                    }),
                    HostEvent::EngineClosed { session } => json!({
                        "event": "engine.closed",
                        "session": session,
                    }),
                    _ => return,
                };
                queue.push(payload);
            }),
        );
        lock(&self.streams).insert(
            stream_id.clone(),
            ActiveStream {
                virtual_client,
                kind: StreamKind::HostEvents,
            },
        );
        let snapshot = json!({
            "status": self.status_snapshot(),
            "runs": self.runs_snapshot(),
            "terminals": self.terminals_snapshot(),
        });
        let (result, first) = pieces::whole_or_first(snapshot);
        let this = self.clone();
        let sid = stream_id.clone();
        Ok(DispatchOutcome::Stream {
            result,
            stream_id,
            flush: Box::new(move || this.drain_stream(sid, overflow, first, Some(items))),
        })
    }

    fn register_terminal_stream(
        &self,
        stream_id: &str,
        virtual_client: u64,
        terminal_id: &str,
        since_seq: Option<u64>,
    ) -> Result<Value, (&'static str, String)> {
        let info = match self
            .terminals
            .attach(virtual_client, terminal_id, since_seq)
        {
            Ok(info) => info,
            Err(err) => {
                self.clients.remove_sink(virtual_client);
                return Err(("not_found", err.to_string()));
            }
        };
        lock(&self.streams).insert(
            stream_id.to_owned(),
            ActiveStream {
                virtual_client,
                kind: StreamKind::Terminal {
                    terminal_id: terminal_id.to_owned(),
                },
            },
        );
        Ok(json!({
            "id": info.id,
            "title": info.title,
            "folder": info.folder.to_string_lossy(),
            "seq": info.seq,
            "running": info.running,
        }))
    }

    fn start_terminal_stream(
        self: &Arc<Self>,
        terminal_id: &str,
        since_seq: Option<u64>,
        viewer: Option<paired_terminal::Viewer>,
    ) -> Result<DispatchOutcome, (&'static str, String)> {
        let stream_id = random_id("str_");
        let virtual_client = self.next_virtual_client.fetch_add(1, Ordering::Relaxed);
        let seq = Arc::new(AtomicU64::new(1));
        let buffer = Arc::new(Mutex::new(BufferedStreamState {
            ready: false,
            closed: false,
            buffered: Vec::new(),
        }));
        let this = self.clone();
        let sid = stream_id.clone();
        let buf_for_sink = buffer.clone();
        let seq_for_sink = seq.clone();
        self.clients.insert_sink(
            virtual_client,
            Arc::new(move |event| {
                if viewer.as_ref().is_some_and(|viewer| !viewer.active(&this)) {
                    let mut guard = lock(&buf_for_sink);
                    if guard.closed {
                        return;
                    }
                    guard.closed = true;
                    guard.buffered.clear();
                    if guard.ready {
                        drop(guard);
                        this.end_terminal_stream(&sid);
                    }
                    return;
                }
                let Some((payload, end_stream)) = terminal_payload(event) else {
                    return;
                };
                let mut guard = lock(&buf_for_sink);
                if guard.closed {
                    return;
                }
                if !guard.ready {
                    guard.buffered.push(payload);
                    if end_stream {
                        guard.closed = true;
                    }
                    return;
                }
                if end_stream {
                    guard.closed = true;
                }
                drop(guard);
                let next_seq = seq_for_sink.fetch_add(1, Ordering::Relaxed);
                this.emit_stream(&sid, next_seq, payload);
                if end_stream {
                    this.end_terminal_stream(&sid);
                }
            }),
        );
        let result =
            self.register_terminal_stream(&stream_id, virtual_client, terminal_id, since_seq)?;
        let this_flush = self.clone();
        let sid_flush = stream_id.clone();
        Ok(DispatchOutcome::Stream {
            result,
            stream_id,
            flush: Box::new(move || {
                // Keep the output sink gated until the snapshot has left the
                // queue. A busy TUI can already be painting the next frame.
                let mut guard = lock(&buffer);
                for item in std::mem::take(&mut guard.buffered) {
                    let next_seq = seq.fetch_add(1, Ordering::Relaxed);
                    this_flush.emit_stream(&sid_flush, next_seq, item);
                }
                let ended = guard.closed;
                guard.ready = true;
                drop(guard);
                if ended {
                    this_flush.emit_stream_close(&sid_flush);
                    this_flush.close_stream(&sid_flush);
                }
            }),
        })
    }

    // Output callbacks can hold both the terminal screen and the sink registry.
    // Release the subscription outside that callback to avoid re-locking either.
    fn end_terminal_stream(self: &Arc<Self>, id: &str) {
        self.emit_stream_close(id);
        let this = self.clone();
        let id = id.to_owned();
        self.runtime.spawn(async move {
            this.close_stream(&id);
        });
    }

    fn authorized_path(&self, raw: &str) -> Result<PathBuf, (&'static str, String)> {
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

    fn reply_small(&self, request_id: &str, result: Value) {
        let frame = json!({
            "type": "host.answer",
            "request_id": request_id,
            "ok": true,
            "result": result,
        });
        self.realtime.send_raw(frame.to_string());
    }

    fn reply_ok_stream(&self, request_id: &str, result: Value, stream_id: &str) {
        let frame = json!({
            "type": "host.answer",
            "request_id": request_id,
            "ok": true,
            "result": result,
            "stream_id": stream_id,
        });
        self.realtime.send_raw(frame.to_string());
    }

    fn reply_error(&self, request_id: &str, code: &str, message: &str) {
        let frame = json!({
            "type": "host.answer",
            "request_id": request_id,
            "ok": false,
            "error": { "code": code, "message": message },
        });
        self.realtime.send_raw(frame.to_string());
    }

    fn emit_stream(&self, stream_id: &str, seq: u64, data: Value) {
        let frame = json!({
            "type": "host.stream",
            "stream_id": stream_id,
            "seq": seq,
            "data": data,
        });
        self.realtime.send_raw(frame.to_string());
    }

    fn emit_stream_close(&self, stream_id: &str) {
        let frame = json!({
            "type": "host.stream_close",
            "stream_id": stream_id,
        });
        self.realtime.send_raw(frame.to_string());
    }

    fn record_audit(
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

fn compact_args(args: &Value) -> Vec<u8> {
    if args.is_null() {
        return b"{}".to_vec();
    }
    serde_json::to_vec(args).unwrap_or_else(|_| b"{}".to_vec())
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, (&'static str, String)> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ("invalid", format!("Missing {key}.")))
}

fn u16_arg(args: &Value, key: &str) -> Result<u16, (&'static str, String)> {
    args.get(key)
        .and_then(Value::as_u64)
        .and_then(|value| u16::try_from(value).ok())
        .filter(|&value| value > 0)
        .ok_or_else(|| ("invalid", format!("Invalid {key}.")))
}

fn subject_of(op: &str, args: &Value) -> String {
    match op {
        "terminal.input" => {
            let bytes = args.get("data").and_then(Value::as_str).map_or(0, str::len);
            let id = args.get("id").and_then(Value::as_str).unwrap_or("");
            format!("{id}: input, {bytes} bytes")
        }
        "terminal.resize" | "terminal.close" | "terminal.attach" => args
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        "terminal.open" => args
            .get("folder")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        op if app_requests::is_app_op(op) => app_requests::subject(op, args),
        "folder.list"
        | "folder.read"
        | "changes.get"
        | "project.call"
        | "project.call.chunk"
        | "project.lsp.status"
        | "project.lsp.start"
        | "project.lsp.send"
        | "project.lsp.send.chunk"
        | "project.lsp.poll"
        | "project.lsp.stop"
        | "project.lsp.install" => args
            .get("root")
            .or_else(|| args.get("path"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        "approval.answer" | "turn.steer" | "turn.stop" | "remote.turn.start"
        | "remote.turn.answer" => args
            .get("session")
            .or_else(|| args.get("run_id"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        "bot.state.get"
        | "bot.delegation.dispatch"
        | "bot.delegation.event"
        | "bot.delegation.answer"
        | "bot.delegation.cancel"
        | "bot.schedule.upsert"
        | "bot.schedule.set_enabled"
        | "bot.schedule.delete"
        | "bot.schedule.evaluate" => args
            .get("delegation_id")
            .or_else(|| args.get("schedule_id"))
            .or_else(|| args.get("bot_id"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clients::Clients;
    use crate::journal::Journal;
    use crate::notify::Notices;
    use crate::processes::Processes;
    use crate::realtime::MemoryVault;
    use protocol::HostSettingsPatch;
    use session::ProofKey;
    use tokio::sync::mpsc;

    pub(super) fn harness(
        dir: &Path,
        runtime: &tokio::runtime::Runtime,
    ) -> (
        Arc<RemoteControl>,
        Arc<Settings>,
        Arc<Clients>,
        mpsc::UnboundedReceiver<String>,
    ) {
        let (remote, settings, clients) =
            device_fixture(dir, runtime, "https://misty.test", "paired-account");
        let (tx, rx) = mpsc::unbounded_channel();
        remote.realtime.set_test_outgoing(tx);
        remote.set_device_id(Some("dev-computer".to_owned()));
        (remote, settings, clients, rx)
    }

    pub(super) fn device_fixture(
        dir: &Path,
        runtime: &tokio::runtime::Runtime,
        origin: &str,
        account: &str,
    ) -> (Arc<RemoteControl>, Arc<Settings>, Arc<Clients>) {
        let clients = Arc::new(Clients::default());
        let journal = Arc::new(Journal::new(dir.join("runs")));
        let settings = Arc::new(Settings::load(dir.join("settings.json")));
        let notices = Arc::new(Notices::native(settings.clone()));
        let runs = Runs::new(
            journal,
            clients.clone(),
            notices,
            dir.join("api.sock"),
            None,
        );
        let processes = Processes::new(clients.clone(), runs.clone());
        let engines = Engines::new(
            clients.clone(),
            runs.clone(),
            processes,
            runtime.handle().clone(),
        );
        let terminals = Terminals::new(clients.clone());
        let realtime = Realtime::new(
            &protocol::paths::session_name(origin, account),
            Arc::new(MemoryVault::new()),
        );
        let project_bridge = ProjectBridge::new(clients.clone());
        let remote = RemoteControl::new(
            dir,
            settings.clone(),
            clients.clone(),
            runs,
            terminals,
            engines,
            project_bridge,
            realtime,
            runtime.handle().clone(),
        );
        (remote, settings, clients)
    }

    /// Lets the host start `cli` as Claude in `folder`.
    #[cfg(unix)]
    pub(super) fn use_test_agent(remote: &RemoteControl, dir: &Path, folder: &Path, cli: PathBuf) {
        let environment = dir.join("environment.toml");
        std::fs::write(
            &environment,
            format!(
                "schema = 1\n[device]\nid = \"d\"\nname = \"Test\"\nkind = \"remote\"\n[sandbox]\napproval_policy = \"accept_edits\"\nallowed_folders = [{:?}]\n",
                folder.to_string_lossy()
            ),
        )
        .unwrap();
        remote.set_environment_path(Some(environment));
        remote.set_binary_override(Some(cli));
        remote
            .providers
            .set_test_statuses(vec![protocol::HostProviderStatus {
                id: "claude".into(),
                installed: true,
                version: Some("1.0.0".into()),
                auth_state: protocol::AuthState::SignedIn,
                checked_at_ms: now_ms(),
                setup_hint: None,
            }]);
    }

    /// What the host sends next. A stream is paced, so its frames come a moment later.
    pub(super) fn next_frame(
        runtime: &tokio::runtime::Runtime,
        frames: &mut mpsc::UnboundedReceiver<String>,
    ) -> Value {
        let wait = std::time::Duration::from_secs(5);
        let frame = runtime
            .block_on(async { tokio::time::timeout(wait, frames.recv()).await })
            .expect("nothing was sent")
            .unwrap();
        serde_json::from_str(&frame).unwrap()
    }

    pub(super) fn signed_frame(
        key: &ProofKey,
        request_id: &str,
        from_device_id: &str,
        target: &str,
        op: &str,
        args: Value,
    ) -> Value {
        let args_bytes = compact_args(&args);
        let proof = key
            .host_proof(&session::HostRequest {
                request_id,
                target_device_id: target,
                op,
                args: &args_bytes,
                issued_at: now_secs(),
            })
            .unwrap();
        json!({
            "type": "host.request",
            "request_id": request_id,
            "from_device_id": from_device_id,
            "from_jkt": key.thumbprint(),
            "op": op,
            "args": args,
            "proof": proof,
        })
    }

    #[test]
    fn remote_control_enforces_two_factor_proof_replay_tofu_and_audit() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (remote, settings, _clients, mut rx) = harness(dir.path(), &runtime);
        remote.send_hello();
        let hello: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(hello["remote_control"], false);
        let phone = ProofKey::generate().unwrap();

        let term_no_2fa = signed_frame(
            &phone,
            "req_0123456789abcde0",
            "dev-phone",
            "dev-computer",
            "terminal.list",
            json!({}),
        );
        remote.handle_frame(&term_no_2fa);
        let denied: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(denied["error"]["code"], "remote_control_off");
        settings
            .apply(protocol::HostSettingsPatch {
                remote_control: Some(true),
                ..Default::default()
            })
            .unwrap();
        remote.handle_frame(&term_no_2fa);
        let reply: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(reply["ok"], false);
        assert_eq!(reply["error"]["code"], "two_factor_required");

        let mut term_with_2fa = signed_frame(
            &phone,
            "req_0123456789abcde1",
            "dev-phone",
            "dev-computer",
            "terminal.list",
            json!({}),
        );
        term_with_2fa["two_factor_verified"] = json!(true);
        remote.handle_frame(&term_with_2fa);
        let reply: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(reply["ok"], true);

        let req = signed_frame(
            &phone,
            "req_0123456789abcdef",
            "dev-phone",
            "dev-computer",
            "status.get",
            json!({}),
        );
        remote.handle_frame(&req);
        let reply: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(reply["ok"], true);

        remote.handle_frame(&req);
        let replay: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(replay["ok"], false);
        assert_eq!(replay["error"]["code"], "invalid_proof");

        let other_phone = ProofKey::generate().unwrap();
        let changed = signed_frame(
            &other_phone,
            "req_abcdef0123456789",
            "dev-phone",
            "dev-computer",
            "status.get",
            json!({}),
        );
        remote.handle_frame(&changed);
        let refused: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(refused["ok"], false);
        assert_eq!(refused["error"]["code"], "device_key_changed");

        remote
            .trust("dev-phone".to_owned(), other_phone.thumbprint().to_owned())
            .unwrap();
        let allowed = signed_frame(
            &other_phone,
            "req_fedcba9876543210",
            "dev-phone",
            "dev-computer",
            "status.get",
            json!({}),
        );
        remote.handle_frame(&allowed);
        let ok: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(ok["ok"], true);

        let mut secret_input = signed_frame(
            &other_phone,
            "req_1122334455667788",
            "dev-phone",
            "dev-computer",
            "terminal.input",
            json!({ "id": "t1", "data": "super-secret-password\n" }),
        );
        secret_input["two_factor_verified"] = json!(true);
        remote.handle_frame(&secret_input);
        let _ = rx.try_recv().unwrap();
        let audit = remote.audit(20);
        assert!(audit.len() >= 5);
        assert!(audit[0].subject.contains("input, 22 bytes"));
        assert!(!audit[0].subject.contains("super-secret-password"));

        let mut traversal = signed_frame(
            &other_phone,
            "req_9988776655443322",
            "dev-phone",
            "dev-computer",
            "folder.read",
            json!({ "path": "/etc/../etc/passwd" }),
        );
        traversal["two_factor_verified"] = json!(true);
        remote.handle_frame(&traversal);
        let denied: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!(denied["ok"], false);
        assert_eq!(denied["error"]["code"], "denied");
    }

    #[test]
    fn host_subscribe_streams_live_events_and_closes_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (remote, settings, clients, mut rx) = harness(dir.path(), &runtime);
        settings
            .apply(HostSettingsPatch {
                remote_control: Some(true),
                ..Default::default()
            })
            .unwrap();
        let phone = ProofKey::generate().unwrap();
        let sub = signed_frame(
            &phone,
            "req_sub_0123456789ab",
            "dev-phone",
            "dev-computer",
            "host.subscribe",
            json!({}),
        );
        remote.handle_frame(&sub);
        let answer: Value = next_frame(&runtime, &mut rx);
        assert_eq!(answer["ok"], true);
        let stream_id = answer["stream_id"].as_str().unwrap().to_owned();
        assert!(stream_id.starts_with("str_"));
        assert_eq!(answer["result"]["status"]["remote_control"], true);

        clients.broadcast(HostEvent::RunsChanged {
            running: 2,
            waiting: 1,
        });
        let streamed: Value = next_frame(&runtime, &mut rx);
        assert_eq!(streamed["type"], "host.stream");
        assert_eq!(streamed["stream_id"], stream_id);
        assert_eq!(streamed["seq"], 1);
        assert_eq!(streamed["data"]["event"], "runs.changed");
        assert_eq!(streamed["data"]["running"], 2);
        assert_eq!(streamed["data"]["waiting"], 1);

        remote.handle_frame(&json!({
            "type": "host.stream_close",
            "stream_id": stream_id,
        }));
        clients.broadcast(HostEvent::RunsChanged {
            running: 0,
            waiting: 0,
        });
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_file_too_large_for_one_frame_arrives_whole_in_pieces() {
        let dir = tempfile::tempdir().unwrap();
        let folder = std::fs::canonicalize(dir.path()).unwrap();
        let text = "é<tag> & more\n".repeat(9_000);
        std::fs::write(folder.join("big.txt"), &text).unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (remote, settings, _clients, mut rx) = harness(dir.path(), &runtime);
        #[cfg(unix)]
        use_test_agent(&remote, dir.path(), &folder, folder.join("unused"));
        settings
            .apply(HostSettingsPatch {
                remote_control: Some(true),
                ..Default::default()
            })
            .unwrap();
        let mut ask = signed_frame(
            &ProofKey::generate().unwrap(),
            "req_big_0123456789ab",
            "dev-phone",
            "dev-computer",
            "folder.read",
            json!({ "path": folder.join("big.txt") }),
        );
        ask["two_factor_verified"] = json!(true);
        remote.handle_frame(&ask);
        let answer = next_frame(&runtime, &mut rx);
        assert_eq!(answer["result"], json!({ "in_pieces": true }));
        let mut whole = Vec::new();
        for seq in 1.. {
            let frame = next_frame(&runtime, &mut rx);
            assert_eq!(frame["stream_id"], answer["stream_id"]);
            if frame["type"] == "host.stream_close" {
                break;
            }
            assert_eq!(frame["seq"], seq);
            assert!(frame.to_string().len() < 7_000);
            let data = frame["data"]["data"].as_str().unwrap();
            whole.extend(
                base64::engine::general_purpose::STANDARD
                    .decode(data)
                    .unwrap(),
            );
        }
        let result: Value = serde_json::from_slice(&whole).unwrap();
        assert_eq!(result["text"], text);
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(lock(&remote.streams).is_empty());
    }

    #[test]
    fn approval_policy_normalizes_snake_case_and_caps_at_host_ceiling() {
        assert_eq!(
            normalize_and_cap_approval_policy(Some("accept_edits"), "accept_edits").unwrap(),
            engine::modes::MistyMode::AcceptEdits
        );
        assert_eq!(
            normalize_and_cap_approval_policy(Some("full_access"), "accept_edits").unwrap(),
            engine::modes::MistyMode::AcceptEdits
        );
        assert_eq!(
            normalize_and_cap_approval_policy(Some("full_access"), "full_access").unwrap(),
            engine::modes::MistyMode::FullAccess
        );
        assert_eq!(
            normalize_and_cap_approval_policy(None, "supervised").unwrap(),
            engine::modes::MistyMode::Supervised
        );
        assert!(normalize_and_cap_approval_policy(Some("yolo"), "accept_edits").is_err());
    }

    #[test]
    fn host_subscribe_streams_structured_engine_events_separately_from_terminal_events() {
        let dir = tempfile::tempdir().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (remote, settings, clients, mut rx) = harness(dir.path(), &runtime);
        settings
            .apply(HostSettingsPatch {
                remote_control: Some(true),
                ..Default::default()
            })
            .unwrap();
        let phone = ProofKey::generate().unwrap();
        let sub = signed_frame(
            &phone,
            "req_eng_sub_0123456789",
            "dev-phone",
            "dev-computer",
            "host.subscribe",
            json!({}),
        );
        remote.handle_frame(&sub);
        let answer: Value = next_frame(&runtime, &mut rx);
        assert_eq!(answer["ok"], true);
        let stream_id = answer["stream_id"].as_str().unwrap().to_owned();

        clients.broadcast(HostEvent::EngineOutput {
            session: "sess-1".into(),
            seq: 1,
            output: json!({"type": "turn_updated", "turn": "t1"}).to_string(),
        });
        clients.broadcast(HostEvent::EngineGate {
            session: "sess-1".into(),
            ask: 7,
            gate: json!({"tool": "Bash"}).to_string(),
        });
        clients.broadcast(HostEvent::EngineGranted {
            session: "sess-1".into(),
            grant: json!({"scope": "thread"}).to_string(),
        });
        clients.broadcast(HostEvent::TerminalClosed {
            id: "term-1".into(),
            code: Some(0),
        });
        clients.broadcast(HostEvent::EngineClosed {
            session: "sess-1".into(),
        });

        let ev1: Value = next_frame(&runtime, &mut rx);
        assert_eq!(ev1["stream_id"], stream_id);
        assert_eq!(ev1["seq"], 1);
        assert_eq!(ev1["data"]["event"], "engine.output");
        assert_eq!(ev1["data"]["session"], "sess-1");
        assert_eq!(ev1["data"]["engine_seq"], 1);
        assert_eq!(ev1["data"]["output"]["type"], "turn_updated");

        let ev2: Value = next_frame(&runtime, &mut rx);
        assert_eq!(ev2["seq"], 2);
        assert_eq!(ev2["data"]["event"], "engine.gate");
        assert_eq!(ev2["data"]["ask"], 7);
        assert_eq!(ev2["data"]["gate"]["tool"], "Bash");

        let ev3: Value = next_frame(&runtime, &mut rx);
        assert_eq!(ev3["seq"], 3);
        assert_eq!(ev3["data"]["event"], "engine.granted");
        assert_eq!(ev3["data"]["grant"]["scope"], "thread");

        let ev4: Value = next_frame(&runtime, &mut rx);
        assert_eq!(ev4["seq"], 4);
        assert_eq!(ev4["data"]["event"], "terminal.closed");
        assert_eq!(ev4["data"]["id"], "term-1");

        let ev5: Value = next_frame(&runtime, &mut rx);
        assert_eq!(ev5["seq"], 5);
        assert_eq!(ev5["data"]["event"], "engine.closed");
        assert_eq!(ev5["data"]["session"], "sess-1");
    }

    #[cfg(unix)]
    #[test]
    fn a_schedule_runs_its_bot_and_keeps_the_answer_with_misty_closed() {
        use std::os::unix::fs::PermissionsExt;
        use std::time::Duration;
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("work");
        std::fs::create_dir_all(&folder).unwrap();
        let folder = std::fs::canonicalize(&folder).unwrap();
        let cli = dir.path().join("fake-claude");
        std::fs::write(
            &cli,
            r#"#!/bin/sh
read line
printf '%s' "$line" > "$PWD/heard.json"
echo '{"type":"system","subtype":"init","session_id":"s","model":"haiku","tools":[],"mcp_servers":[]}'
echo '{"type":"assistant","message":{"id":"m1","role":"assistant","content":[{"type":"text","text":"The build is green."}]}}'
echo '{"type":"result","subtype":"success","is_error":false,"result":"The build is green.","session_id":"s","usage":{"input_tokens":1,"output_tokens":1}}'
cat > /dev/null
"#,
        )
        .unwrap();
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o755)).unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (remote, _settings, _clients, _rx) = harness(dir.path(), &runtime);
        use_test_agent(&remote, dir.path(), &folder, cli);
        let schedule = serde_json::from_value(json!({
            "id": "sched_1", "bot_id": "bot_1", "name": "Build", "prompt": "Check the build",
            "cron": "0 9 * * *", "timezone": "UTC",
            "setup": { "session_id": "sess_1", "provider": "claude", "location": folder },
        }))
        .unwrap();
        remote.bot_worker.upsert_schedule(schedule).unwrap();
        let due = remote.bot_worker.take_run_now("sched_1").unwrap();
        remote.run_scheduled(due);
        let began = std::time::Instant::now();
        let run = loop {
            let run = remote.bot_worker.snapshot(None)["scheduled_runs"][0].clone();
            if run["outcome"] != "running" {
                break run;
            }
            assert!(
                began.elapsed() < Duration::from_secs(20),
                "the run never ended"
            );
            std::thread::sleep(Duration::from_millis(50));
        };
        assert_eq!(run["outcome"], "completed", "{run}");
        assert_eq!(run["reply"], "The build is green.");
        let heard = std::fs::read_to_string(folder.join("heard.json")).unwrap();
        assert!(heard.contains("Check the build"), "{heard}");
    }

    #[cfg(unix)]
    #[test]
    fn remote_turn_start_and_answer_lifecycle_idempotency_and_replay_protection() {
        use std::os::unix::fs::PermissionsExt;
        use std::time::Duration;

        let dir = tempfile::tempdir().unwrap();
        let granted = dir.path().join("granted-work");
        let ungranted = dir.path().join("ungranted-work");
        std::fs::create_dir_all(&granted).unwrap();
        std::fs::create_dir_all(&ungranted).unwrap();

        // Fake Claude CLI that emits an approval request and waits for an answer.
        let fake_bin = dir.path().join("fake-claude");
        std::fs::write(
            &fake_bin,
            r#"#!/bin/sh
read line
printf '%s\n' "$line" >> "$PWD/received_turns.log"
echo '{"type":"system","subtype":"init","session_id":"sess-remote","model":"haiku","tools":[],"mcp_servers":[]}'
echo '{"type":"control_request","request_id":"ask-1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"echo hi","description":"Echo"},"tool_use_id":"toolu_1","display_name":"Bash"}}'
read answer
printf '%s\n' "$answer" > "$PWD/answered.log"
echo '{"type":"result","subtype":"success","is_error":false,"result":"done","session_id":"sess-remote","usage":{"input_tokens":1,"output_tokens":1}}'
cat > /dev/null
"#,
        )
        .unwrap();
        std::fs::set_permissions(&fake_bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        // Persist granted folder in environment.toml on a fresh host (no open terminals).
        let env_toml = dir.path().join("environment.toml");
        let granted_canon = std::fs::canonicalize(&granted).unwrap();
        std::fs::write(
            &env_toml,
            format!(
                "schema = 1\n[device]\nid = \"dev-1\"\nname = \"Test\"\nkind = \"remote\"\n[sandbox]\napproval_policy = \"accept_edits\"\nallowed_folders = [{:?}]\n",
                granted_canon.to_string_lossy()
            ),
        )
        .unwrap();

        let runtime = tokio::runtime::Runtime::new().unwrap();
        let (remote, settings, _clients, mut rx) = harness(dir.path(), &runtime);
        remote.set_environment_path(Some(env_toml));
        remote.set_binary_override(Some(fake_bin));
        remote
            .providers
            .set_test_statuses(vec![protocol::HostProviderStatus {
                id: "claude".into(),
                installed: true,
                version: Some("1.0.0".into()),
                auth_state: protocol::AuthState::SignedIn,
                checked_at_ms: now_ms(),
                setup_hint: None,
            }]);
        settings
            .apply(HostSettingsPatch {
                remote_control: Some(true),
                ..Default::default()
            })
            .unwrap();

        // Fresh host picks up granted folder from environment.toml even with no open terminals.
        assert!(remote.authorized_roots().contains(&granted_canon));

        let phone = ProofKey::generate().unwrap();
        let recv_reply = |rx: &mut mpsc::UnboundedReceiver<String>| -> Value {
            runtime
                .block_on(async { tokio::time::timeout(Duration::from_secs(10), rx.recv()).await })
                .expect("timed out waiting for host.answer")
                .expect("channel closed")
                .parse::<Value>()
                .unwrap()
        };

        // 1. Ungranted folder is rejected cleanly (no silent fallback).
        let mut bad_folder = signed_frame(
            &phone,
            "req_bad_folder_00001",
            "dev-phone",
            "dev-computer",
            "remote.turn.start",
            json!({
                "request_id": "idem-bad",
                "session": "remote-sess-1",
                "provider": "claude",
                "location": ungranted.to_string_lossy(),
                "prompt": "hello",
            }),
        );
        bad_folder["two_factor_verified"] = json!(true);
        remote.handle_frame(&bad_folder);
        let denied = recv_reply(&mut rx);
        assert_eq!(denied["ok"], false);
        assert_eq!(denied["error"]["code"], "denied");

        // 2. Valid remote.turn.start opens session, sends valid TurnInput, and returns structured ack.
        let mut start_req = signed_frame(
            &phone,
            "req_start_0000000001",
            "dev-phone",
            "dev-computer",
            "remote.turn.start",
            json!({
                "request_id": "idem-turn-1",
                "session": "remote-sess-1",
                "run_id": "run-remote-1",
                "provider": "claude",
                "location": granted_canon.to_string_lossy(),
                "approval_policy": "accept_edits",
                "prompt": "say hello",
            }),
        );
        start_req["two_factor_verified"] = json!(true);
        remote.handle_frame(&start_req);
        let ack = recv_reply(&mut rx);
        assert_eq!(ack["ok"], true, "unexpected reply: {ack}");
        assert_eq!(ack["result"]["accepted"], true);
        assert_eq!(ack["result"]["session"], "remote-sess-1");
        assert_eq!(ack["result"]["run_id"], "run-remote-1");
        assert_eq!(ack["result"]["request_id"], "idem-turn-1");
        assert_eq!(ack["result"]["outcome"], "started");

        // 3. Identical retry with same request_id returns original ack without duplicate turn.
        let mut replay_req = signed_frame(
            &phone,
            "req_start_0000000002",
            "dev-phone",
            "dev-computer",
            "remote.turn.start",
            json!({
                "request_id": "idem-turn-1",
                "session": "remote-sess-1",
                "run_id": "run-remote-1",
                "provider": "claude",
                "location": granted_canon.to_string_lossy(),
                "prompt": "say hello",
            }),
        );
        replay_req["two_factor_verified"] = json!(true);
        remote.handle_frame(&replay_req);
        let replayed = recv_reply(&mut rx);
        assert_eq!(replayed["ok"], true);
        assert_eq!(replayed["result"]["accepted"], true);
        assert_eq!(replayed["result"]["run_id"], "run-remote-1");
        assert_eq!(replayed["result"]["request_id"], "idem-turn-1");

        // 4. Conflicting prompt for existing request_id returns explicit `request_conflict`.
        let mut conflict_req = signed_frame(
            &phone,
            "req_start_0000000003",
            "dev-phone",
            "dev-computer",
            "remote.turn.start",
            json!({
                "request_id": "idem-turn-1",
                "session": "remote-sess-1",
                "provider": "claude",
                "location": granted_canon.to_string_lossy(),
                "prompt": "DIFFERENT PROMPT",
            }),
        );
        conflict_req["two_factor_verified"] = json!(true);
        remote.handle_frame(&conflict_req);
        let conflict = recv_reply(&mut rx);
        assert_eq!(conflict["ok"], false);
        assert_eq!(conflict["error"]["code"], "request_conflict");

        // Wait briefly for the fake engine to emit the waiting approval request.
        let ask_id = {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                if let Some(info) = remote.engines.session_info("remote-sess-1") {
                    if let Some(first) = info.waiting.first() {
                        break first.clone();
                    }
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "fake engine never emitted waiting approval request"
                );
                std::thread::sleep(Duration::from_millis(25));
            }
        };

        // 5. Invalid answer payload is rejected cleanly.
        let mut bad_ans = signed_frame(
            &phone,
            "req_ans_bad_00000001",
            "dev-phone",
            "dev-computer",
            "remote.turn.answer",
            json!({
                "session": "remote-sess-1",
                "request_id": ask_id,
                "answer": { "kind": "approval", "answer": { "decision": "not_a_real_decision" } },
            }),
        );
        bad_ans["two_factor_verified"] = json!(true);
        remote.handle_frame(&bad_ans);
        let bad_ans_reply = recv_reply(&mut rx);
        assert_eq!(bad_ans_reply["ok"], false);
        assert_eq!(bad_ans_reply["error"]["code"], "invalid");

        // 6. Valid canonical RequestAnswer succeeds.
        let mut good_ans = signed_frame(
            &phone,
            "req_ans_ok_000000001",
            "dev-phone",
            "dev-computer",
            "remote.turn.answer",
            json!({
                "session": "remote-sess-1",
                "request_id": ask_id,
                "answer": { "kind": "approval", "answer": { "decision": "allow_once" } },
            }),
        );
        good_ans["two_factor_verified"] = json!(true);
        remote.handle_frame(&good_ans);
        let good_ans_reply = recv_reply(&mut rx);
        assert_eq!(
            good_ans_reply["ok"], true,
            "unexpected answer reply: {good_ans_reply}"
        );

        // 7. Replaying the same approval decision is rejected with `already_answered`.
        let mut dup_ans = signed_frame(
            &phone,
            "req_ans_dup_00000001",
            "dev-phone",
            "dev-computer",
            "remote.turn.answer",
            json!({
                "session": "remote-sess-1",
                "request_id": ask_id,
                "answer": { "kind": "approval", "answer": { "decision": "allow_once" } },
            }),
        );
        dup_ans["two_factor_verified"] = json!(true);
        remote.handle_frame(&dup_ans);
        let dup_ans_reply = recv_reply(&mut rx);
        assert_eq!(dup_ans_reply["ok"], false);
        assert_eq!(dup_ans_reply["error"]["code"], "already_answered");

        // Verify audit subjects for both remote.turn.start and remote.turn.answer.
        let audit = remote.audit(20);
        assert!(audit
            .iter()
            .any(|e| e.op == "remote.turn.start" && e.subject == "remote-sess-1"));
        assert!(audit
            .iter()
            .any(|e| e.op == "remote.turn.answer" && e.subject == "remote-sess-1"));

        // Clean up the engine session so child processes exit cleanly.
        runtime
            .block_on(remote.engines.close("remote-sess-1"))
            .unwrap();
    }
}
