//! Agents that speak lines of JSON of their own instead of ACP: Pi, which stays open between turns,
//! and Amp, which starts anew for each one.

pub mod translate;

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{oneshot, watch};

use crate::engine::engine::EngineKind;
use crate::engine::gate::{AskEverything, GateVerdict, SharedGate};
use crate::engine::harness::{
    AdapterError, EngineSession, ForkInput, InterruptError, NativeSession, OpenSession,
    RequestAnswer, RollbackTarget, Snapshot, SteerError, SteerInput, TurnInput,
};
use crate::engine::ids::{RequestId, TurnId};
use crate::engine::items::Attachment;
use crate::engine::line_writer::LineWriter;
use crate::engine::lock;
use crate::engine::modes;
use crate::engine::output::{EngineOutput, OutputSink};
use crate::engine::pictures;
use crate::engine::providers::acp::{client_policy, image_block};
use crate::engine::providers::pi;
use crate::engine::transport::{CommandSpec, ProcessControl, Spawner};
use misty_core::clock::now_ms;

use translate::State;

pub const INTERRUPT_TIMEOUT: Duration = Duration::from_secs(10);
pub const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
pub const START_TIMEOUT: Duration = Duration::from_secs(60);
const CLEAR_TIMEOUT: Duration = Duration::from_secs(2);

pub type Observer = Arc<dyn Fn(&Value) + Send + Sync>;

#[derive(Clone)]
pub struct JsonlAdapter {
    kind: EngineKind,
    spawner: Arc<dyn Spawner>,
    observer: Option<Observer>,
    interrupt_timeout: Duration,
    gate: SharedGate,
    writable: Vec<PathBuf>,
}

impl JsonlAdapter {
    pub fn new(kind: EngineKind, spawner: Arc<dyn Spawner>) -> Self {
        Self {
            kind,
            spawner,
            observer: None,
            interrupt_timeout: INTERRUPT_TIMEOUT,
            gate: Arc::new(AskEverything),
            writable: Vec::new(),
        }
    }

    pub fn with_gate(mut self, gate: SharedGate, writable: Vec<PathBuf>) -> Self {
        self.gate = gate;
        self.writable = writable;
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

    pub fn open(&self, input: OpenSession, out: OutputSink) -> JsonlSession {
        let native = input
            .resume
            .as_ref()
            .map(|native| native.session_id.clone());
        let mut write_roots = vec![input.folder.clone()];
        write_roots.extend(self.writable.iter().map(|dir| input.folder.join(dir)));
        let mut roots = write_roots.clone();
        roots.extend(input.extra_dirs.iter().map(|dir| input.folder.join(dir)));
        let (ended, _) = watch::channel(0u64);
        let state =
            State::new(self.kind, input.thread.clone(), native).with_pictures(pictures::folder());
        let shared = Arc::new(Shared {
            kind: self.kind,
            out,
            spawner: Arc::clone(&self.spawner),
            observer: self.observer.clone(),
            interrupt_timeout: self.interrupt_timeout,
            state: Mutex::new(state),
            launch: Mutex::new(input),
            gate: Arc::clone(&self.gate),
            roots,
            write_roots,
            waiters: Mutex::new(HashMap::new()),
            lines: LineWriter::new(self.kind.display_name()),
            steers: AtomicU64::new(0),
            proc: tokio::sync::Mutex::new(None),
            ended,
        });
        JsonlSession { shared }
    }
}

struct Proc {
    control: Arc<dyn ProcessControl>,
    reader: tokio::task::JoinHandle<()>,
    /// Holds Pi's extension for as long as Pi runs.
    _files: Option<tempfile::TempDir>,
}

struct Shared {
    kind: EngineKind,
    out: OutputSink,
    spawner: Arc<dyn Spawner>,
    observer: Option<Observer>,
    interrupt_timeout: Duration,
    state: Mutex<State>,
    launch: Mutex<OpenSession>,
    gate: SharedGate,
    roots: Vec<PathBuf>,
    write_roots: Vec<PathBuf>,
    waiters: Mutex<HashMap<String, oneshot::Sender<Value>>>,
    lines: LineWriter,
    steers: AtomicU64,
    proc: tokio::sync::Mutex<Option<Proc>>,
    ended: watch::Sender<u64>,
}

impl Shared {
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

    /// Pi stays open between turns and takes commands. Amp gets its prompt and ends.
    fn stays(&self) -> bool {
        self.kind == EngineKind::PI
    }

    /// Sends Pi a command and waits for its answer.
    async fn ask_pi(&self, command: &str) -> Result<Value, AdapterError> {
        self.ask_pi_as(format!("misty-{command}"), json!({ "type": command }))
            .await
    }

    /// `id` starts with `misty-`, so a late answer is never taken for the turn's.
    async fn ask_pi_as(&self, id: String, mut command: Value) -> Result<Value, AdapterError> {
        command["id"] = json!(id);
        let (send, receive) = oneshot::channel();
        lock(&self.waiters).insert(id.clone(), send);
        if let Err(error) = self.lines.send(&command).await {
            lock(&self.waiters).remove(&id);
            return Err(AdapterError::Transport(error));
        }
        match tokio::time::timeout(START_TIMEOUT, receive).await {
            Ok(Ok(value)) if value["success"] == true => Ok(value["data"].clone()),
            Ok(Ok(value)) => Err(AdapterError::Protocol(
                value["error"]
                    .as_str()
                    .unwrap_or("Pi refused to start.")
                    .to_owned(),
            )),
            Ok(Err(_)) => Err(AdapterError::SessionStopped),
            Err(_) => Err(AdapterError::Transport("Pi didn't answer.".into())),
        }
    }

    /// Answers for the person where the mode they chose already does. A refusal always stands.
    fn by_mode(&self, call: &Value, verdict: GateVerdict) -> GateVerdict {
        if verdict != GateVerdict::Ask {
            return verdict;
        }
        let policy = lock(&self.launch).policy.clone();
        let support = modes::support(self.kind, policy.sandboxed, &[]);
        let mode = support.resolve(Some(policy.mode()));
        match client_policy::verdict(call, &self.roots, false) {
            GateVerdict::Allow => GateVerdict::Allow,
            _ => client_policy::verdict_by_mode(call, &self.write_roots, mode),
        }
    }
}

fn run_pi(shared: &Arc<Shared>, effects: Vec<pi::Effect>) {
    let mut outputs = Vec::new();
    for effect in effects {
        match effect {
            pi::Effect::Out(output) => outputs.push(output),
            pi::Effect::Write(line) => drop(shared.lines.send(line)),
            pi::Effect::Gate {
                native,
                ask,
                granted,
            } => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    let call = ask.input.clone();
                    let verdict =
                        crate::engine::guard::gate::ask(&shared.gate, *ask, granted).await;
                    let verdict = shared.by_mode(&call, verdict);
                    let effects =
                        shared.state(|state| state.pi_verdict(&native, verdict, now_ms()));
                    run_pi(&shared, effects);
                });
            }
            pi::Effect::Granted(grant) => shared.gate.granted(grant),
            pi::Effect::Abort => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move { abort_pi(&shared).await });
            }
            pi::Effect::Expire { native, after } => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    tokio::time::sleep(after).await;
                    let effects = shared.state(|state| state.pi_question_over(&native, now_ms()));
                    run_pi(&shared, effects);
                });
            }
            pi::Effect::NoWake { after } => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    tokio::time::sleep(after).await;
                    let outputs = shared.state(State::pi_no_wake);
                    shared.emit(outputs);
                });
            }
        }
    }
    shared.emit(outputs);
}

async fn clear_pi_queue(shared: &Arc<Shared>) {
    let clear = json!({ "id": "misty-clear_queue", "type": "clear_queue" });
    let _ = shared.lines.send(clear).await;
}

async fn abort_pi(shared: &Arc<Shared>) {
    for line in shared.state(State::pi_let_go) {
        let _ = shared.lines.send(line).await;
    }
    // A message Pi hasn't read would start another run after the stop.
    let clear = shared.ask_pi("clear_queue");
    if let Ok(Ok(left)) = tokio::time::timeout(CLEAR_TIMEOUT, clear).await {
        let outputs = shared.state(|state| state.pi_unread(&left, now_ms()));
        shared.emit(outputs);
    }
    let _ = shared.lines.send(json!({ "type": "abort" })).await;
}

#[allow(
    clippy::disallowed_methods,
    reason = "writes Misty's own extension into a new private folder"
)]
fn write_extension() -> std::io::Result<(tempfile::TempDir, PathBuf)> {
    let dir = tempfile::Builder::new().prefix("misty-pi-").tempdir()?;
    let path = dir.path().join("misty-approvals.ts");
    std::fs::write(&path, pi::EXTENSION)?;
    Ok((dir, path))
}

fn pi_images(attachments: &[Attachment]) -> Vec<Value> {
    attachments.iter().filter_map(image_block).collect()
}

pub fn build_command(
    kind: EngineKind,
    open: &OpenSession,
    native_session: Option<&str>,
) -> CommandSpec {
    let session = native_session.filter(|id| !id.is_empty());
    let args = if kind == EngineKind::PI {
        pi_args(open, session)
    } else {
        amp_args(open, session)
    };
    CommandSpec {
        program: open.binary.clone(),
        args,
        env: open.env.clone(),
        cwd: open.folder.clone(),
    }
}

fn amp_args(open: &OpenSession, session: Option<&str>) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::new();
    if let Some(session) = session {
        args.extend(["threads", "continue", session].map(OsString::from));
    }
    args.extend(["--execute", "--stream-json"].map(OsString::from));
    if open.policy.mode() == modes::MistyMode::FullAccess {
        args.push("--dangerously-allow-all".into());
    }
    if let Some(model) = chosen(&open.selection.model) {
        args.extend(["--mode", model].map(OsString::from));
    }
    add_missing(&mut args, &open.args);
    args
}

fn pi_args(open: &OpenSession, session: Option<&str>) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["--mode", "rpc"].map(OsString::from).into();
    for (flag, value) in [
        ("--model", chosen(&open.selection.model)),
        ("--thinking", chosen(&open.selection.effort)),
        ("--append-system-prompt", open.system.as_deref()),
        ("--session", session),
    ] {
        if let Some(value) = value.filter(|value| !value.is_empty()) {
            args.extend([flag, value].map(OsString::from));
        }
    }
    add_missing(&mut args, &open.args);
    args
}

fn chosen(value: &Option<String>) -> Option<&str> {
    value
        .as_deref()
        .filter(|id| !id.is_empty() && *id != "default")
}

fn add_missing(args: &mut Vec<OsString>, extra: &[OsString]) {
    for arg in extra {
        if !args.contains(arg) {
            args.push(arg.clone());
        }
    }
}

async fn read_output(
    shared: Arc<Shared>,
    stdout: crate::engine::transport::Stdout,
    control: Arc<dyn ProcessControl>,
) {
    let mut lines = BufReader::new(stdout).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if let Some(observer) = shared.observer.as_ref() {
            if let Ok(value) = serde_json::from_str::<Value>(line.trim()) {
                observer(&value);
            }
        }
        if shared.stays() {
            let value = serde_json::from_str::<Value>(line.trim()).unwrap_or_default();
            if value["type"] == "extension_ui_request" {
                let effects = shared.state(|state| state.pi_asks(&value, now_ms()));
                run_pi(&shared, effects);
                continue;
            }
            let waiter = value["id"]
                .as_str()
                .filter(|_| value["type"] == "response")
                .and_then(|id| lock(&shared.waiters).remove(id));
            if let Some(waiter) = waiter {
                let _ = waiter.send(value);
                continue;
            }
            if shared.state(|state| state.pi_prompt_waits(&value)) {
                continue;
            }
            if let Some(prompt) = shared.state(|state| state.pi_prompt_again(&value)) {
                drop(shared.lines.send(prompt));
            }
        }
        let outputs = shared.state(|state| state.on_line(&line, now_ms()));
        shared.emit(outputs);
    }
    let exit_code = control.wait().await;
    {
        let mut proc = shared.proc.lock().await;
        shared.lines.close();
        *proc = None;
    }
    lock(&shared.waiters).clear();
    shared.state(State::pi_let_go);
    let outputs = shared.state(|state| state.on_process_exit(exit_code, now_ms()));
    shared.emit(outputs);
}

#[derive(Clone)]
pub struct JsonlSession {
    shared: Arc<Shared>,
}

impl JsonlSession {
    pub fn native_session(&self) -> Option<String> {
        self.shared
            .state(|state| state.native_session().map(str::to_owned))
    }

    pub fn open_turn(&self) -> Option<TurnId> {
        self.shared.state(|state| state.open_turn().cloned())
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

    /// Starts Pi with Misty's extension and checks that it loaded, before anything is asked of it.
    async fn ensure_persistent_process(&self) -> Result<(), AdapterError> {
        if self.running().await {
            return Ok(());
        }
        let known = self.native_session();
        let started = match self.start_pi(known.as_deref()).await {
            // Pi closes at once when the session it is given is gone.
            Err(AdapterError::SessionStopped | AdapterError::Transport(_)) if known.is_some() => {
                self.shut().await;
                self.start_pi(None).await
            }
            started => started,
        };
        if started.is_err() {
            self.stop_now().await;
        }
        started
    }

    async fn stop_now(&self) {
        let control = {
            let proc = self.shared.proc.lock().await;
            self.shared.lines.abandon();
            proc.as_ref().map(|proc| Arc::clone(&proc.control))
        };
        if let Some(control) = control {
            control.kill().await;
        }
        self.shut().await;
    }

    async fn start_pi(&self, session: Option<&str>) -> Result<(), AdapterError> {
        let (files, extension) =
            write_extension().map_err(|error| AdapterError::Transport(error.to_string()))?;
        self.launch_pi(session, files, &extension).await?;
        let listed = self.shared.ask_pi("get_commands").await?;
        let loaded = listed["commands"]
            .as_array()
            .is_some_and(|commands| commands.iter().any(|command| command["name"] == pi::READY));
        if !loaded {
            return Err(AdapterError::Protocol(
                "Pi didn't load Misty's approval step, so it could act without asking. Update Pi and try again.".into(),
            ));
        }
        let state = self.shared.ask_pi("get_state").await?;
        let text = |value: &Value| value.as_str().map(str::to_owned);
        let outputs = self.shared.state(|kept| {
            kept.pi_context_window(state["model"]["contextWindow"].as_u64());
            kept.emit_session(text(&state["sessionId"]), text(&state["model"]["id"]))
        });
        self.shared.emit(outputs);
        Ok(())
    }

    async fn launch_pi(
        &self,
        session: Option<&str>,
        files: tempfile::TempDir,
        extension: &Path,
    ) -> Result<(), AdapterError> {
        let mut proc = self.shared.proc.lock().await;
        let open = lock(&self.shared.launch).clone();
        let mut spec = build_command(self.shared.kind, &open, session);
        spec.arg("--extension").arg(extension);
        let spawned = self
            .shared
            .spawner
            .spawn(spec)
            .await
            .map_err(|error| AdapterError::Transport(error.to_string()))?;
        self.shared.lines.open(spawned.stdin);
        let reader = tokio::spawn(read_output(
            Arc::clone(&self.shared),
            spawned.stdout,
            Arc::clone(&spawned.control),
        ));
        *proc = Some(Proc {
            control: spawned.control,
            reader,
            _files: Some(files),
        });
        Ok(())
    }

    async fn spawn_turn_process(&self, input: &TurnInput) -> Result<(), AdapterError> {
        self.shut().await;
        let open = lock(&self.shared.launch).clone();
        let native = self.native_session();
        let spec = build_command(self.shared.kind, &open, native.as_deref());
        let spawned = self
            .shared
            .spawner
            .spawn(spec)
            .await
            .map_err(|error| AdapterError::Transport(error.to_string()))?;
        // It reads its input to the end before it starts.
        self.shared.lines.open(spawned.stdin);
        let prompt = input.text.strip_suffix('\n').unwrap_or(&input.text);
        let written = self.shared.lines.send(prompt).await;
        self.shared.lines.close();
        written.map_err(AdapterError::Transport)?;
        let reader = tokio::spawn(read_output(
            Arc::clone(&self.shared),
            spawned.stdout,
            Arc::clone(&spawned.control),
        ));
        *self.shared.proc.lock().await = Some(Proc {
            control: spawned.control,
            reader,
            _files: None,
        });
        Ok(())
    }
}

impl EngineSession for JsonlSession {
    fn start_turn(&mut self, input: TurnInput) -> BoxFuture<'_, Result<(), AdapterError>> {
        Box::pin(async move {
            if self.open_turn().is_some() {
                return Err(AdapterError::ThreadInUse);
            }
            let outputs = self
                .shared
                .state(|state| state.begin_turn(&input, now_ms()));
            self.shared.emit(outputs);
            let started = if self.shared.stays() {
                match self.ensure_persistent_process().await {
                    Ok(()) => {
                        // What an earlier turn left open has nobody to answer it now.
                        for line in self.shared.state(State::pi_let_go) {
                            let _ = self.shared.lines.send(line).await;
                        }
                        let images = pi_images(&input.attachments);
                        let cmd = self
                            .shared
                            .state(|state| state.pi_prompt(&input.text, images));
                        self.shared
                            .lines
                            .send(cmd)
                            .await
                            .map_err(AdapterError::Transport)
                    }
                    Err(err) => Err(err),
                }
            } else {
                self.spawn_turn_process(&input).await
            };
            if let Err(error) = started {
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
            if !self.shared.stays() {
                return Err(SteerError::Unsupported);
            }
            self.shared.state(|state| state.pi_steer(&input))?;
            let mut command = json!({
                "type": "prompt",
                "message": input.text,
                "streamingBehavior": "steer",
            });
            let images = pi_images(&input.attachments);
            if !images.is_empty() {
                command["images"] = json!(images);
            }
            let id = self.shared.steers.fetch_add(1, Ordering::Relaxed);
            let said = self
                .shared
                .ask_pi_as(format!("misty-steer-{id}"), command)
                .await;
            let client = input.client_message_id.as_str();
            let taken = match said {
                Ok(taken) => taken,
                Err(error) => {
                    self.shared.state(|state| state.pi_steer_refused(client));
                    return Err(match error {
                        AdapterError::Protocol(why) => SteerError::Declined(why),
                        _ => SteerError::NotActive,
                    });
                }
            };
            let shown = self
                .shared
                .state(|state| state.pi_steer_taken(&input.turn, client, now_ms()));
            if let Some(outputs) = shown {
                self.shared.emit(outputs);
                return Ok(());
            }
            // The turn ended first. The message goes back to the queue, so Pi must not act on it too.
            clear_pi_queue(&self.shared).await;
            if taken["disposition"] == "started" {
                let _ = self.shared.ask_pi("abort").await;
            }
            Err(SteerError::NotActive)
        })
    }

    fn interrupt(&mut self, turn: TurnId) -> BoxFuture<'_, Result<(), InterruptError>> {
        Box::pin(async move {
            if self.open_turn().as_ref() != Some(&turn) {
                return Err(InterruptError::NotActive);
            }
            let mut ended = self.shared.ended.subscribe();
            ended.borrow_and_update();
            self.shared.state(State::mark_stopped);
            let compacts = self.shared.state(|state| state.pi_compacts());
            if self.shared.stays() && !compacts {
                abort_pi(&self.shared).await;
            }
            if let Some(control) = self
                .shared
                .proc
                .lock()
                .await
                .as_ref()
                .map(|proc| Arc::clone(&proc.control))
            {
                if compacts || !self.shared.stays() {
                    control.kill().await;
                }
            }
            match tokio::time::timeout(self.shared.interrupt_timeout, ended.changed()).await {
                Ok(_) => Ok(()),
                Err(_) => {
                    if let Some(control) = self
                        .shared
                        .proc
                        .lock()
                        .await
                        .as_ref()
                        .map(|proc| Arc::clone(&proc.control))
                    {
                        control.kill().await;
                    }
                    Err(InterruptError::Timeout)
                }
            }
        })
    }

    fn force_stop(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.shared.state(State::mark_stopped);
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
                .state(|state| state.pi_answer(&request, answer, by, now_ms()))
                .ok_or(AdapterError::UnknownRequest(request))?;
            run_pi(&self.shared, effects);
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
                    let thread = lock(&self.shared.launch).thread.clone();
                    let kind = self.shared.kind;
                    self.shared.state(|state| {
                        *state = State::new(kind, thread, None).with_pictures(pictures::folder());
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
        self.shared.state(|state| state.pi_pending())
    }

    fn close(self: Box<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            self.shut().await;
        })
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "pi_tests.rs"]
mod pi_tests;
