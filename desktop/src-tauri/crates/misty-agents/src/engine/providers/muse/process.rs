//! Muse's running server: starting and closing it, what is sent to it, and what it says.

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use misty_core::clock::now_ms;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{oneshot, Notify};

use crate::engine::gate::{GateVerdict, SharedGate};
use crate::engine::guard;
use crate::engine::harness::OpenSession;
use crate::engine::items::Attachment;
use crate::engine::line_writer::LineWriter;
use crate::engine::lock;
use crate::engine::output::{EngineOutput, Failure, FailureClass, OutputSink};
use crate::engine::providers::acp::client_policy;
use crate::engine::redact::redact_secrets;
use crate::engine::transport::{ProcessControl, Spawner, Stdout};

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
    /// Misty's instructions, as Muse last had them in this session.
    told: Option<String>,
}

struct Proc {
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
    lines: LineWriter,
    waiters: Mutex<HashMap<u64, Waiter>>,
    next_id: AtomicU64,
    generation: AtomicU64,
    pub progress: Notify,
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
            launch: Mutex::new(Launch { open, told: None }),
            proc: tokio::sync::Mutex::new(None),
            lines: LineWriter::new("Muse"),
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

    /// Sends a request now. What comes back waits for its answer.
    fn ask(
        self: &Arc<Self>,
        method: &str,
        params: Value,
        wait: Duration,
    ) -> impl Future<Output = Result<Value, CallError>> + Send + 'static {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let (send, receive) = oneshot::channel();
        lock(&self.waiters).insert(id, send);
        let written = self
            .lines
            .send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        let shared = Arc::clone(self);
        async move {
            if let Err(error) = written.await {
                lock(&shared.waiters).remove(&id);
                return Err(CallError::Stopped(error));
            }
            match tokio::time::timeout(wait, receive).await {
                Ok(answered) => answered
                    .unwrap_or_else(|_| Err(CallError::Stopped(STOPPED_BEFORE_ANSWER.to_owned()))),
                Err(_) => {
                    lock(&shared.waiters).remove(&id);
                    Err(CallError::Timeout)
                }
            }
        }
    }

    /// Asks Muse to do something, at once as `ask` does. Each of these has an ID of its own, so Muse never does one
    /// twice.
    fn command(
        self: &Arc<Self>,
        method: &str,
        mut params: Value,
        wait: Duration,
    ) -> impl Future<Output = Result<Value, CallError>> + Send + 'static {
        if params["sessionId"].is_null() {
            params["sessionId"] = json!(self.state(|state| state.session().map(str::to_owned)));
        }
        if params["commandId"].is_null() {
            params["commandId"] = json!(launch::new_id());
        }
        let asked = (!params["sessionId"].is_null()).then(|| self.ask(method, params, wait));
        async move {
            match asked {
                Some(asked) => asked.await,
                None => Err(CallError::Stopped("Muse opened no session.".to_owned())),
            }
        }
    }
}

/// Answers for the person where the mode they chose already does. A refusal always stands, and so does what only a
/// person may allow.
fn by_mode(shared: &Shared, call: &Value, person_only: bool, verdict: GateVerdict) -> GateVerdict {
    match verdict {
        GateVerdict::Deny(why) => GateVerdict::Deny(why),
        GateVerdict::Hold(why) => GateVerdict::Hold(why),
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
            Effect::Reply(frame) => drop(shared.lines.send(frame)),
            Effect::Gate {
                native,
                call,
                person_only,
                ask,
                granted,
            } => {
                tokio::spawn(async move {
                    let verdict = guard::gate::ask(&shared.gate, *ask, granted).await;
                    let verdict = by_mode(&shared, &call, person_only, verdict);
                    let effects =
                        shared.state(|state| state.gate_result(&native, verdict, now_ms()));
                    run_effects(&shared, effects);
                });
            }
            Effect::Granted(grant) => shared.gate.granted(grant),
            Effect::Tell { method, params } => {
                tokio::spawn(tell(&shared, method, params));
            }
            Effect::Steer { text } => {
                tokio::spawn(steer(&shared, json!([{ "type": "text", "text": text }])));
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
pub fn tell(
    shared: &Arc<Shared>,
    method: &str,
    params: Value,
) -> impl Future<Output = Result<(), CallError>> + Send + 'static {
    let told = shared.command(method, params, CALL_TIMEOUT);
    let shared = Arc::clone(shared);
    async move {
        let told = told.await;
        if let Err(error @ (CallError::Refused { .. } | CallError::Timeout)) = &told {
            let warning = format!("Muse didn't take the answer: {error}");
            let outputs = shared.state(|state| state.warn(warning, now_ms()));
            shared.emit(outputs);
        }
        told.map(|_| ())
    }
}

pub fn steer(
    shared: &Arc<Shared>,
    input: Value,
) -> impl Future<Output = Result<(), CallError>> + Send + 'static {
    let turn = shared.state(|state| state.native_turn().map(str::to_owned));
    let asked = turn.map(|turn| {
        let params = json!({ "expectedTurnId": turn, "input": input });
        (turn, shared.command("turn/steer", params, CALL_TIMEOUT))
    });
    async move {
        let Some((turn, asked)) = asked else {
            return Err(CallError::Stopped("No turn is running.".to_owned()));
        };
        if asked.await?["turnId"].as_str() == Some(turn.as_str()) {
            Ok(())
        } else {
            Err(CallError::Stopped(
                "Muse gave the message to another turn.".to_owned(),
            ))
        }
    }
}

pub async fn interrupt_native(
    shared: &Arc<Shared>,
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
    let control = {
        let proc = shared.proc.lock().await;
        shared.lines.abandon();
        proc.as_ref().map(|proc| Arc::clone(&proc.control))
    };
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
    for (_, waiter) in lock(&shared.waiters).drain() {
        let _ = waiter.send(Err(CallError::Stopped(STOPPED_BEFORE_ANSWER.to_owned())));
    }
    let outputs = shared.state(|state| state.process_ended(now_ms()));
    shared.emit(outputs);
}

pub async fn ensure_process(shared: &Arc<Shared>) -> Result<(), String> {
    let mut proc = shared.proc.lock().await;
    if proc.is_some() {
        return Ok(());
    }
    let spec = {
        let mut launch = lock(&shared.launch);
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
    shared.lines.open(spawned.stdin);
    *proc = Some(Proc {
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
        .ask("initialize", launch::initialize(true), START_TIMEOUT)
        .await
        .map_err(|error| error.to_string())?;
    let takes_servers = launch::greeted(&hello)?;
    shared
        .lines
        .send(json!({ "jsonrpc": "2.0", "method": "initialized" }))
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
    let proc = {
        let mut proc = shared.proc.lock().await;
        shared.lines.close();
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
    let input = launch::input(system.as_deref().filter(|_| is_new), text, attachments).map_err(
        |message| CallError::Refused {
            code: 0,
            kind: None,
            message,
        },
    )?;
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
