//! Muse's running server: starting and closing it, what is sent to it, and what it says.

use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use misty_core::clock::now_ms;
use serde_json::{json, Value};
use tokio::sync::Notify;

use crate::engine::gate::{GateVerdict, SharedGate};
use crate::engine::guard;
use crate::engine::harness::OpenSession;
use crate::engine::items::Attachment;
use crate::engine::lock;
use crate::engine::output::{EngineOutput, Failure, FailureClass, OutputSink};
use crate::engine::process::{folders, CallError, Observer, Output, Process, Setup};
use crate::engine::providers::acp::client_policy;

use super::translate::{Effect, State};
use super::{launch, limits};

const START_TIMEOUT: Duration = Duration::from_secs(20);
pub const CALL_TIMEOUT: Duration = Duration::from_secs(30);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(10);

/// How a turn that Muse didn't take failed.
pub fn failure_of(error: &CallError) -> Failure {
    match error {
        CallError::Refused { kind, message, .. } => limits::failure_of(
            &json!({ "kind": kind, "message": message }),
            None,
            &[],
            now_ms(),
        ),
        _ => Failure::new(FailureClass::TransportError, &error.to_string()),
    }
}

pub struct Launch {
    pub open: OpenSession,
    /// Misty's instructions, as Muse last had them in this session.
    told: Option<String>,
}

pub struct Shared {
    out: OutputSink,
    gate: SharedGate,
    observer: Option<Observer>,
    pub interrupt_timeout: Duration,
    write_roots: Vec<PathBuf>,
    state: Mutex<State>,
    pub launch: Mutex<Launch>,
    pub process: Process,
    pub progress: Notify,
}

impl Shared {
    pub fn new(setup: Setup, open: OpenSession, out: OutputSink) -> Self {
        let session = open
            .resume
            .as_ref()
            .map(|native| native.session_id.clone())
            .filter(|session| !session.is_empty());
        Self {
            out,
            gate: setup.gate,
            observer: setup.observer,
            interrupt_timeout: setup.interrupt_timeout,
            write_roots: folders(&open.folder, &setup.writable),
            state: Mutex::new(State::new(open.thread.clone(), session)),
            launch: Mutex::new(Launch { open, told: None }),
            process: Process::new("Muse", setup.spawner, CLOSE_TIMEOUT),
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

    /// Sends a request now. What comes back waits for its answer.
    fn ask(
        &self,
        method: &str,
        params: Value,
        wait: Duration,
    ) -> impl Future<Output = Result<Value, CallError>> + Send + 'static {
        let request = json!({ "jsonrpc": "2.0", "method": method, "params": params });
        self.process.call(request, wait)
    }

    /// Asks Muse to do something, at once as `ask` does. Each of these has an ID of its own, so Muse never does one
    /// twice.
    fn command(
        &self,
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
            Effect::Reply(frame) => drop(shared.process.lines.send(frame)),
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
                tokio::spawn(async move { shared.process.kill().await });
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
        if let Err(error @ (CallError::Refused { .. } | CallError::Timeout(_))) = &told {
            let warning = format!("Muse didn't take the answer: {error}");
            let outputs = shared.state(|state| state.book.warn(warning, now_ms()));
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
        return shared.process.close().await;
    }
    for native in shared.state(|state| state.native_turns()) {
        let _ = interrupt_native(shared, &native, CALL_TIMEOUT).await;
    }
}

async fn read_output(shared: Arc<Shared>, mut output: Output) {
    while let Some(value) = output.json(shared.observer.as_ref()).await {
        if value.get("method").is_some() {
            let effects = shared.state(|state| state.on_message(&value, now_ms()));
            run_effects(&shared, effects);
        } else {
            shared.process.answer(&value["id"].to_string(), value);
        }
    }
    if shared.process.ended(output).await.is_some() {
        let outputs = shared.state(|state| state.process_ended(now_ms()));
        shared.emit(outputs);
    }
}

pub async fn ensure_process(shared: &Arc<Shared>) -> Result<(), String> {
    let Some(start) = shared.process.start().await else {
        return Ok(());
    };
    let spec = {
        let mut launch = lock(&shared.launch);
        launch.told = None;
        launch::command(&launch.open)
    };
    start
        .run(spec, (), |output| read_output(Arc::clone(shared), output))
        .await
        .map_err(|error| format!("Muse couldn't start: {error}"))?;
    let ready = handshake(shared).await;
    if ready.is_err() {
        shared.process.close().await;
    }
    ready
}

async fn handshake(shared: &Arc<Shared>) -> Result<(), String> {
    let hello = shared
        .ask("initialize", launch::initialize(true), START_TIMEOUT)
        .await
        .map_err(|error| error.to_string())?;
    let takes_servers = launch::greeted(&hello)?;
    shared
        .process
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
        let outputs = shared.state(|state| state.book.warn(warning, now_ms()));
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
