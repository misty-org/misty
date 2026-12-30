pub mod agy;
pub mod client_policy;
pub mod consent;
pub mod flavor;
mod gemini;
pub mod grok;
mod omp;
pub mod rpc;
pub mod translate;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{oneshot, watch};

use crate::engine::adapter::{
    AdapterError, Applied, EngineAdapter, EngineSession, ForkInput, InterruptError, NativeSession,
    OpenSession, RequestAnswer, RollbackTarget, RuntimePolicy, Selection, Snapshot, SteerError,
    SteerInput, TurnInput,
};
use crate::engine::approvals::may_steer_or_stop;
use crate::engine::capabilities::{acp_mode_ids, Capabilities};
use crate::engine::engine::{AcpFlavor, EngineKind};
use crate::engine::gate::{GateVerdict, SharedGate};
use crate::engine::ids::{RequestId, TurnId};
use crate::engine::modes::{self, ModeSupport, NativeMode};
use crate::engine::output::{EngineOutput, McpReport, McpServerStatus, OutputSink};
use crate::engine::transport::{CommandSpec, ProcessControl, Spawner, Stdin};
use misty_core::clock::now_ms;

use flavor::Flavor;
use translate::{Effect, State, Stop};

pub const INTERRUPT_TIMEOUT: Duration = Duration::from_secs(10);
pub const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
pub const INITIALIZE_TIMEOUT: Duration = Duration::from_secs(30);
pub const SESSION_NEW_TIMEOUT: Duration = Duration::from_secs(120);
pub const SESSION_LOAD_TIMEOUT: Duration = Duration::from_secs(60);
pub const CALL_TIMEOUT: Duration = Duration::from_secs(30);
pub const STEER_RPC_TIMEOUT: Duration = Duration::from_secs(5);

pub type Observer = Arc<dyn Fn(&Value) + Send + Sync>;

pub fn needs_own_turn(text: &str) -> bool {
    let text = text.trim_start();
    text.starts_with('/') && !text.starts_with("//")
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Clone)]
pub struct AcpAdapter {
    kind: EngineKind,
    spawner: Arc<dyn Spawner>,
    gate: SharedGate,
    observer: Option<Observer>,
    interrupt_timeout: Duration,
    writable: Vec<PathBuf>,
}

impl AcpAdapter {
    pub fn new(flavor: AcpFlavor, spawner: Arc<dyn Spawner>, gate: SharedGate) -> Self {
        Self {
            kind: EngineKind::Acp(flavor),
            spawner,
            gate,
            observer: None,
            interrupt_timeout: INTERRUPT_TIMEOUT,
            writable: Vec::new(),
        }
    }

    pub fn with_writable(mut self, folders: Vec<PathBuf>) -> Self {
        self.writable = folders;
        self
    }

    pub fn with_observer(mut self, observer: Observer) -> Self {
        self.observer = Some(observer);
        self
    }

    pub fn with_interrupt_timeout(mut self, timeout: Duration) -> Self {
        self.interrupt_timeout = timeout;
        self
    }

    fn flavor(&self) -> Flavor {
        match self.kind {
            EngineKind::Acp(flavor) => Flavor(flavor),
            _ => Flavor(AcpFlavor::Generic),
        }
    }

    pub fn open(&self, input: OpenSession, out: OutputSink) -> AcpSession {
        let native = input
            .resume
            .as_ref()
            .map(|native| native.session_id.clone());
        let mut roots = vec![input.folder.clone()];
        for dir in &input.extra_dirs {
            let dir = if dir.is_absolute() {
                dir.clone()
            } else {
                input.folder.join(dir)
            };
            if !roots.contains(&dir) {
                roots.push(dir);
            }
        }
        let mut write_roots = vec![input.folder.clone()];
        for dir in &self.writable {
            let dir = if dir.is_absolute() {
                dir.clone()
            } else {
                input.folder.join(dir)
            };
            if !write_roots.contains(&dir) {
                write_roots.push(dir);
            }
        }
        let (ended, _) = watch::channel(0u64);
        let caps = Capabilities::for_engine(self.kind);
        let mut state = State::new(self.kind, self.flavor(), input.thread.clone(), native);
        state.set_folder(input.folder.clone());
        let shared = Arc::new(Shared {
            kind: self.kind,
            flavor: self.flavor(),
            out,
            spawner: Arc::clone(&self.spawner),
            gate: Arc::clone(&self.gate),
            observer: self.observer.clone(),
            interrupt_timeout: self.interrupt_timeout,
            roots,
            write_roots,
            state: Mutex::new(state),
            launch: Mutex::new(Launch {
                open: input,
                relaunch: false,
            }),
            proc: tokio::sync::Mutex::new(None),
            waiters: Mutex::new(HashMap::new()),
            prompt: Mutex::new(None),
            steer_lock: tokio::sync::Mutex::new(()),
            steer_pause: Mutex::new(None),
            steer_rpc_supported: Mutex::new(None),
            steer_advertised: Mutex::new(false),
            next_id: AtomicU64::new(0),
            generation: AtomicU64::new(0),
            caps: Mutex::new(caps),
            acp_modes: Mutex::new(Vec::new()),
            options: Mutex::new(Value::Null),
            plan_on: Mutex::new(HashMap::new()),
            ended,
        });
        AcpSession { shared, caps }
    }
}

impl EngineAdapter for AcpAdapter {
    fn engine(&self) -> EngineKind {
        self.kind
    }

    fn static_capabilities(&self) -> Capabilities {
        Capabilities::for_engine(self.kind)
    }

    fn modes(&self, caps: &Capabilities, sandboxed: bool) -> ModeSupport {
        modes::support(self.kind, caps, sandboxed, &[])
    }

    fn needs_own_turn(&self, text: &str) -> bool {
        needs_own_turn(text)
    }

    fn open_session<'a>(
        &'a self,
        input: OpenSession,
        out: OutputSink,
    ) -> BoxFuture<'a, Result<Box<dyn EngineSession>, AdapterError>> {
        let session = self.open(input, out);
        Box::pin(async move { Ok(Box::new(session) as Box<dyn EngineSession>) })
    }
}

struct Launch {
    open: OpenSession,
    relaunch: bool,
}

struct Proc {
    stdin: Option<Stdin>,
    control: Arc<dyn ProcessControl>,
    generation: u64,
    reader: tokio::task::JoinHandle<()>,
    session: String,
    native: Option<NativeMode>,
}

type Waiter = oneshot::Sender<Result<Value, rpc::RpcError>>;

pub(super) enum SteerPause {
    Paused,
    Stopped,
}

struct Shared {
    kind: EngineKind,
    flavor: Flavor,
    out: OutputSink,
    spawner: Arc<dyn Spawner>,
    gate: SharedGate,
    observer: Option<Observer>,
    interrupt_timeout: Duration,
    roots: Vec<PathBuf>,
    write_roots: Vec<PathBuf>,
    state: Mutex<State>,
    launch: Mutex<Launch>,
    proc: tokio::sync::Mutex<Option<Proc>>,
    waiters: Mutex<HashMap<String, Waiter>>,
    prompt: Mutex<Option<String>>,
    steer_lock: tokio::sync::Mutex<()>,
    steer_pause: Mutex<Option<oneshot::Sender<SteerPause>>>,
    steer_rpc_supported: Mutex<Option<bool>>,
    steer_advertised: Mutex<bool>,
    next_id: AtomicU64,
    generation: AtomicU64,
    caps: Mutex<Capabilities>,
    acp_modes: Mutex<Vec<String>>,
    options: Mutex<Value>,
    plan_on: Mutex<HashMap<String, bool>>,
    ended: watch::Sender<u64>,
}

impl Shared {
    pub(super) fn cancel_steer_pause(&self) {
        if let Some(tx) = lock(&self.steer_pause).take() {
            let _ = tx.send(SteerPause::Stopped);
        }
    }

    fn emit(&self, outputs: Vec<EngineOutput>) {
        let terminal = outputs
            .iter()
            .any(|output| matches!(output, EngineOutput::Terminal(_)));
        for output in outputs {
            (self.out)(output);
        }
        if terminal {
            self.ended.send_modify(|count| *count += 1);
        }
    }

    fn state<R>(&self, change: impl FnOnce(&mut State) -> R) -> R {
        change(&mut lock(&self.state))
    }

    async fn write_line(&self, line: String) -> Result<(), String> {
        let mut proc = self.proc.lock().await;
        let stdin = proc
            .as_mut()
            .and_then(|proc| proc.stdin.as_mut())
            .ok_or_else(|| "the engine is not running".to_owned())?;
        stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|error| error.to_string())?;
        stdin
            .write_all(b"\n")
            .await
            .map_err(|error| error.to_string())?;
        stdin.flush().await.map_err(|error| error.to_string())
    }

    fn next_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::SeqCst) + 1
    }

    async fn call(
        &self,
        method: &str,
        params: Value,
        wait: Duration,
    ) -> Result<Value, AdapterError> {
        let id = self.next_id();
        let (send, receive) = oneshot::channel();
        lock(&self.waiters).insert(id.to_string(), send);
        if let Err(error) = self.write_line(rpc::request(id, method, params)).await {
            lock(&self.waiters).remove(&id.to_string());
            return Err(AdapterError::Transport(error));
        }
        match tokio::time::timeout(wait, receive).await {
            Ok(Ok(Ok(value))) => Ok(value),
            Ok(Ok(Err(error))) => Err(AdapterError::Protocol(format!(
                "{method}: {}",
                error.message
            ))),
            Ok(Err(_)) => Err(AdapterError::SessionStopped),
            Err(_) => {
                lock(&self.waiters).remove(&id.to_string());
                Err(AdapterError::Transport(format!("{method} got no answer")))
            }
        }
    }

    async fn notify(&self, method: &str, params: Value) -> Result<(), String> {
        self.write_line(rpc::notification(method, params)).await
    }
}

fn run_effects(shared: &Arc<Shared>, effects: Vec<Effect>) {
    let mut outputs = Vec::new();
    for effect in effects {
        match effect {
            Effect::Out(output) => outputs.push(output),
            Effect::Write(line) => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    let _ = shared.write_line(line).await;
                });
            }
            Effect::Gate { native, ask } => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    let call = ask.input.clone();
                    let verdict = by_mode(&shared, &call, shared.gate.decide(ask).await);
                    let effects =
                        shared.state(|state| state.gate_result(&native, verdict, now_ms()));
                    run_effects(&shared, effects);
                });
            }
            Effect::Granted(grant) => shared.gate.granted(grant),
            Effect::CancelPrompt => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    send_cancel(&shared).await;
                });
            }
            Effect::FsWrite { id, params } => {
                let line = match client_policy::fs_write(&shared.write_roots, &params) {
                    Ok(result) => rpc::result(&id, result),
                    Err(message) => rpc::error(&id, rpc::INVALID_PARAMS, &message),
                };
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    let _ = shared.write_line(line).await;
                });
            }
        }
    }
    shared.emit(outputs);
}

async fn send_cancel(shared: &Arc<Shared>) {
    let session = shared
        .proc
        .lock()
        .await
        .as_ref()
        .map(|proc| proc.session.clone());
    if let Some(session) = session.filter(|session| !session.is_empty()) {
        let _ = shared
            .notify("session/cancel", json!({ "sessionId": session }))
            .await;
    }
    let effects = shared.state(|state| state.cancel_pending(now_ms()));
    run_effects(shared, effects);
}

/// Answers for the person where the mode they chose already does. A refusal always stands.
fn by_mode(shared: &Shared, call: &Value, verdict: GateVerdict) -> GateVerdict {
    if verdict != GateVerdict::Ask {
        return verdict;
    }
    let (policy, boxed) = {
        let launch = lock(&shared.launch);
        let boxed = shared.kind == EngineKind::GROK && grok::is_sandboxed(&launch.open.args);
        (launch.open.policy.clone(), boxed)
    };
    // Grok has no mode of its own for edits, so one a Bot starts in the sandbox gets Misty's answer.
    let mode = if boxed {
        policy.mode()
    } else if consent::misty_decides(shared.flavor.0) {
        support_of(shared, &policy).resolve(Some(policy.mode()))
    } else {
        return verdict;
    };
    client_policy::verdict_by_mode(call, &shared.write_roots, mode)
}

fn write_passes(shared: &Shared, params: &Value) -> bool {
    let own_note = |path: &str| crate::engine::memory_folder::is_note(&shared.roots, path);
    if params["path"].as_str().is_some_and(own_note) {
        return true;
    }
    let policy = lock(&shared.launch).open.policy.clone();
    match support_of(shared, &policy).resolve(Some(policy.mode())) {
        modes::MistyMode::FullAccess => true,
        // `MistyMode::Auto` routes file writes through `MistyGate` so `auto_judge::evaluate`,
        // hardcoded guardrails, and plain-word rules always run.
        modes::MistyMode::AcceptEdits => params["path"]
            .as_str()
            .is_some_and(|path| client_policy::confine(&shared.write_roots, path).is_ok()),
        _ => false,
    }
}

fn agent_request(shared: &Arc<Shared>, id: Value, method: &str, params: &Value) {
    if shared.kind == EngineKind::GEMINI && !gemini::valid_request(shared, method, params) {
        let refusal = rpc::error(&id, rpc::INVALID_REQUEST, "Unexpected Gemini CLI request.");
        return run_effects(shared, vec![Effect::Write(refusal)]);
    }
    let effects = match method {
        "fs/read_text_file" => vec![Effect::Write(
            match client_policy::fs_read(&shared.roots, params) {
                Ok(result) => rpc::result(&id, result),
                Err(message) => rpc::error(&id, rpc::INVALID_PARAMS, &message),
            },
        )],
        "fs/write_text_file" => {
            let passes = write_passes(shared, params);
            shared.state(|state| state.on_fs_write(&id, params, passes))
        }
        _ => shared.state(|state| state.on_agent_request(&id, method, params, now_ms())),
    };
    run_effects(shared, effects);
}

async fn read_output(
    shared: Arc<Shared>,
    stdout: crate::engine::transport::Stdout,
    control: Arc<dyn ProcessControl>,
    generation: u64,
) {
    let mut lines = BufReader::new(stdout).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let trimmed = line.trim();
        if shared.kind == EngineKind::GEMINI && gemini::sign_in_required(trimmed) {
            gemini::refuse_sign_in(&shared, generation);
            control.kill().await;
            break;
        }
        let Ok(mut value) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if shared.kind == EngineKind::GEMINI {
            gemini::sanitize_response(&mut value);
        }
        if let Some(observer) = shared.observer.as_ref() {
            observer(&value);
        }
        match rpc::parse(&value) {
            rpc::Line::Response { id, result } => {
                let key = rpc::id_key(&id);
                let prompt = {
                    let mut prompt = lock(&shared.prompt);
                    if prompt.as_deref() == Some(key.as_str()) {
                        prompt.take()
                    } else {
                        None
                    }
                };
                if prompt.is_some() {
                    let fatal_err =
                        matches!(&result, Err(err) if err.code == 401 || err.code == 429);
                    let paused_for_steer =
                        !fatal_err && shared.state(|state| state.stop() == Some(Stop::Steer));
                    if paused_for_steer {
                        let outputs =
                            shared.state(|state| state.pause_for_steer(&result, now_ms()));
                        shared.emit(outputs);
                        if let Some(tx) = lock(&shared.steer_pause).take() {
                            let _ = tx.send(SteerPause::Paused);
                        }
                    } else {
                        let outputs = shared.state(|state| state.prompt_ended(result, now_ms()));
                        shared.emit(outputs);
                        shared.cancel_steer_pause();
                    }
                } else if let Some(waiter) = lock(&shared.waiters).remove(&key) {
                    let _ = waiter.send(result);
                }
            }
            rpc::Line::Notification { method, params } => {
                let effects =
                    shared.state(|state| state.on_notification(&method, &params, now_ms()));
                run_effects(&shared, effects);
            }
            rpc::Line::Request { id, method, params } => {
                agent_request(&shared, id, &method, &params);
            }
            rpc::Line::Other => {}
        }
    }
    let _ = control.wait().await;
    let current = {
        let mut proc = shared.proc.lock().await;
        match proc.as_ref() {
            Some(kept) if kept.generation == generation => {
                *proc = None;
                true
            }
            Some(_) => false,
            None => shared.generation.load(Ordering::SeqCst) == generation,
        }
    };
    if !current {
        return;
    }
    lock(&shared.waiters).clear();
    lock(&shared.prompt).take();
    shared.cancel_steer_pause();
    let outputs = shared.state(|state| state.process_ended(now_ms()));
    shared.emit(outputs);
}

fn support_of(shared: &Shared, policy: &RuntimePolicy) -> ModeSupport {
    let caps = *lock(&shared.caps);
    let acp_modes = lock(&shared.acp_modes).clone();
    modes::support(shared.kind, &caps, policy.sandboxed, &acp_modes)
}

fn native_mode(shared: &Shared, policy: &RuntimePolicy) -> Option<NativeMode> {
    let support = support_of(shared, policy);
    let resolved = support.resolve(Some(policy.mode()));
    // In Misty's Auto judge mode, keep the ACP CLI in its asking mode (`Supervised`) so it never
    // enters an autonomous CLI mode that bypasses `MistyGate` and `auto_judge::evaluate`.
    let mode_for_cli = if resolved == modes::MistyMode::Auto {
        modes::MistyMode::Supervised
    } else {
        resolved
    };
    let acp_modes = lock(&shared.acp_modes).clone();
    modes::native(shared.kind, mode_for_cli, &support, &acp_modes, &[])
}

fn command_of(shared: &Shared, open: &OpenSession, native: Option<&NativeMode>) -> CommandSpec {
    let mut env = open.env.clone();
    let args = match (shared.flavor.0, native) {
        (AcpFlavor::Gemini, _) => return gemini::command(open),
        (AcpFlavor::Grok, native) => {
            let always = matches!(
                native,
                Some(NativeMode::Grok {
                    always_approve: true,
                    ..
                })
            );
            env.extend(grok::env(always));
            grok::args(
                always,
                open.selection.model.as_deref(),
                open.selection.effort.as_deref(),
                &open.args,
            )
        }
        (AcpFlavor::Agy, native) => {
            let sandbox = matches!(native, Some(NativeMode::Agy { sandbox: true, .. }));
            agy::args(sandbox, &open.extra_dirs, &open.args)
        }
        (AcpFlavor::Generic, _) => open.args.clone(),
        (flavor, native) => {
            let asks = match native {
                Some(NativeMode::Asking { asks, .. }) => *asks,
                Some(NativeMode::Acp { mode_id }) => mode_id.as_deref() != Some("full-access"),
                _ => true,
            };
            consent::env(flavor, asks, &mut env);
            let command = shared.kind.command_spec(open.folder.clone(), &open.args);
            let mut args = command.args;
            args.extend(consent::args(flavor, asks));
            args
        }
    };
    CommandSpec {
        program: open.binary.clone(),
        args,
        env,
        cwd: open.folder.clone(),
    }
}

fn choices_of(result: &Value) -> (Option<String>, Option<String>) {
    let mut model = None;
    let mut effort = None;
    for option in result["configOptions"].as_array().into_iter().flatten() {
        let Some(value) = option["currentValue"]
            .as_str()
            .filter(|value| !value.is_empty())
        else {
            continue;
        };
        let id = option["id"].as_str().unwrap_or("");
        let category = option["category"].as_str().unwrap_or("");
        match (category, id) {
            ("model", _) | (_, "model") => model = model.or(Some(value.to_owned())),
            ("thought_level", _) | (_, "reasoning_effort" | "effort" | "thought_level") => {
                effort = effort.or(Some(value.to_owned()))
            }
            _ => {}
        }
    }
    (model, effort)
}

async fn attach(
    shared: &Arc<Shared>,
    open: &OpenSession,
    agent: &Value,
) -> Result<(String, Value, bool), AdapterError> {
    let cwd = open.folder.to_string_lossy().into_owned();
    let servers = client_policy::mcp_servers(&open.mcp, agent);
    let known = shared.state(|state| state.native_session().map(str::to_owned));
    if shared.kind == EngineKind::GEMINI {
        return gemini::attach(shared, open, agent, servers, known).await;
    }
    let can_resume = lock(&shared.caps).turns.supports_native_resume;
    if let Some(session) = known.filter(|_| can_resume) {
        let params = json!({ "sessionId": session, "cwd": cwd, "mcpServers": servers.clone() });
        shared.state(|state| state.set_loading(true));
        let loaded = shared
            .call(
                shared.flavor.resume_method(agent),
                params,
                SESSION_LOAD_TIMEOUT,
            )
            .await;
        shared.state(|state| state.set_loading(false));
        if let Ok(result) = loaded {
            return Ok((session, result, true));
        }
    }
    let mut params = json!({ "cwd": cwd, "mcpServers": servers });
    if shared.flavor.0 == AcpFlavor::Grok {
        if let Some(rules) = open.system.as_deref().filter(|rules| !rules.is_empty()) {
            params["_meta"] = json!({ "rules": rules });
        }
    }
    let result = shared
        .call("session/new", params, SESSION_NEW_TIMEOUT)
        .await?;
    let session = ["/sessionId", "/session_id", "/id", "/_meta/sessionId"]
        .iter()
        .find_map(|pointer| result.pointer(pointer)?.as_str())
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            AdapterError::Protocol("the session handshake returned no sessionId".into())
        })?;
    Ok((session, result, false))
}

async fn after_attach(
    shared: &Arc<Shared>,
    open: &OpenSession,
    native: Option<&NativeMode>,
    session: &str,
    result: &Value,
    loaded: bool,
) -> Result<(Option<String>, Option<String>), AdapterError> {
    let (mut model, mut effort) = choices_of(result);
    match (shared.flavor.0, native) {
        (AcpFlavor::Gemini, _) => {
            return gemini::apply_selection(shared, open, session, result).await
        }
        (AcpFlavor::Agy, native) => {
            let mut options = result.get("configOptions").cloned().unwrap_or(Value::Null);
            if let Some(wanted) = open.selection.model.as_deref() {
                let set = shared
                    .call(
                        "session/set_model",
                        json!({ "sessionId": session, "modelId": wanted }),
                        CALL_TIMEOUT,
                    )
                    .await?;
                if let Some(updated) = set.get("configOptions").filter(|o| !o.is_null()) {
                    options = updated.clone();
                }
                model = Some(wanted.to_owned());
            }
            let level = open
                .selection
                .effort
                .as_deref()
                .filter(|_| !model.as_deref().is_some_and(agy::encodes_effort))
                .and_then(|wanted| agy::nearest_level(wanted, &options));
            if let Some(level) = level {
                shared
                    .call(
                        "session/set_config_option",
                        json!({ "sessionId": session, "configId": "thought_level", "value": level }),
                        CALL_TIMEOUT,
                    )
                    .await?;
                effort = Some(level);
            }
            if let Some(NativeMode::Agy { mode_id, .. }) = native {
                shared
                    .call(
                        "session/set_mode",
                        json!({ "sessionId": session, "modeId": mode_id }),
                        CALL_TIMEOUT,
                    )
                    .await?;
            }
        }
        (AcpFlavor::Grok, native) => {
            let want = matches!(native, Some(NativeMode::Grok { plan: true, .. }));
            let on = if loaded {
                grok::home(&open.env).is_some_and(|home| grok::saved_plan_on(&home, session))
            } else {
                false
            };
            lock(&shared.plan_on).insert(session.to_owned(), on);
            if want != on {
                shared
                    .notify(grok::TOGGLE_PLAN_METHOD, json!({ "sessionId": session }))
                    .await
                    .map_err(AdapterError::Transport)?;
                lock(&shared.plan_on).insert(session.to_owned(), want);
            }
        }
        (flavor, native) => {
            // Kiro and fx take their model as a session option and have no `session/set_model`.
            let asking = matches!(native, Some(NativeMode::Asking { .. }));
            let option = match flavor {
                AcpFlavor::Kiro | AcpFlavor::Fx => Some("model".to_owned()),
                _ if asking => consent::model_option(&result["configOptions"]),
                _ => None,
            };
            let names_default = asking || option.is_some();
            let wanted = open.selection.model.as_deref();
            if let Some(wanted) = wanted.filter(|id| !names_default || *id != "default") {
                let (method, params) = if let Some(option) = option {
                    (
                        "session/set_config_option",
                        json!({ "sessionId": session, "configId": option, "value": wanted }),
                    )
                } else {
                    (
                        "session/set_model",
                        json!({ "sessionId": session, "modelId": wanted }),
                    )
                };
                match shared.call(method, params, CALL_TIMEOUT).await {
                    Ok(set) => {
                        let mut resolved_model = None;
                        if let Some(updated) = set.get("configOptions").filter(|o| !o.is_null()) {
                            *lock(&shared.options) = updated.clone();
                            let (updated_model, updated_effort) =
                                choices_of(&json!({ "configOptions": updated }));
                            resolved_model = updated_model;
                            if updated_effort.is_some() {
                                effort = updated_effort;
                            }
                        }
                        model = resolved_model.or_else(|| Some(wanted.to_owned()));
                    }
                    Err(AdapterError::Protocol(_)) => {
                        // Some generic ACP servers do not implement session/set_model.
                    }
                    Err(error) => return Err(error),
                }
            }
            if let Some(NativeMode::Acp {
                mode_id: Some(mode),
            }) = native
            {
                let offered = lock(&shared.acp_modes).iter().any(|id| id == mode);
                // fx follows its own saved mode, whatever it reports, until it is told one.
                if !offered && shared.flavor.0 == AcpFlavor::Fx {
                    return Err(AdapterError::Protocol(format!(
                        "this version of fx has no \u{201c}{mode}\u{201d} mode, so Misty can't be sure it asks first. Update fx and try again."
                    )));
                }
                if offered {
                    shared
                        .call(
                            "session/set_mode",
                            json!({ "sessionId": session, "modeId": mode }),
                            CALL_TIMEOUT,
                        )
                        .await?;
                }
            }
            if let Some(NativeMode::Asking {
                value: Some(value), ..
            }) = native
            {
                consent::apply(shared, session, value).await?;
            }
            if let Some(NativeMode::Kiro { autopilot }) = native {
                let offered = result["configOptions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|option| option["id"] == "autopilot");
                if offered {
                    let value = if *autopilot { "on" } else { "off" };
                    shared
                        .call(
                            "session/set_config_option",
                            json!({ "sessionId": session, "configId": "autopilot", "value": value }),
                            CALL_TIMEOUT,
                        )
                        .await?;
                }
            }
        }
    }
    let (model, effort) = shared.flavor.served(model, effort);
    Ok((model, effort))
}

async fn ensure_process(shared: &Arc<Shared>) -> Result<String, AdapterError> {
    let mut proc = shared.proc.lock().await;
    let relaunch = lock(&shared.launch).relaunch;
    if let Some(running) = proc.as_ref().filter(|_| !relaunch) {
        return Ok(running.session.clone());
    }
    if let Some(old) = proc.take() {
        drop(old.stdin);
        if tokio::time::timeout(CLOSE_TIMEOUT, old.control.wait())
            .await
            .is_err()
        {
            old.control.kill().await;
        }
    }
    let open = {
        let mut launch = lock(&shared.launch);
        launch.relaunch = false;
        launch.open.clone()
    };
    if shared.kind == EngineKind::GEMINI {
        gemini::validate(&open)?;
    }
    let native = native_mode(shared, &open.policy);
    let spec = command_of(shared, &open, native.as_ref());
    let spawned = shared
        .spawner
        .spawn(spec)
        .await
        .map_err(|error| AdapterError::Transport(error.to_string()))?;
    let generation = shared.generation.fetch_add(1, Ordering::SeqCst) + 1;
    shared.state(State::reset_process);
    *lock(&shared.steer_rpc_supported) = None;
    *lock(&shared.steer_advertised) = false;
    shared.cancel_steer_pause();
    let reader = tokio::spawn(read_output(
        Arc::clone(shared),
        spawned.stdout,
        Arc::clone(&spawned.control),
        generation,
    ));
    *proc = Some(Proc {
        stdin: Some(spawned.stdin),
        control: Arc::clone(&spawned.control),
        generation,
        reader,
        session: String::new(),
        native: native.clone(),
    });
    drop(proc);
    let opened = handshake(shared, &open, native.as_ref()).await;
    match opened {
        Ok(session) => {
            if let Some(proc) = shared.proc.lock().await.as_mut() {
                proc.session = session.clone();
            }
            Ok(session)
        }
        Err(error) => {
            spawned.control.kill().await;
            Err(error)
        }
    }
}

fn mcp_report_for(open: &OpenSession, agent: &Value) -> Option<McpReport> {
    let configured = open.mcp.as_object()?;
    if configured.is_empty() {
        return None;
    }
    let attached = client_policy::mcp_servers(&open.mcp, agent);
    let attached_names: Vec<&str> = attached
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| row["name"].as_str())
        .collect();
    let servers = configured
        .keys()
        .map(|name| {
            let status = if attached_names.iter().any(|seen| *seen == name.as_str()) {
                "connected"
            } else {
                "unsupported_transport"
            };
            McpServerStatus {
                name: name.clone(),
                status: Some(status.to_owned()),
            }
        })
        .collect();
    Some(McpReport {
        servers,
        tools: Vec::new(),
    })
}

async fn handshake(
    shared: &Arc<Shared>,
    open: &OpenSession,
    native: Option<&NativeMode>,
) -> Result<String, AdapterError> {
    let initialized = shared
        .call("initialize", shared.flavor.initialize(), INITIALIZE_TIMEOUT)
        .await?;
    let agent = shared.flavor.agent(&initialized);
    lock(&shared.caps).apply_acp_initialize(&agent);
    *lock(&shared.steer_advertised) = shared.flavor.advertises_steer(&agent);
    let mcp_report = mcp_report_for(open, &agent);
    let (session, result, loaded) = attach(shared, open, &agent).await?;
    {
        let mut caps = lock(&shared.caps);
        if !loaded || !result["modes"].is_null() || !result["configOptions"].is_null() {
            caps.apply_acp_session(&result);
        }
        if shared.kind == EngineKind::GEMINI {
            gemini::restrict(&mut caps, &agent);
        }
        *lock(&shared.options) = result["configOptions"].clone();
        let ids = acp_mode_ids(&result);
        if !ids.is_empty() {
            *lock(&shared.acp_modes) = ids;
        }
    }
    let native = native_mode(shared, &open.policy).or(native.cloned());
    let (model, effort) =
        after_attach(shared, open, native.as_ref(), &session, &result, loaded).await?;
    let outputs = shared.state(|state| state.opened(&session, model, effort, mcp_report));
    shared.emit(outputs);
    Ok(session)
}

fn prompt_blocks(input: &TurnInput) -> Vec<Value> {
    let mut blocks = vec![json!({ "type": "text", "text": input.text })];
    for attachment in &input.attachments {
        let (Some(mime), Some(data)) = (attachment.mime.as_deref(), attachment.data.as_deref())
        else {
            continue;
        };
        if mime.starts_with("image/") {
            blocks.push(json!({ "type": "image", "data": data, "mimeType": mime }));
        }
    }
    blocks
}

fn steer_blocks(shared: &Shared, input: &SteerInput) -> Result<Vec<Value>, SteerError> {
    let accepts_images = lock(&shared.caps).tools.accepts_images;
    if shared.kind == EngineKind::GEMINI {
        let mut blocks = vec![json!({ "type": "text", "text": input.text })];
        for attachment in &input.attachments {
            let (Some(mime), Some(data)) = (attachment.mime.as_deref(), attachment.data.as_deref())
            else {
                continue;
            };
            if mime.starts_with("image/") {
                blocks.push(json!({ "type": "image", "data": data, "mimeType": mime }));
            }
        }
        gemini::prepare_steer_prompt(shared, &input.attachments, &mut blocks)
            .map_err(|error| SteerError::Declined(error.to_string()))?;
        return Ok(blocks);
    }
    let mut blocks = vec![json!({ "type": "text", "text": input.text })];
    let mut file_notes = Vec::new();
    for attachment in &input.attachments {
        if accepts_images {
            if let (Some(mime), Some(data)) =
                (attachment.mime.as_deref(), attachment.data.as_deref())
            {
                if mime.starts_with("image/") {
                    blocks.push(json!({ "type": "image", "data": data, "mimeType": mime }));
                    continue;
                }
            }
        }
        let reference = attachment
            .path
            .as_deref()
            .filter(|path| !path.trim().is_empty())
            .unwrap_or(attachment.name.as_str())
            .trim();
        if !reference.is_empty() {
            file_notes.push(reference.to_owned());
        }
    }
    if !file_notes.is_empty() {
        let listing = file_notes
            .iter()
            .map(|reference| format!("- {reference}"))
            .collect::<Vec<_>>()
            .join("\n");
        blocks.push(json!({
            "type": "text",
            "text": format!("Attached files:\n{listing}"),
        }));
    }
    Ok(blocks)
}

#[derive(Clone)]
pub struct AcpSession {
    shared: Arc<Shared>,
    caps: Capabilities,
}

impl AcpSession {
    pub fn native_session(&self) -> Option<String> {
        self.shared
            .state(|state| state.native_session().map(str::to_owned))
    }

    pub fn open_turn(&self) -> Option<TurnId> {
        self.shared.state(|state| state.turn_open().cloned())
    }

    pub fn has_request(&self, request: &RequestId) -> bool {
        self.shared.state(|state| state.has_request(request))
    }

    #[cfg(test)]
    pub(crate) fn live_capabilities(&self) -> Capabilities {
        *lock(&self.shared.caps)
    }

    pub async fn running(&self) -> bool {
        self.shared.proc.lock().await.is_some()
    }

    pub async fn answer_by(
        &self,
        request: RequestId,
        answer: RequestAnswer,
        by: &str,
    ) -> Result<(), AdapterError> {
        let effects = self
            .shared
            .state(|state| state.answer(&request, answer, by, now_ms()))
            .map_err(|_| AdapterError::UnknownRequest(request))?;
        let mut writes = Vec::new();
        let mut rest = Vec::new();
        for effect in effects {
            match effect {
                Effect::Write(line) => writes.push(line),
                other => rest.push(other),
            }
        }
        for line in writes {
            self.shared
                .write_line(line)
                .await
                .map_err(AdapterError::Transport)?;
        }
        run_effects(&self.shared, rest);
        Ok(())
    }

    async fn shut(&self) {
        let proc = self.shared.proc.lock().await.take();
        if let Some(proc) = proc {
            drop(proc.stdin);
            let reader = proc.reader;
            tokio::pin!(reader);
            if tokio::time::timeout(CLOSE_TIMEOUT, &mut reader)
                .await
                .is_err()
            {
                proc.control.kill().await;
                let _ = reader.await;
            }
        }
    }

    async fn send_prompt(&self, input: &TurnInput) -> Result<(), AdapterError> {
        let session = ensure_process(&self.shared).await?;
        if self.shared.state(|state| state.stop()).is_some() {
            let outputs = self
                .shared
                .state(|state| state.failed_to_start("stopped before it started", now_ms()));
            self.shared.emit(outputs);
            return Ok(());
        }
        let mut blocks = prompt_blocks(input);
        if self.shared.kind == EngineKind::GEMINI {
            gemini::prepare_prompt(&self.shared, input, &mut blocks)?;
        }
        let id = self.shared.next_id();
        *lock(&self.shared.prompt) = Some(id.to_string());
        let params = json!({ "sessionId": session, "prompt": blocks });
        if let Err(error) = self
            .shared
            .write_line(rpc::request(id, "session/prompt", params))
            .await
        {
            lock(&self.shared.prompt).take();
            return Err(AdapterError::Transport(error));
        }
        Ok(())
    }
}

impl EngineSession for AcpSession {
    fn capabilities(&self) -> &Capabilities {
        &self.caps
    }

    fn start_turn(&mut self, input: TurnInput) -> BoxFuture<'_, Result<(), AdapterError>> {
        Box::pin(async move {
            if self.open_turn().is_some() {
                return Err(AdapterError::ThreadInUse);
            }
            let outputs = self
                .shared
                .state(|state| state.begin_turn(&input, now_ms()));
            self.shared.emit(outputs);
            if let Err(error) = self.send_prompt(&input).await {
                let outputs = self
                    .shared
                    .state(|state| state.failed_to_start(&error.to_string(), now_ms()));
                self.shared.emit(outputs);
                return Err(AdapterError::TurnStart {
                    refused_before_prompt: true,
                    message: error.to_string(),
                });
            }
            Ok(())
        })
    }

    fn steer(&mut self, input: SteerInput) -> BoxFuture<'_, Result<(), SteerError>> {
        Box::pin(async move {
            let _guard = self.shared.steer_lock.lock().await;
            let (open, sender, stop) = self.shared.state(|state| {
                (
                    state.turn_open().cloned(),
                    state.turn_sender().map(str::to_owned),
                    state.stop(),
                )
            });
            if open.as_ref() != Some(&input.turn) || stop.is_some() {
                return Err(SteerError::NotActive);
            }
            if !may_steer_or_stop(sender.as_deref().unwrap_or(""), &input.sender) {
                return Err(SteerError::Declined(
                    "Only the person who sent this turn can steer it.".into(),
                ));
            }
            if needs_own_turn(&input.text) {
                return Err(SteerError::Declined(
                    "A command needs a turn of its own.".into(),
                ));
            }
            let session = self
                .shared
                .proc
                .lock()
                .await
                .as_ref()
                .map(|proc| proc.session.clone())
                .filter(|id| !id.is_empty())
                .ok_or(SteerError::NotActive)?;
            let blocks = steer_blocks(&self.shared, &input)?;

            // Stage 1: try native ACP `session/steer` when advertised or supported by the flavor.
            let try_native = {
                let advertised = *lock(&self.shared.steer_advertised);
                let cached = *lock(&self.shared.steer_rpc_supported);
                let attachments_ok = input.attachments.is_empty()
                    || lock(&self.shared.caps)
                        .turns
                        .active_steering_accepts_attachments;
                (advertised || self.shared.flavor.prefers_native_steer_rpc())
                    && cached != Some(false)
                    && attachments_ok
            };
            if try_native {
                let params = json!({
                    "sessionId": session,
                    "prompt": blocks,
                    "messageId": input.client_message_id,
                });
                match self
                    .shared
                    .call("session/steer", params, STEER_RPC_TIMEOUT)
                    .await
                {
                    Ok(_) => {
                        *lock(&self.shared.steer_rpc_supported) = Some(true);
                        let outputs = self.shared.state(|state| {
                            state.steered(
                                &input.text,
                                &input.attachments,
                                &input.sender,
                                &input.client_message_id,
                                now_ms(),
                            )
                        });
                        self.shared.emit(outputs);
                        return Ok(());
                    }
                    Err(AdapterError::SessionStopped) => return Err(SteerError::NotActive),
                    Err(AdapterError::Protocol(_) | AdapterError::Transport(_)) => {
                        *lock(&self.shared.steer_rpc_supported) = Some(false);
                        let still_live = self.shared.state(|state| {
                            state.turn_open() == Some(&input.turn) && state.stop().is_none()
                        });
                        if !still_live {
                            return Err(SteerError::NotActive);
                        }
                    }
                    Err(error) => return Err(SteerError::Declined(error.to_string())),
                }
            }

            // Stage 2: graceful interrupt-and-continue on the same ACP session and active turn.
            let (tx, rx) = oneshot::channel();
            *lock(&self.shared.steer_pause) = Some(tx);
            let armed = lock(&self.shared.prompt).is_some()
                && self.shared.state(|state| {
                    if state.turn_open() != Some(&input.turn) || state.stop().is_some() {
                        return false;
                    }
                    state.set_stop(Stop::Steer);
                    true
                });
            if !armed {
                lock(&self.shared.steer_pause).take();
                return Err(SteerError::NotActive);
            }
            send_cancel(&self.shared).await;
            match tokio::time::timeout(self.shared.interrupt_timeout, rx).await {
                Ok(Ok(SteerPause::Paused)) => {}
                Ok(Ok(SteerPause::Stopped)) | Ok(Err(_)) => return Err(SteerError::NotActive),
                Err(_) => {
                    lock(&self.shared.steer_pause).take();
                    self.shared.state(State::clear_steer_stop);
                    return Err(SteerError::Declined(
                        "The agent did not pause in time to take this steering message.".into(),
                    ));
                }
            }

            let still_open = self
                .shared
                .state(|state| state.turn_open() == Some(&input.turn) && state.stop().is_none());
            if !still_open {
                return Err(SteerError::NotActive);
            }
            let active_session = self
                .shared
                .proc
                .lock()
                .await
                .as_ref()
                .map(|proc| proc.session.clone())
                .filter(|id| !id.is_empty())
                .ok_or(SteerError::NotActive)?;

            let id = self.shared.next_id();
            *lock(&self.shared.prompt) = Some(id.to_string());
            let params = json!({ "sessionId": active_session, "prompt": blocks });
            if let Err(error) = self
                .shared
                .write_line(rpc::request(id, "session/prompt", params))
                .await
            {
                lock(&self.shared.prompt).take();
                let outputs = self
                    .shared
                    .state(|state| state.failed_to_start(&error, now_ms()));
                self.shared.emit(outputs);
                return Err(SteerError::NotActive);
            }
            let outputs = self.shared.state(|state| {
                state.steered(
                    &input.text,
                    &input.attachments,
                    &input.sender,
                    &input.client_message_id,
                    now_ms(),
                )
            });
            self.shared.emit(outputs);
            Ok(())
        })
    }

    fn interrupt(&mut self, turn: TurnId) -> BoxFuture<'_, Result<(), InterruptError>> {
        Box::pin(async move {
            if self.open_turn().as_ref() != Some(&turn) {
                return Err(InterruptError::NotActive);
            }
            let mut ended = self.shared.ended.subscribe();
            ended.borrow_and_update();
            self.shared.state(|state| state.set_stop(Stop::Interrupt));
            self.shared.cancel_steer_pause();
            if lock(&self.shared.prompt).is_none() {
                return Ok(());
            }
            send_cancel(&self.shared).await;
            match tokio::time::timeout(self.shared.interrupt_timeout, ended.changed()).await {
                Ok(_) => Ok(()),
                Err(_) => {
                    let outputs = self
                        .shared
                        .state(|state| state.interrupt_unanswered(now_ms()));
                    self.shared.emit(outputs);
                    Err(InterruptError::Timeout)
                }
            }
        })
    }

    fn force_stop(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.shared.state(|state| state.set_stop(Stop::Force));
            self.shared.cancel_steer_pause();
            let control = self
                .shared
                .proc
                .lock()
                .await
                .as_ref()
                .map(|proc| Arc::clone(&proc.control));
            if let Some(control) = control {
                control.kill().await;
            }
        })
    }

    fn answer(
        &mut self,
        request: RequestId,
        answer: RequestAnswer,
    ) -> BoxFuture<'_, Result<(), AdapterError>> {
        Box::pin(async move {
            let by = self
                .shared
                .state(|state| state.turn_sender().unwrap_or("").to_owned());
            self.answer_by(request, answer, &by).await
        })
    }

    fn rollback(
        &mut self,
        target: RollbackTarget,
    ) -> BoxFuture<'_, Result<Snapshot, AdapterError>> {
        Box::pin(async move {
            if self.open_turn().is_some() {
                return Err(AdapterError::ThreadInUse);
            }
            match target {
                RollbackTarget::ThreadStart => {
                    self.shut().await;
                    let thread = lock(&self.shared.launch).open.thread.clone();
                    let (kind, flavor) = (self.shared.kind, self.shared.flavor);
                    self.shared
                        .state(|state| *state = State::new(kind, flavor, thread, None));
                    Ok(Snapshot {
                        native: None,
                        native_turns: Vec::new(),
                        items: Vec::new(),
                    })
                }
                RollbackTarget::BeforeTurn { .. } => Err(AdapterError::Unsupported(
                    "set its conversation back to an earlier turn",
                )),
            }
        })
    }

    fn fork(&mut self, _input: ForkInput) -> BoxFuture<'_, Result<NativeSession, AdapterError>> {
        Box::pin(async { Err(AdapterError::Unsupported("fork a thread")) })
    }

    fn read_snapshot(&mut self) -> BoxFuture<'_, Result<Snapshot, AdapterError>> {
        Box::pin(async { Err(AdapterError::Unsupported("read its conversation")) })
    }

    fn set_mode(&mut self, policy: RuntimePolicy) -> BoxFuture<'_, Result<Applied, AdapterError>> {
        Box::pin(async move {
            if self.shared.kind == EngineKind::GEMINI {
                gemini::check_mode(&policy)?;
            }
            let before = {
                let launch = lock(&self.shared.launch);
                native_mode(&self.shared, &launch.open.policy)
            };
            lock(&self.shared.launch).open.policy = policy.clone();
            let after = native_mode(&self.shared, &policy);
            if before == after {
                return Ok(Applied::Now);
            }
            let session = self
                .shared
                .proc
                .lock()
                .await
                .as_ref()
                .map(|proc| proc.session.clone())
                .filter(|session| !session.is_empty());
            let Some(session) = session else {
                return Ok(Applied::NextTurn);
            };
            let live = match (&before, &after) {
                (
                    Some(NativeMode::Grok {
                        always_approve: was,
                        ..
                    }),
                    Some(NativeMode::Grok {
                        always_approve: now,
                        plan,
                    }),
                ) if was == now => {
                    let on = lock(&self.shared.plan_on).get(&session).copied();
                    if on != Some(*plan) {
                        self.shared
                            .notify(grok::TOGGLE_PLAN_METHOD, json!({ "sessionId": session }))
                            .await
                            .map_err(AdapterError::Transport)?;
                        lock(&self.shared.plan_on).insert(session.clone(), *plan);
                    }
                    true
                }
                (
                    Some(NativeMode::Agy { sandbox: was, .. }),
                    Some(NativeMode::Agy {
                        sandbox: now,
                        mode_id,
                    }),
                ) if was == now => self
                    .shared
                    .call(
                        "session/set_mode",
                        json!({ "sessionId": session, "modeId": mode_id }),
                        CALL_TIMEOUT,
                    )
                    .await
                    .is_ok(),
                (
                    _,
                    Some(NativeMode::Acp {
                        mode_id: Some(mode),
                    }),
                ) if lock(&self.shared.acp_modes).iter().any(|id| id == mode) => self
                    .shared
                    .call(
                        "session/set_mode",
                        json!({ "sessionId": session, "modeId": mode }),
                        CALL_TIMEOUT,
                    )
                    .await
                    .is_ok(),
                (
                    Some(NativeMode::Asking { asks: was, .. }),
                    Some(NativeMode::Asking {
                        asks: now,
                        value: Some(value),
                    }),
                ) if was == now => consent::apply(&self.shared, &session, value).await.is_ok(),
                _ => false,
            };
            if live {
                if let Some(proc) = self.shared.proc.lock().await.as_mut() {
                    proc.native = after;
                }
                Ok(Applied::Now)
            } else {
                lock(&self.shared.launch).relaunch = true;
                Ok(Applied::NextTurn)
            }
        })
    }

    fn set_selection(
        &mut self,
        selection: Selection,
    ) -> BoxFuture<'_, Result<Applied, AdapterError>> {
        Box::pin(async move {
            if self.shared.kind == EngineKind::GEMINI {
                gemini::check_selection(&selection)?;
            }
            let mut launch = lock(&self.shared.launch);
            if launch.open.selection != selection {
                launch.open.selection = selection;
                launch.relaunch = true;
            }
            Ok(Applied::NextTurn)
        })
    }

    fn background_pending(&self) -> u32 {
        0
    }

    fn close(self: Box<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            self.shut().await;
        })
    }
}

#[cfg(test)]
#[path = "consent_tests.rs"]
mod consent_tests;

#[cfg(test)]
#[path = "steer_tests.rs"]
mod steer_tests;
