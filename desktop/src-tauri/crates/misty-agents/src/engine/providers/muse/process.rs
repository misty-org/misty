//! Muse's running server: starting and closing it, what is sent to it, and what it says.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use misty_core::clock::now_ms;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{oneshot, Notify};

use crate::engine::gate::{GateVerdict, SharedGate};
use crate::engine::harness::OpenSession;
use crate::engine::items::Attachment;
use crate::engine::output::{EngineOutput, Failure, FailureClass, OutputSink};
use crate::engine::providers::acp::client_policy;
use crate::engine::redact::redact_secrets;
use crate::engine::transport::{ProcessControl, Spawner, Stdin, Stdout};

use super::translate::{Effect, State, STOPPED_BEFORE_ANSWER};
use super::{launch, limits, Observer};

const START_TIMEOUT: Duration = Duration::from_secs(20);
pub const CALL_TIMEOUT: Duration = Duration::from_secs(30);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallError {
    Refused {
        code: i64,
        kind: Option<String>,
        message: String,
    },
    Stopped(String),
    Timeout,
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused { message, .. } if !message.trim().is_empty() => {
                f.write_str(message.trim())
            }
            Self::Refused { code, .. } => write!(f, "Muse refused the request ({code})."),
            Self::Stopped(message) => f.write_str(message),
            Self::Timeout => f.write_str("Muse didn't answer in time."),
        }
    }
}

impl CallError {
    pub fn failure(&self) -> Failure {
        match self {
            Self::Refused { kind, .. } => limits::failure_of(
                &json!({ "kind": kind, "message": self.to_string() }),
                None,
                &[],
                now_ms(),
            ),
            _ => Failure::new(FailureClass::TransportError, &self.to_string()),
        }
    }
}

pub struct Launch {
    pub open: OpenSession,
    pub relaunch: bool,
    /// How the running server was told to ask.
    pub opened: Option<launch::Asks>,
    /// Misty's instructions, as Muse last had them in this session.
    told: Option<String>,
}

struct Proc {
    stdin: Option<Stdin>,
    control: Arc<dyn ProcessControl>,
    generation: u64,
    reader: tokio::task::JoinHandle<()>,
}

type Waiter = oneshot::Sender<Result<Value, CallError>>;

pub struct Shared {
    out: OutputSink,
    spawner: Arc<dyn Spawner>,
    gate: SharedGate,
    observer: Option<Observer>,
    write_roots: Vec<PathBuf>,
    state: Mutex<State>,
    pub launch: Mutex<Launch>,
    proc: tokio::sync::Mutex<Option<Proc>>,
    waiters: Mutex<HashMap<u64, Waiter>>,
    next_id: AtomicU64,
    generation: AtomicU64,
    pub progress: Notify,
}

pub fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Shared {
    pub fn new(
        out: OutputSink,
        spawner: Arc<dyn Spawner>,
        gate: SharedGate,
        observer: Option<Observer>,
        write_roots: Vec<PathBuf>,
        state: State,
        open: OpenSession,
    ) -> Self {
        Self {
            out,
            spawner,
            gate,
            observer,
            write_roots,
            state: Mutex::new(state),
            launch: Mutex::new(Launch {
                open,
                relaunch: false,
                opened: None,
                told: None,
            }),
            proc: tokio::sync::Mutex::new(None),
            waiters: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(0),
            generation: AtomicU64::new(0),
            progress: Notify::new(),
        }
    }

    pub fn emit(&self, outputs: Vec<EngineOutput>) {
        for output in outputs {
            (self.out)(output);
        }
        self.progress.notify_waiters();
    }

    pub fn state<R>(&self, change: impl FnOnce(&mut State) -> R) -> R {
        change(&mut lock(&self.state))
    }

    pub async fn running(&self) -> bool {
        self.proc.lock().await.is_some()
    }

    async fn write(&self, frame: &Value) -> Result<(), String> {
        let mut proc = self.proc.lock().await;
        let stdin = proc
            .as_mut()
            .and_then(|proc| proc.stdin.as_mut())
            .ok_or_else(|| "Muse is not running.".to_owned())?;
        let mut line = frame.to_string();
        line.push('\n');
        stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|error| error.to_string())?;
        stdin.flush().await.map_err(|error| error.to_string())
    }

    pub async fn call(
        &self,
        method: &str,
        params: Value,
        wait: Duration,
    ) -> Result<Value, CallError> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let (send, receive) = oneshot::channel();
        lock(&self.waiters).insert(id, send);
        let frame = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        if let Err(error) = self.write(&frame).await {
            lock(&self.waiters).remove(&id);
            return Err(CallError::Stopped(error));
        }
        match tokio::time::timeout(wait, receive).await {
            Ok(answered) => answered
                .unwrap_or_else(|_| Err(CallError::Stopped(STOPPED_BEFORE_ANSWER.to_owned()))),
            Err(_) => {
                lock(&self.waiters).remove(&id);
                Err(CallError::Timeout)
            }
        }
    }

    /// Asks Muse to do something. Each of these has an ID of its own, so Muse never does one twice.
    async fn command(
        &self,
        method: &str,
        mut params: Value,
        wait: Duration,
    ) -> Result<Value, CallError> {
        if params["sessionId"].is_null() {
            let session = self
                .state(|state| state.session().map(str::to_owned))
                .ok_or_else(|| CallError::Stopped("Muse opened no session.".to_owned()))?;
            params["sessionId"] = json!(session);
        }
        if params["commandId"].is_null() {
            params["commandId"] = json!(launch::new_id());
        }
        self.call(method, params, wait).await
    }
}

/// Answers for the person where the mode they chose already does. A refusal always stands, and so does what only a
/// person may allow.
fn by_mode(shared: &Shared, call: &Value, person_only: bool, verdict: GateVerdict) -> GateVerdict {
    match verdict {
        GateVerdict::Deny(why) => GateVerdict::Deny(why),
        _ if person_only => GateVerdict::Ask,
        GateVerdict::Allow => GateVerdict::Allow,
        GateVerdict::Ask => {
            let mode = launch::mode_of(&lock(&shared.launch).open.policy);
            client_policy::verdict_by_mode(call, &shared.write_roots, mode)
        }
    }
}

pub fn run_effects(shared: &Arc<Shared>, effects: Vec<Effect>) {
    let mut outputs = Vec::new();
    for effect in effects {
        let shared = Arc::clone(shared);
        match effect {
            Effect::Out(output) => outputs.push(output),
            Effect::Reply(frame) => {
                tokio::spawn(async move {
                    let _ = shared.write(&frame).await;
                });
            }
            Effect::Gate {
                native,
                call,
                person_only,
                ask,
            } => {
                tokio::spawn(async move {
                    let verdict = shared.gate.decide(*ask).await;
                    let verdict = by_mode(&shared, &call, person_only, verdict);
                    let effects =
                        shared.state(|state| state.gate_result(&native, verdict, now_ms()));
                    run_effects(&shared, effects);
                });
            }
            Effect::Granted(grant) => shared.gate.granted(grant),
            Effect::Tell { method, params } => {
                tokio::spawn(async move {
                    let _ = tell(&shared, method, params).await;
                });
            }
            Effect::Steer { text } => {
                tokio::spawn(async move {
                    let _ = steer(&shared, json!([{ "type": "text", "text": text }])).await;
                });
            }
            Effect::StopTurn => {
                tokio::spawn(async move { stop_turn(&shared).await });
            }
            Effect::StopNative { turn } => {
                tokio::spawn(async move {
                    let _ = interrupt_native(&shared, &turn, CALL_TIMEOUT).await;
                });
            }
            Effect::Close => {
                tokio::spawn(async move { kill(&shared).await });
            }
        }
    }
    shared.emit(outputs);
}

/// Gives Muse an answer of the person. When it doesn't take it, the chat says so.
pub async fn tell(shared: &Shared, method: &str, params: Value) -> Result<(), CallError> {
    let told = shared.command(method, params, CALL_TIMEOUT).await;
    if let Err(error @ (CallError::Refused { .. } | CallError::Timeout)) = &told {
        let warning = format!("Muse didn't take the answer: {error}");
        let outputs = shared.state(|state| state.warn(warning, now_ms()));
        shared.emit(outputs);
    }
    told.map(|_| ())
}

pub async fn steer(shared: &Shared, input: Value) -> Result<(), CallError> {
    let Some(turn) = shared.state(|state| state.native_turn().map(str::to_owned)) else {
        return Err(CallError::Stopped("No turn is running.".to_owned()));
    };
    let answer = shared
        .command(
            "turn/steer",
            json!({ "expectedTurnId": turn, "input": input }),
            CALL_TIMEOUT,
        )
        .await?;
    if answer["turnId"].as_str() == Some(turn.as_str()) {
        Ok(())
    } else {
        Err(CallError::Stopped(
            "Muse gave the message to another turn.".to_owned(),
        ))
    }
}

pub async fn interrupt_native(
    shared: &Shared,
    turn: &str,
    wait: Duration,
) -> Result<(), CallError> {
    shared
        .command("turn/interrupt", json!({ "turnId": turn }), wait)
        .await
        .map(|_| ())
}

async fn stop_turn(shared: &Arc<Shared>) {
    if shared.state(|state| state.compacting()) {
        return shut(shared).await;
    }
    for native in shared.state(|state| state.native_turns()) {
        let _ = interrupt_native(shared, &native, CALL_TIMEOUT).await;
    }
}

pub async fn kill(shared: &Shared) {
    let control = shared
        .proc
        .lock()
        .await
        .as_ref()
        .map(|proc| Arc::clone(&proc.control));
    if let Some(control) = control {
        control.kill().await;
    }
}

async fn read_output(
    shared: Arc<Shared>,
    stdout: Stdout,
    control: Arc<dyn ProcessControl>,
    generation: u64,
) {
    let mut lines = BufReader::new(stdout).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let Ok(value) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        if let Some(observer) = shared.observer.as_ref() {
            observer(&value);
        }
        if value.get("method").is_some() {
            let effects = shared.state(|state| state.on_message(&value, now_ms()));
            run_effects(&shared, effects);
            continue;
        }
        let waiter = value["id"]
            .as_u64()
            .and_then(|id| lock(&shared.waiters).remove(&id));
        if let Some(waiter) = waiter {
            let answer = match value.get("error").filter(|error| !error.is_null()) {
                Some(error) => Err(CallError::Refused {
                    code: error["code"].as_i64().unwrap_or(0),
                    kind: error["data"]["kind"].as_str().map(str::to_owned),
                    message: redact_secrets(error["message"].as_str().unwrap_or("")),
                }),
                None => Ok(value.get("result").cloned().unwrap_or(Value::Null)),
            };
            let _ = waiter.send(answer);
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
    for (_, waiter) in lock(&shared.waiters).drain() {
        let _ = waiter.send(Err(CallError::Stopped(STOPPED_BEFORE_ANSWER.to_owned())));
    }
    let outputs = shared.state(|state| state.process_ended(now_ms()));
    shared.emit(outputs);
}

pub async fn ensure_process(shared: &Arc<Shared>) -> Result<(), String> {
    let mut proc = shared.proc.lock().await;
    let relaunch = lock(&shared.launch).relaunch;
    if proc.is_some() && !relaunch {
        return Ok(());
    }
    if let Some(old) = proc.take() {
        drop(old.stdin);
        if tokio::time::timeout(CLOSE_TIMEOUT, old.control.wait())
            .await
            .is_err()
        {
            old.control.kill().await;
        }
        let outputs = shared.state(|state| state.end_background(now_ms()));
        shared.emit(outputs);
    }
    let spec = {
        let mut launch = lock(&shared.launch);
        launch.relaunch = false;
        launch.told = None;
        launch::command(&launch.open)
    };
    let spawned = shared
        .spawner
        .spawn(spec)
        .await
        .map_err(|error| format!("Muse couldn't start: {error}"))?;
    let generation = shared.generation.fetch_add(1, Ordering::SeqCst) + 1;
    shared.next_id.store(0, Ordering::SeqCst);
    let reader = tokio::spawn(read_output(
        Arc::clone(shared),
        spawned.stdout,
        Arc::clone(&spawned.control),
        generation,
    ));
    *proc = Some(Proc {
        stdin: Some(spawned.stdin),
        control: spawned.control,
        generation,
        reader,
    });
    drop(proc);
    if let Err(error) = handshake(shared).await {
        shut(shared).await;
        return Err(error);
    }
    Ok(())
}

async fn handshake(shared: &Arc<Shared>) -> Result<(), String> {
    let hello = shared
        .call("initialize", launch::initialize(true), START_TIMEOUT)
        .await
        .map_err(|error| error.to_string())?;
    let takes_servers = launch::greeted(&hello)?;
    shared
        .write(&json!({ "jsonrpc": "2.0", "method": "initialized" }))
        .await?;
    let open = lock(&shared.launch).open.clone();
    let (servers, left) = launch::mcp_servers(&open.mcp);
    if !takes_servers && servers.as_object().is_some_and(|all| !all.is_empty()) {
        return Err(
            "This version of Muse can't use Misty's tools or your MCP servers. Update Muse and try again."
                .to_owned(),
        );
    }
    if !left.is_empty() {
        let warning = format!(
            "Muse only reaches MCP servers by a web address, so these aren't in this chat: {}.",
            left.join(", ")
        );
        let outputs = shared.state(|state| state.warn(warning, now_ms()));
        shared.emit(outputs);
    }
    let asks = launch::asks(&open.policy);
    let old = shared.state(|state| state.session().map(str::to_owned));
    let session = old.clone().unwrap_or_else(launch::new_id);
    let opened = match &old {
        Some(session) => shared
            .command(
                "session/resume",
                launch::session_resume(&open, session, &servers),
                CALL_TIMEOUT,
            )
            .await
            .map_err(|error| match &error {
                CallError::Refused { kind: Some(kind), .. }
                    if matches!(kind.as_str(), "sessionNotFound" | "notFound") =>
                {
                    "Muse doesn't have this chat's session on this computer any more. Start a new chat to go on."
                        .to_owned()
                }
                _ => error.to_string(),
            })?,
        None => shared
            .command(
                "session/start",
                launch::session_start(&open, &session, &servers),
                CALL_TIMEOUT,
            )
            .await
            .map_err(|error| error.to_string())?,
    };
    if opened["session"]["sessionId"].as_str() != Some(session.as_str()) {
        return Err("Muse opened another session than the one Misty asked for.".to_owned());
    }
    if opened["history"]["noneReason"] == "projectionUnavailable" {
        return Err("Muse couldn't read this chat's session.".to_owned());
    }
    if old.is_some() {
        shared
            .command(
                "session/setApprovalMode",
                json!({ "sessionId": session, "mode": asks.approval }),
                CALL_TIMEOUT,
            )
            .await
            .map_err(|error| error.to_string())?;
    }
    lock(&shared.launch).opened = Some(asks);
    let model = opened["session"]["modelId"].as_str();
    let output = shared.state(|state| {
        state.set_effort(open.selection.effort.clone());
        state.opened(&session, model, old.is_none())
    });
    shared.emit(vec![output]);
    // A turn an earlier server left behind belongs to nobody.
    if let Some(turn) = opened["session"]["activeTurnId"].as_str() {
        let _ = interrupt_native(shared, turn, CALL_TIMEOUT).await;
    }
    Ok(())
}

pub async fn shut(shared: &Arc<Shared>) {
    let proc = shared.proc.lock().await.take();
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

pub async fn send_turn(
    shared: &Arc<Shared>,
    native: &str,
    text: &str,
    attachments: &[Attachment],
) -> Result<(), CallError> {
    let open = lock(&shared.launch).open.clone();
    if let Some(model) = open.selection.model.as_deref() {
        if shared.state(|state| state.model() != Some(model)) {
            shared
                .command("session/setModel", launch::set_model(model), CALL_TIMEOUT)
                .await?;
            let output = shared.state(|state| state.set_model(model));
            shared.emit(vec![output]);
        }
    }
    let system = launch::system_part(&open);
    let compacted = shared.state(State::take_compacted);
    let is_new = compacted || lock(&shared.launch).told != system;
    let input = launch::input(
        system.as_deref().filter(|_| is_new),
        text,
        attachments,
    )
    .map_err(|message| CallError::Refused {
        code: 0,
        kind: None,
        message,
    })?;
    let mut params = launch::turn_start(&open, text, input);
    params["commandId"] = json!(native);
    let answer = shared.command("turn/start", params, CALL_TIMEOUT).await?;
    if answer["turnId"].as_str() != Some(native) {
        return Err(CallError::Stopped(
            "Muse started another turn than the one Misty asked for.".to_owned(),
        ));
    }
    lock(&shared.launch).told = system;
    shared.state(State::turn_accepted);
    shared.progress.notify_waiters();
    Ok(())
}

pub async fn compact(shared: &Arc<Shared>) -> Result<(), CallError> {
    let answer = shared
        .command("session/compact", json!({}), CALL_TIMEOUT)
        .await?;
    if answer["status"] != "accepted" {
        let why = answer["reason"]
            .as_str()
            .filter(|why| !why.trim().is_empty())
            .unwrap_or("Muse has nothing to shorten in this chat yet.");
        let outputs = shared.state(|state| state.not_compacted(why, now_ms()));
        shared.emit(outputs);
    }
    Ok(())
}
