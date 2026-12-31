//! Dedicated JSON-line / stream-json wire adapter for CLIs that don't speak ACP natively
//! (e.g., `cursor-agent --print --output-format stream-json`, `pi --mode rpc`, or custom JSONL tools).

pub mod translate;

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{oneshot, watch};

use crate::engine::capabilities::Capabilities;
use crate::engine::engine::{AcpFlavor, EngineKind};
use crate::engine::gate::{AskEverything, GateVerdict, SharedGate};
use crate::engine::harness::{
    AdapterError, Applied, EngineAdapter, EngineSession, ForkInput, InterruptError, NativeSession,
    OpenSession, RequestAnswer, RollbackTarget, RuntimePolicy, Selection, Snapshot, SteerError,
    SteerInput, TurnInput,
};
use crate::engine::ids::{RequestId, TurnId};
use crate::engine::items::Attachment;
use crate::engine::modes::{self, ModeSupport};
use crate::engine::output::{EngineOutput, OutputSink};
use crate::engine::providers::{acp::client_policy, pi};
use crate::engine::transport::{CommandSpec, ProcessControl, Spawner, Stdin};
use misty_core::clock::now_ms;

pub use translate::JsonlProtocol;
use translate::State;

pub const INTERRUPT_TIMEOUT: Duration = Duration::from_secs(10);
pub const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
pub const START_TIMEOUT: Duration = Duration::from_secs(60);
const CLEAR_TIMEOUT: Duration = Duration::from_secs(2);

pub type Observer = Arc<dyn Fn(&Value) + Send + Sync>;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Clone)]
pub struct JsonlAdapter {
    kind: EngineKind,
    protocol: JsonlProtocol,
    spawner: Arc<dyn Spawner>,
    observer: Option<Observer>,
    interrupt_timeout: Duration,
    gate: SharedGate,
    writable: Vec<PathBuf>,
}

impl JsonlAdapter {
    pub fn new(kind: EngineKind, protocol: JsonlProtocol, spawner: Arc<dyn Spawner>) -> Self {
        Self {
            kind,
            protocol,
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
        let caps = Capabilities::for_engine(self.kind);
        let state = State::new(self.kind, self.protocol, input.thread.clone(), native)
            .with_pictures(pictures_folder());
        let shared = Arc::new(Shared {
            kind: self.kind,
            protocol: self.protocol,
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
            relaunch: AtomicBool::new(false),
            steers: AtomicU64::new(0),
            proc: tokio::sync::Mutex::new(None),
            ended,
        });
        JsonlSession { shared, caps }
    }
}

impl EngineAdapter for JsonlAdapter {
    fn engine(&self) -> EngineKind {
        self.kind
    }

    fn static_capabilities(&self) -> Capabilities {
        Capabilities::for_engine(self.kind)
    }

    fn modes(&self, caps: &Capabilities, sandboxed: bool) -> ModeSupport {
        modes::support(self.kind, caps, sandboxed, &[])
    }

    fn needs_own_turn(&self, _text: &str) -> bool {
        false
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

struct Proc {
    stdin: Option<Stdin>,
    control: Arc<dyn ProcessControl>,
    reader: tokio::task::JoinHandle<()>,
    /// Holds Pi's extension for as long as Pi runs.
    _files: Option<tempfile::TempDir>,
}

struct Shared {
    kind: EngineKind,
    protocol: JsonlProtocol,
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
    relaunch: AtomicBool,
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

    async fn write_line(&self, line: &str) -> Result<(), String> {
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
        if let Err(error) = self.write_line(&command.to_string()).await {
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
        let caps = Capabilities::for_engine(self.kind);
        let support = modes::support(self.kind, &caps, policy.sandboxed, &[]);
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
            pi::Effect::Write(line) => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    let _ = shared.write_line(&line).await;
                });
            }
            pi::Effect::Gate { native, ask } => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    let call = ask.input.clone();
                    let verdict = shared.by_mode(&call, shared.gate.decide(*ask).await);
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
    let _ = shared.write_line(&clear.to_string()).await;
}

async fn abort_pi(shared: &Arc<Shared>) {
    for line in shared.state(State::pi_let_go) {
        let _ = shared.write_line(&line).await;
    }
    // A message Pi hasn't read would start another run after the stop.
    let clear = shared.ask_pi("clear_queue");
    if let Ok(Ok(left)) = tokio::time::timeout(CLEAR_TIMEOUT, clear).await {
        let outputs = shared.state(|state| state.pi_unread(&left, now_ms()));
        shared.emit(outputs);
    }
    let _ = shared
        .write_line(&json!({ "type": "abort" }).to_string())
        .await;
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
    attachments
        .iter()
        .filter_map(|file| Some((file.mime.as_deref()?, file.data.as_deref()?)))
        .filter(|(mime, _)| mime.starts_with("image/"))
        .map(|(mime, data)| json!({ "type": "image", "data": data, "mimeType": mime }))
        .collect()
}

/// The folder of step pictures Misty's windows may show.
fn pictures_folder() -> Option<PathBuf> {
    misty_core::files::paths::misty_shared_dir("engines").map(|home| home.join("step-pictures"))
}

fn push_if_missing(args: &mut Vec<OsString>, flag: &str) {
    let os = OsString::from(flag);
    if !args.contains(&os) {
        args.push(os);
    }
}

pub fn build_command(
    kind: EngineKind,
    protocol: JsonlProtocol,
    open: &OpenSession,
    native_session: Option<&str>,
    prompt: Option<&str>,
) -> CommandSpec {
    let mut args = Vec::new();
    match protocol {
        JsonlProtocol::StreamJson => {
            if kind == EngineKind::Acp(AcpFlavor::Amp) {
                if let Some(session_id) = native_session.filter(|s| !s.is_empty()) {
                    args.push(OsString::from("threads"));
                    args.push(OsString::from("continue"));
                    args.push(OsString::from(session_id));
                }
                args.push(OsString::from("--execute"));
                args.push(OsString::from("--stream-json"));
                if open.policy.mode() == modes::MistyMode::FullAccess {
                    args.push(OsString::from("--dangerously-allow-all"));
                }
                if let Some(model) = open
                    .selection
                    .model
                    .as_deref()
                    .filter(|m| !m.is_empty() && *m != "default")
                {
                    args.push(OsString::from("--mode"));
                    args.push(OsString::from(model));
                }
                for extra in &open.args {
                    push_if_missing(&mut args, &extra.to_string_lossy());
                }
                if let Some(text) = prompt {
                    args.push(OsString::from("--"));
                    args.push(OsString::from(text));
                }
            } else {
                if kind == EngineKind::Acp(AcpFlavor::Cursor) {
                    args.push(OsString::from("--print"));
                    args.push(OsString::from("--output-format"));
                    args.push(OsString::from("stream-json"));
                    if open.policy.mode() == modes::MistyMode::FullAccess {
                        args.push(OsString::from("--force"));
                    }
                } else {
                    args.push(OsString::from("--output-format"));
                    args.push(OsString::from("stream-json"));
                }
                if let Some(model) = open.selection.model.as_deref() {
                    args.push(OsString::from("--model"));
                    args.push(OsString::from(model));
                }
                if let Some(session_id) = native_session.filter(|s| !s.is_empty()) {
                    args.push(OsString::from("--resume"));
                    args.push(OsString::from(session_id));
                }
                for extra in &open.args {
                    push_if_missing(&mut args, &extra.to_string_lossy());
                }
                if let Some(text) = prompt {
                    args.push(OsString::from(text));
                }
            }
        }
        JsonlProtocol::PiRpc => {
            args.push(OsString::from("--mode"));
            args.push(OsString::from("rpc"));
            let selected = |value: &Option<String>| value.clone().filter(|id| id != "default");
            let session = native_session
                .map(str::to_owned)
                .filter(|id| !id.is_empty());
            for (flag, value) in [
                ("--model", selected(&open.selection.model)),
                ("--thinking", selected(&open.selection.effort)),
                ("--append-system-prompt", open.system.clone()),
                ("--session", session),
            ] {
                if let Some(value) = value.filter(|value| !value.is_empty()) {
                    args.push(OsString::from(flag));
                    args.push(OsString::from(value));
                }
            }
            for extra in &open.args {
                if !args.contains(extra) {
                    args.push(extra.clone());
                }
            }
        }
        JsonlProtocol::GenericJsonl => {
            args.extend(open.args.iter().cloned());
            if let Some(model) = open.selection.model.as_deref() {
                args.push(OsString::from("--model"));
                args.push(OsString::from(model));
            }
            if let Some(text) = prompt {
                args.push(OsString::from(text));
            }
        }
    }
    CommandSpec {
        program: open.binary.clone(),
        args,
        env: open.env.clone(),
        cwd: open.folder.clone(),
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
        if shared.protocol == JsonlProtocol::PiRpc {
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
                let shared = Arc::clone(&shared);
                tokio::spawn(async move {
                    let _ = shared.write_line(&prompt).await;
                });
            }
        }
        let outputs = shared.state(|state| state.on_line(&line, now_ms()));
        shared.emit(outputs);
    }
    let exit_code = control.wait().await;
    *shared.proc.lock().await = None;
    lock(&shared.waiters).clear();
    shared.state(State::pi_let_go);
    let outputs = shared.state(|state| state.on_process_exit(exit_code, now_ms()));
    shared.emit(outputs);
}

#[derive(Clone)]
pub struct JsonlSession {
    shared: Arc<Shared>,
    caps: Capabilities,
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

    /// Starts Pi with Misty's extension and checks that it loaded, before anything is asked of it.
    async fn ensure_persistent_process(&self) -> Result<(), AdapterError> {
        if self.shared.relaunch.swap(false, Ordering::SeqCst) {
            self.shut().await;
        }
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
        let (kind, protocol) = (self.shared.kind, self.shared.protocol);
        let mut spec = build_command(kind, protocol, &open, session, None);
        spec.arg("--extension").arg(extension);
        let spawned = self
            .shared
            .spawner
            .spawn(spec)
            .await
            .map_err(|error| AdapterError::Transport(error.to_string()))?;
        let reader = tokio::spawn(read_output(
            Arc::clone(&self.shared),
            spawned.stdout,
            Arc::clone(&spawned.control),
        ));
        *proc = Some(Proc {
            stdin: Some(spawned.stdin),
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
        let send_prompt_via_stdin = self.shared.kind == EngineKind::Acp(AcpFlavor::Amp);
        let spec = build_command(
            self.shared.kind,
            self.shared.protocol,
            &open,
            native.as_deref(),
            (!send_prompt_via_stdin).then_some(input.text.as_str()),
        );
        let mut spawned = self
            .shared
            .spawner
            .spawn(spec)
            .await
            .map_err(|error| AdapterError::Transport(error.to_string()))?;
        let stdin = if send_prompt_via_stdin {
            spawned
                .stdin
                .write_all(input.text.as_bytes())
                .await
                .map_err(|error| AdapterError::Transport(error.to_string()))?;
            if !input.text.ends_with('\n') {
                spawned
                    .stdin
                    .write_all(b"\n")
                    .await
                    .map_err(|error| AdapterError::Transport(error.to_string()))?;
            }
            spawned
                .stdin
                .flush()
                .await
                .map_err(|error| AdapterError::Transport(error.to_string()))?;
            let _ = spawned.stdin.shutdown().await;
            None
        } else {
            Some(spawned.stdin)
        };
        let reader = tokio::spawn(read_output(
            Arc::clone(&self.shared),
            spawned.stdout,
            Arc::clone(&spawned.control),
        ));
        *self.shared.proc.lock().await = Some(Proc {
            stdin,
            control: spawned.control,
            reader,
            _files: None,
        });
        Ok(())
    }
}

impl EngineSession for JsonlSession {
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
            let started = if self.shared.protocol.is_persistent_rpc() {
                match self.ensure_persistent_process().await {
                    Ok(()) => {
                        // What an earlier turn left open has nobody to answer it now.
                        for line in self.shared.state(State::pi_let_go) {
                            let _ = self.shared.write_line(&line).await;
                        }
                        let images = pi_images(&input.attachments);
                        let cmd = self
                            .shared
                            .state(|state| state.pi_prompt(&input.text, images));
                        self.shared
                            .write_line(&cmd)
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
            if self.shared.protocol != JsonlProtocol::PiRpc {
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
            if self.shared.protocol.is_persistent_rpc() && !compacts {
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
                if compacts || !self.shared.protocol.is_persistent_rpc() {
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
        })
    }

    fn answer(
        &mut self,
        request: RequestId,
        answer: RequestAnswer,
    ) -> BoxFuture<'_, Result<(), AdapterError>> {
        Box::pin(async move {
            let effects = self
                .shared
                .state(|state| state.pi_answer(&request, answer, now_ms()))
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
                    let (kind, protocol) = (self.shared.kind, self.shared.protocol);
                    self.shared.state(|state| {
                        *state = State::new(kind, protocol, thread, None)
                            .with_pictures(pictures_folder());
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

    fn read_snapshot(&mut self) -> BoxFuture<'_, Result<Snapshot, AdapterError>> {
        Box::pin(async { Err(AdapterError::Unsupported("read its conversation")) })
    }

    fn set_mode(&mut self, policy: RuntimePolicy) -> BoxFuture<'_, Result<Applied, AdapterError>> {
        Box::pin(async move {
            lock(&self.shared.launch).policy = policy;
            // Misty answers each of Pi's questions itself, so a new mode counts at once.
            Ok(match self.shared.protocol {
                JsonlProtocol::PiRpc => Applied::Now,
                _ => Applied::NextTurn,
            })
        })
    }

    fn set_selection(
        &mut self,
        selection: Selection,
    ) -> BoxFuture<'_, Result<Applied, AdapterError>> {
        Box::pin(async move {
            let mut launch = lock(&self.shared.launch);
            if launch.selection != selection {
                launch.selection = selection;
                self.shared.relaunch.store(true, Ordering::SeqCst);
            }
            Ok(Applied::NextTurn)
        })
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
