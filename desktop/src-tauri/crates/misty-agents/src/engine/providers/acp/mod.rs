pub mod agent;
pub(crate) mod calls;
pub mod client_policy;
pub mod consent;
pub(crate) mod dialect;
pub(crate) mod failures;
pub(crate) mod forms;
pub mod rpc;
pub mod translate;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{oneshot, watch};

use crate::engine::approvals::may_steer_or_stop;
use crate::engine::engine::{AcpFlavor, EngineKind};
use crate::engine::gate::{GateVerdict, SharedGate};
use crate::engine::guard::{
    self,
    link::{Answer, Link},
};
use crate::engine::harness::{
    is_agent_command, AdapterError, EngineSession, ForkInput, InterruptError, NativeSession,
    OpenSession, RequestAnswer, RollbackTarget, RuntimePolicy, Snapshot, SteerError, SteerInput,
    TurnInput,
};
use crate::engine::ids::{RequestId, TurnId};
use crate::engine::items::Attachment;
use crate::engine::line_writer::LineWriter;
pub(crate) use crate::engine::lock;
use crate::engine::modes::{self, ModeSupport, NativeMode};
use crate::engine::output::{EngineOutput, McpReport, McpServerStatus, OutputSink};
use crate::engine::transport::{CommandSpec, ProcessControl, Spawner};
use misty_core::clock::now_ms;

use agent::{Chosen, Diary, Flavor, Opened};
use translate::{Effect, State, Stop};

pub const INTERRUPT_TIMEOUT: Duration = Duration::from_secs(10);
pub const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
pub const INITIALIZE_TIMEOUT: Duration = Duration::from_secs(30);
pub const SESSION_NEW_TIMEOUT: Duration = Duration::from_secs(120);
pub const SESSION_LOAD_TIMEOUT: Duration = Duration::from_secs(60);
pub const CALL_TIMEOUT: Duration = Duration::from_secs(30);
pub const STEER_RPC_TIMEOUT: Duration = Duration::from_secs(5);
/// How often Misty looks whether something that nobody tells the end of is over.
const LOOK_EVERY: Duration = Duration::from_millis(500);

pub type Observer = Arc<dyn Fn(&Value) + Send + Sync>;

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
        let mut state = State::new(self.kind, self.flavor(), input.thread.clone(), native);
        state.set_folder(input.folder.clone());
        state.set_pictures(crate::engine::pictures::folder());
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
            launch: Mutex::new(input),
            lines: LineWriter::new(self.kind.display_name()),
            proc: tokio::sync::Mutex::new(None),
            waiters: Mutex::new(HashMap::new()),
            prompt: Mutex::new(None),
            held_prompt: Mutex::new(None),
            agent: Mutex::new(Value::Null),
            diary: Mutex::new(None),
            steer_prompt: Mutex::new(None),
            steer_lock: tokio::sync::Mutex::new(()),
            steer_pause: Mutex::new(None),
            steer_rpc_supported: Mutex::new(None),
            steer_advertised: Mutex::new(false),
            next_id: AtomicU64::new(0),
            generation: AtomicU64::new(0),
            acp_modes: Mutex::new(Vec::new()),
            options: Mutex::new(Value::Null),
            held_steps: Mutex::new(Vec::new()),
            ended,
        });
        AcpSession { shared }
    }
}

pub(crate) struct Proc {
    control: Arc<dyn ProcessControl>,
    generation: u64,
    reader: tokio::task::JoinHandle<()>,
    session: String,
    /// The agent's way to the guard, for as long as it runs.
    _link: Option<Link>,
}

pub(crate) type Waiter = oneshot::Sender<Result<Value, rpc::RpcError>>;

pub(crate) enum SteerPause {
    Paused,
    Stopped,
}

pub struct Shared {
    pub(crate) kind: EngineKind,
    pub(crate) flavor: Flavor,
    pub(crate) out: OutputSink,
    pub(crate) spawner: Arc<dyn Spawner>,
    pub(crate) gate: SharedGate,
    pub(crate) observer: Option<Observer>,
    pub(crate) interrupt_timeout: Duration,
    pub(crate) roots: Vec<PathBuf>,
    pub(crate) write_roots: Vec<PathBuf>,
    pub(crate) state: Mutex<State>,
    pub(crate) launch: Mutex<OpenSession>,
    pub(crate) lines: LineWriter,
    pub(crate) proc: tokio::sync::Mutex<Option<Proc>>,
    pub(crate) waiters: Mutex<HashMap<String, Waiter>>,
    pub(crate) prompt: Mutex<Option<String>>,
    /// A prompt whose turn is over although it has no answer yet.
    pub(crate) held_prompt: Mutex<Option<String>>,
    /// What the agent said about itself when it started.
    pub(crate) agent: Mutex<Value>,
    pub(crate) diary: Mutex<Option<Box<dyn Diary>>>,
    /// The last prompt that steers, by its ID, in case it has to go out as an ordinary one.
    pub(crate) steer_prompt: Mutex<Option<(String, Value)>>,
    pub(crate) steer_lock: tokio::sync::Mutex<()>,
    pub(crate) steer_pause: Mutex<Option<oneshot::Sender<SteerPause>>>,
    pub(crate) steer_rpc_supported: Mutex<Option<bool>>,
    pub(crate) steer_advertised: Mutex<bool>,
    pub(crate) next_id: AtomicU64,
    pub(crate) generation: AtomicU64,
    pub(crate) acp_modes: Mutex<Vec<String>>,
    pub(crate) options: Mutex<Value>,
    /// What the guard held a moment ago, until the agent asks about it.
    held_steps: Mutex<Vec<String>>,
    pub(crate) ended: watch::Sender<u64>,
}

impl Shared {
    pub(crate) fn cancel_steer_pause(&self) {
        if let Some(tx) = lock(&self.steer_pause).take() {
            let _ = tx.send(SteerPause::Stopped);
        }
    }

    pub(crate) fn emit(&self, outputs: Vec<EngineOutput>) {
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

    pub(crate) fn state<R>(&self, change: impl FnOnce(&mut State) -> R) -> R {
        change(&mut lock(&self.state))
    }

    pub(crate) fn next_id(&self) -> u64 {
        self.next_id.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub(crate) async fn call(
        &self,
        method: &str,
        params: Value,
        wait: Duration,
    ) -> Result<Value, AdapterError> {
        let id = self.next_id();
        let (send, receive) = oneshot::channel();
        lock(&self.waiters).insert(id.to_string(), send);
        if let Err(error) = self.lines.send(rpc::request(id, method, params)).await {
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

    pub(crate) async fn notify(&self, method: &str, params: Value) -> Result<(), String> {
        self.lines.send(rpc::notification(method, params)).await
    }
}

pub(crate) fn run_effects(shared: &Arc<Shared>, effects: Vec<Effect>) {
    let mut outputs = Vec::new();
    for effect in effects {
        match effect {
            Effect::Out(output) => outputs.push(output),
            Effect::Write(line) => drop(shared.lines.send(line)),
            Effect::Gate {
                native,
                ask,
                granted,
            } => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    let call = ask.input.clone();
                    let verdict = guard::gate::ask(&shared.gate, ask, granted).await;
                    let verdict = still_held(&shared, verdict);
                    let verdict = by_mode(&shared, &call, verdict);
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
            Effect::LetPromptGo => {
                let prompt = lock(&shared.prompt).take();
                *lock(&shared.held_prompt) = prompt;
            }
            Effect::FsWrite { id, params } => {
                let line = match client_policy::fs_write(&shared.write_roots, &params) {
                    Ok(result) => rpc::result(&id, result),
                    Err(message) => rpc::error(&id, rpc::INVALID_PARAMS, &message),
                };
                drop(shared.lines.send(line));
            }
        }
    }
    shared.emit(outputs);
    keep_watch(shared);
}

/// Looks from time to time whether something that nobody tells the end of is over, as long as there is any.
fn keep_watch(shared: &Arc<Shared>) {
    if !shared.state(State::start_watch) {
        return;
    }
    let shared = Arc::downgrade(shared);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(LOOK_EVERY).await;
            let Some(shared) = shared.upgrade() else {
                return;
            };
            let effects = shared.state(|state| state.tick(now_ms()));
            run_effects(&shared, effects);
            if shared.state(State::due).is_none() {
                return;
            }
        }
    });
}

async fn send_cancel(shared: &Arc<Shared>) {
    shared.flavor.before_stop(shared).await;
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
    let effects = shared.state(|state| {
        let mut effects = state.cancel_pending(now_ms());
        effects.extend(state.stop_woken(now_ms()).into_iter().map(Effect::Out));
        effects
    });
    run_effects(shared, effects);
}

/// Answers for the person where the mode they chose already does. A refusal always stands.
/// A step the guard held through the agent's hook stays held, also when its question doesn't say enough to see why.
fn still_held(shared: &Shared, verdict: GateVerdict) -> GateVerdict {
    let mut held = lock(&shared.held_steps);
    match verdict {
        GateVerdict::Hold(why) => {
            held.retain(|kept| *kept != why);
            GateVerdict::Hold(why)
        }
        GateVerdict::Deny(_) => verdict,
        _ => match held.pop() {
            Some(why) => GateVerdict::Hold(why),
            None => verdict,
        },
    }
}

/// Opens the way from the agent's own hooks to the guard. The agent asks the person about what the guard holds.
fn link_steps(shared: &Arc<Shared>, spec: &mut CommandSpec) -> Option<Link> {
    if !shared.gate.guards() || !shared.flavor.has_hooks() {
        return None;
    }
    shared.state(|state| state.watch_steps());
    let weak = Arc::downgrade(shared);
    let opened = Link::open(
        shared.kind,
        Arc::new(move |step| {
            let shared = weak.clone();
            Box::pin(async move {
                let Some(shared) = shared.upgrade() else {
                    return Answer::Refuse("The agent's run is over.".into());
                };
                let ask = shared.state(|state| state.step_seen(&step));
                let Some(why) = shared.gate.wall(ask).await else {
                    return Answer::GoOn;
                };
                lock(&shared.held_steps).push(why.clone());
                Answer::Ask(why)
            })
        }),
    );
    let linked = opened.and_then(|link| {
        shared.flavor.hook(spec, &link)?;
        Ok(link)
    });
    let Ok(link) = linked else {
        unguarded(shared);
        return None;
    };
    let answers = link.check();
    let shared = Arc::downgrade(shared);
    tokio::spawn(async move {
        if !answers.await {
            if let Some(shared) = shared.upgrade() {
                unguarded(&shared);
            }
        }
    });
    Some(link)
}

fn unguarded(shared: &Shared) {
    let outputs = shared.state(|state| state.unguarded(now_ms()));
    shared.emit(outputs);
}

fn by_mode(shared: &Shared, call: &Value, verdict: GateVerdict) -> GateVerdict {
    if verdict != GateVerdict::Ask {
        return verdict;
    }
    let (policy, boxed) = {
        let launch = lock(&shared.launch);
        let boxed = shared.flavor.is_boxed(&launch.args);
        (launch.policy.clone(), boxed)
    };
    let mode = if boxed {
        policy.mode()
    } else if shared.flavor.misty_decides() {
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
    let policy = lock(&shared.launch).policy.clone();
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
    if let Some(why) = shared.flavor.refuses_request(shared, method, params) {
        let refusal = rpc::error(&id, rpc::INVALID_REQUEST, why);
        return run_effects(shared, vec![Effect::Write(refusal)]);
    }
    let effects = match method {
        "fs/read_text_file" => {
            let read = client_policy::fs_read(&shared.roots, params);
            let mut effects = Vec::new();
            if let Some(path) = params["path"].as_str() {
                let told = shared.state(|state| state.file_asked(path, read.is_ok(), now_ms()));
                effects.extend(told.into_iter().map(Effect::Out));
            }
            effects.push(Effect::Write(match read {
                Ok(result) => rpc::result(&id, result),
                Err(message) => rpc::error(&id, rpc::INVALID_PARAMS, &message),
            }));
            effects
        }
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
        if shared.flavor.gives_up(&shared, generation, trimmed) {
            control.kill().await;
            break;
        }
        let Ok(mut value) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        shared.flavor.clean(&mut value);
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
                    if shared.flavor.goes_again(&shared, &key, &result) {
                        continue;
                    }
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
                        let diary = lock(&shared.diary).take();
                        let check_diary = matches!(
                            &result,
                            Ok(value) if matches!(value["stopReason"].as_str(), Some("end_turn" | "refusal"))
                        );
                        let failure = match diary.filter(|_| check_diary) {
                            Some(diary) => diary.failure().await,
                            None => None,
                        };
                        let outputs =
                            shared.state(|state| state.prompt_ended_as(result, failure, now_ms()));
                        shared.emit(outputs);
                        shared.cancel_steer_pause();
                        keep_watch(&shared);
                    }
                } else if lock(&shared.held_prompt)
                    .take_if(|held| *held == key)
                    .is_some()
                {
                    let outputs = shared.state(|state| state.held_over(now_ms()));
                    shared.emit(outputs);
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
                shared.lines.close();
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
    lock(&shared.held_prompt).take();
    shared.cancel_steer_pause();
    let outputs = shared.state(|state| state.process_ended(now_ms()));
    shared.emit(outputs);
}

fn support_of(shared: &Shared, policy: &RuntimePolicy) -> ModeSupport {
    let acp_modes = lock(&shared.acp_modes).clone();
    modes::support(shared.kind, policy.sandboxed, &acp_modes)
}

fn native_mode(shared: &Shared, policy: &RuntimePolicy) -> Option<NativeMode> {
    let support = support_of(shared, policy);
    let resolved = support.resolve(Some(policy.mode()));
    // In Misty's Auto judge mode, keep the ACP CLI in its asking mode (`Supervised`) so it never
    // enters an autonomous CLI mode that bypasses `MistyGate` and `auto_judge::evaluate`.
    // In Full access it keeps asking too, and Misty says yes at once except at a wall of the guard.
    let misty_answers = shared.gate.guards() && shared.flavor.misty_decides();
    let mode_for_cli = if resolved == modes::MistyMode::Auto
        || (resolved == modes::MistyMode::FullAccess && misty_answers)
    {
        modes::MistyMode::Supervised
    } else {
        resolved
    };
    let acp_modes = lock(&shared.acp_modes).clone();
    modes::native(shared.kind, mode_for_cli, &support, &acp_modes, &[])
}

pub(crate) fn choices_of(result: &Value) -> (Option<String>, Option<String>) {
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

fn acp_mode_ids(session: &Value) -> Vec<String> {
    session["modes"]["availableModes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|mode| mode["id"].as_str().map(str::to_owned))
        .collect()
}

/// Opens the last session again, or a new one when that isn't possible.
pub(crate) async fn attach_session(
    shared: &Arc<Shared>,
    open: &OpenSession,
    agent: &Value,
    servers: Value,
    known: Option<String>,
) -> Result<(String, Value, bool), AdapterError> {
    let cwd = open.folder.to_string_lossy().into_owned();
    if let Some(session) = known.filter(|_| can_resume(agent)) {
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
    shared.flavor.new_session(open, &mut params);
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

/// Sets the model and the mode the ordinary way.
pub(crate) async fn settle_session(opened: Opened<'_>) -> Result<Chosen, AdapterError> {
    let Opened {
        shared,
        open,
        native,
        session,
        result,
        ..
    } = opened;
    let (mut model, mut effort) = choices_of(result);
    let asking = matches!(native, Some(NativeMode::Asking { .. }));
    let option = match shared.flavor.model_option() {
        Some(option) => Some(option.to_owned()),
        None if asking => consent::model_option(&result["configOptions"]),
        None => None,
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
        if let (false, Some(why)) = (offered, shared.flavor.mode_missing(mode)) {
            return Err(AdapterError::Protocol(why));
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
    Ok((model, effort))
}

/// Agents say what they can do with `true` or with an object of their own.
fn advertised(value: &Value) -> bool {
    !value.is_null() && value != &Value::Bool(false)
}

fn can_resume(agent: &Value) -> bool {
    let agent = &agent["agentCapabilities"];
    agent["loadSession"] == true || advertised(&agent["sessionCapabilities"]["resume"])
}

fn can_steer(agent: &Value) -> bool {
    let agent = &agent["agentCapabilities"];
    advertised(&agent["sessionCapabilities"]["steer"])
        || advertised(&agent["promptCapabilities"]["steer"])
}

pub(crate) fn takes_images(agent: &Value) -> bool {
    agent["agentCapabilities"]["promptCapabilities"]["image"] == true
}

/// How to open an old session, for an agent that would rather resume than load it.
pub(crate) fn resumes_first(agent: &Value) -> &'static str {
    if agent["agentCapabilities"]["sessionCapabilities"]["resume"].is_object() {
        "session/resume"
    } else {
        "session/load"
    }
}

async fn ensure_process(shared: &Arc<Shared>) -> Result<String, AdapterError> {
    let mut proc = shared.proc.lock().await;
    if let Some(running) = proc.as_ref() {
        return Ok(running.session.clone());
    }
    let open = lock(&shared.launch).clone();
    shared.flavor.check(&open)?;
    let native = native_mode(shared, &open.policy);
    let mut spec = shared.flavor.command(&open, native.as_ref());
    let link = link_steps(shared, &mut spec);
    let spawned = shared
        .spawner
        .spawn(spec)
        .await
        .map_err(|error| AdapterError::Transport(error.to_string()))?;
    let generation = shared.generation.fetch_add(1, Ordering::SeqCst) + 1;
    lock(&shared.held_prompt).take();
    let gone = shared.state(|state| state.process_gone(now_ms()));
    shared.emit(gone);
    *lock(&shared.steer_rpc_supported) = None;
    *lock(&shared.steer_advertised) = false;
    shared.cancel_steer_pause();
    shared.lines.open(spawned.stdin);
    let reader = tokio::spawn(read_output(
        Arc::clone(shared),
        spawned.stdout,
        Arc::clone(&spawned.control),
        generation,
    ));
    *proc = Some(Proc {
        control: Arc::clone(&spawned.control),
        generation,
        reader,
        session: String::new(),
        _link: link,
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
    let agent = shared.flavor.introduced(&initialized);
    *lock(&shared.agent) = agent.clone();
    *lock(&shared.steer_advertised) = can_steer(&agent);
    let mcp_report = mcp_report_for(open, &agent);
    let servers = client_policy::mcp_servers(&open.mcp, &agent);
    let known = shared.state(|state| state.native_session().map(str::to_owned));
    let (session, result, loaded) = shared
        .flavor
        .attach(shared, open, &agent, servers, known)
        .await?;
    *lock(&shared.options) = result["configOptions"].clone();
    let ids = acp_mode_ids(&result);
    if !ids.is_empty() {
        *lock(&shared.acp_modes) = ids;
    }
    let native = native_mode(shared, &open.policy).or(native.cloned());
    let opened = Opened {
        shared,
        open,
        native: native.as_ref(),
        session: &session,
        result: &result,
        loaded,
    };
    let (model, effort) = shared.flavor.settle_in(opened).await?;
    let (model, effort) = shared.flavor.served(model, effort);
    let outputs = shared.state(|state| state.opened(&session, model, effort, mcp_report));
    shared.emit(outputs);
    Ok(session)
}

/// A picture as part of a message. Nothing for another file, or one that isn't loaded.
pub(crate) fn image_block(file: &Attachment) -> Option<Value> {
    let (mime, data) = (file.mime.as_deref()?, file.data.as_deref()?);
    mime.starts_with("image/")
        .then(|| json!({ "type": "image", "data": data, "mimeType": mime }))
}

pub(crate) fn prompt_blocks(text: &str, attachments: &[Attachment]) -> Vec<Value> {
    let mut blocks = vec![json!({ "type": "text", "text": text })];
    blocks.extend(attachments.iter().filter_map(image_block));
    blocks
}

/// A message for an agent that works, with files it can't take named in the text.
pub(crate) fn ordinary_steer_blocks(shared: &Shared, input: &SteerInput) -> Vec<Value> {
    let accepts_images = takes_images(&lock(&shared.agent));
    let mut blocks = vec![json!({ "type": "text", "text": input.text })];
    let mut file_notes = Vec::new();
    for attachment in &input.attachments {
        if let Some(image) = image_block(attachment).filter(|_| accepts_images) {
            blocks.push(image);
            continue;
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
    blocks
}

#[derive(Clone)]
pub struct AcpSession {
    shared: Arc<Shared>,
}

impl AcpSession {
    pub fn native_session(&self) -> Option<String> {
        self.shared
            .state(|state| state.native_session().map(str::to_owned))
    }

    pub fn open_turn(&self) -> Option<TurnId> {
        self.shared.state(|state| state.turn_open().cloned())
    }

    pub async fn running(&self) -> bool {
        self.shared.proc.lock().await.is_some()
    }

    async fn shut(&self) {
        let proc = {
            let mut proc = self.shared.proc.lock().await;
            self.shared.lines.close();
            proc.take()
        };
        if let Some(proc) = proc {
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
        let agent = self.shared.flavor;
        if agent.takes_message(&self.shared, &session, input) {
            return Ok(());
        }
        let env = lock(&self.shared.launch).env.clone();
        *lock(&self.shared.diary) = agent.diary(&env, &session);
        let mut blocks = prompt_blocks(&input.text, &input.attachments);
        agent.prepare_prompt(&self.shared, input, &mut blocks)?;
        let id = self.shared.next_id();
        *lock(&self.shared.prompt) = Some(id.to_string());
        let params = json!({ "sessionId": session, "prompt": blocks });
        if let Err(error) = self
            .shared
            .lines
            .send(rpc::request(id, "session/prompt", params))
            .await
        {
            lock(&self.shared.prompt).take();
            return Err(AdapterError::Transport(error));
        }
        Ok(())
    }
}

impl EngineSession for AcpSession {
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
            if is_agent_command(&input.text) {
                return Err(SteerError::Declined(
                    "A command needs a turn of its own.".into(),
                ));
            }
            if self.shared.state(|state| state.woken()) {
                return Err(SteerError::Declined(
                    "The agent is finishing something it started by itself. Your message goes out right after it."
                        .into(),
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
            let blocks = self.shared.flavor.steer_blocks(&self.shared, &input)?;

            // Some agents take a message of their own kind while they work.
            let taken = input.attachments.is_empty()
                && self
                    .shared
                    .flavor
                    .steer(&self.shared, &session, &input.text, &blocks)
                    .await;
            if taken {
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

            // Stage 1: try native ACP `session/steer` when advertised or supported by the flavor.
            let try_native = {
                let advertised = *lock(&self.shared.steer_advertised);
                let cached = *lock(&self.shared.steer_rpc_supported);
                let attachments_ok =
                    input.attachments.is_empty() || takes_images(&lock(&self.shared.agent));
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

            if self.shared.flavor.waits_to_steer()
                || self.shared.state(|state| state.has_background_work())
            {
                return Err(SteerError::Declined(
                    "Stopping the agent now would also stop its work in the background, so your message goes out once this turn is done."
                        .into(),
                ));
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
                .lines
                .send(rpc::request(id, "session/prompt", params))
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
            let prompted = lock(&self.shared.prompt).is_some();
            if !prompted && !self.shared.state(|state| state.woken()) {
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
            let control = {
                let proc = self.shared.proc.lock().await;
                self.shared.lines.abandon();
                proc.as_ref().map(|proc| Arc::clone(&proc.control))
            };
            if let Some(control) = control {
                control.kill().await;
            }
        })
    }

    fn answer_by<'a>(
        &'a self,
        request: RequestId,
        answer: RequestAnswer,
        by: &'a str,
    ) -> BoxFuture<'a, Result<(), AdapterError>> {
        Box::pin(async move {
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
                    .lines
                    .send(line)
                    .await
                    .map_err(AdapterError::Transport)?;
            }
            run_effects(&self.shared, rest);
            Ok(())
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
                    let (thread, folder) = {
                        let launch = lock(&self.shared.launch);
                        (launch.thread.clone(), launch.folder.clone())
                    };
                    let (kind, flavor) = (self.shared.kind, self.shared.flavor);
                    self.shared.state(|state| {
                        *state = State::new(kind, flavor, thread, None);
                        state.set_folder(folder);
                        state.set_pictures(crate::engine::pictures::folder());
                    });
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

    fn background_pending(&self) -> u32 {
        self.shared.state(|state| state.background())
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
