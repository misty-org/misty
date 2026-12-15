// Adapted from T3 Code (MIT, Copyright (c) 2026 T3 Tools Inc.). Changed by Misty.
//! Dedicated JSON-line / stream-json wire adapter for CLIs that don't speak ACP natively
//! (e.g., `cursor-agent --print --output-format stream-json`, `pi --mode rpc`, or custom JSONL tools).

pub mod translate;

use std::ffi::OsString;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::watch;

use crate::adapter::{
    AdapterError, Applied, EngineAdapter, EngineSession, ForkInput, InterruptError, NativeSession,
    OpenSession, RequestAnswer, RollbackTarget, RuntimePolicy, Selection, Snapshot, SteerError,
    SteerInput, TurnInput,
};
use crate::capabilities::Capabilities;
use crate::engine::{AcpFlavor, EngineKind};
use crate::ids::{RequestId, TurnId};
use crate::modes::{self, ModeSupport};
use crate::output::{EngineOutput, OutputSink};
use crate::transport::{CommandSpec, ProcessControl, Spawner, Stdin};

pub use translate::JsonlProtocol;
use translate::State;

pub const INTERRUPT_TIMEOUT: Duration = Duration::from_secs(10);
pub const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

pub type Observer = Arc<dyn Fn(&Value) + Send + Sync>;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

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
}

impl JsonlAdapter {
    pub fn new(kind: EngineKind, protocol: JsonlProtocol, spawner: Arc<dyn Spawner>) -> Self {
        Self {
            kind,
            protocol,
            spawner,
            observer: None,
            interrupt_timeout: INTERRUPT_TIMEOUT,
        }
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
        let (ended, _) = watch::channel(0u64);
        let caps = Capabilities::for_engine(self.kind);
        let state = State::new(self.kind, self.protocol, input.thread.clone(), native);
        let shared = Arc::new(Shared {
            kind: self.kind,
            protocol: self.protocol,
            out,
            spawner: Arc::clone(&self.spawner),
            observer: self.observer.clone(),
            interrupt_timeout: self.interrupt_timeout,
            state: Mutex::new(state),
            launch: Mutex::new(input),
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
        JsonlProtocol::PiRpc => {
            args.push(OsString::from("--mode"));
            args.push(OsString::from("rpc"));
            if let Some(model) = open.selection.model.as_deref() {
                args.push(OsString::from("--model"));
                args.push(OsString::from(model));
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
    stdout: crate::transport::Stdout,
    control: Arc<dyn ProcessControl>,
) {
    let mut lines = BufReader::new(stdout).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if let Some(observer) = shared.observer.as_ref() {
            if let Ok(value) = serde_json::from_str::<Value>(line.trim()) {
                observer(&value);
            }
        }
        let outputs = shared.state(|state| state.on_line(&line, now_ms()));
        shared.emit(outputs);
    }
    let exit_code = control.wait().await;
    *shared.proc.lock().await = None;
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

    async fn ensure_persistent_process(&self) -> Result<(), AdapterError> {
        let mut proc = self.shared.proc.lock().await;
        if proc.is_some() {
            return Ok(());
        }
        let open = lock(&self.shared.launch).clone();
        let native = self.native_session();
        let spec = build_command(
            self.shared.kind,
            self.shared.protocol,
            &open,
            native.as_deref(),
            None,
        );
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
        });
        Ok(())
    }

    async fn spawn_turn_process(&self, input: &TurnInput) -> Result<(), AdapterError> {
        self.shut().await;
        let open = lock(&self.shared.launch).clone();
        let native = self.native_session();
        let spec = build_command(
            self.shared.kind,
            self.shared.protocol,
            &open,
            native.as_deref(),
            Some(&input.text),
        );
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
        *self.shared.proc.lock().await = Some(Proc {
            stdin: Some(spawned.stdin),
            control: spawned.control,
            reader,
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
                        let cmd = json!({
                            "type": "prompt",
                            "message": input.text,
                        })
                        .to_string();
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

    fn steer(&mut self, _input: SteerInput) -> BoxFuture<'_, Result<(), SteerError>> {
        Box::pin(async { Err(SteerError::Unsupported) })
    }

    fn interrupt(&mut self, turn: TurnId) -> BoxFuture<'_, Result<(), InterruptError>> {
        Box::pin(async move {
            if self.open_turn().as_ref() != Some(&turn) {
                return Err(InterruptError::NotActive);
            }
            let mut ended = self.shared.ended.subscribe();
            ended.borrow_and_update();
            self.shared.state(State::mark_stopped);
            if self.shared.protocol.is_persistent_rpc() {
                let _ = self
                    .shared
                    .write_line(&json!({ "type": "abort" }).to_string())
                    .await;
            }
            if let Some(control) = self
                .shared
                .proc
                .lock()
                .await
                .as_ref()
                .map(|proc| Arc::clone(&proc.control))
            {
                if !self.shared.protocol.is_persistent_rpc() {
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
        _answer: RequestAnswer,
    ) -> BoxFuture<'_, Result<(), AdapterError>> {
        Box::pin(async move { Err(AdapterError::UnknownRequest(request)) })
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
                    self.shared
                        .state(|state| *state = State::new(kind, protocol, thread, None));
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
            Ok(Applied::NextTurn)
        })
    }

    fn set_selection(
        &mut self,
        selection: Selection,
    ) -> BoxFuture<'_, Result<Applied, AdapterError>> {
        Box::pin(async move {
            lock(&self.shared.launch).selection = selection;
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
#[path = "tests.rs"]
mod tests;
