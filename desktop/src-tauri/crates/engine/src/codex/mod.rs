pub mod args;
pub mod protocol;
pub mod translate;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::future::BoxFuture;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{oneshot, Notify};

use crate::adapter::{
    AdapterError, Applied, EngineAdapter, EngineSession, ForkInput, InterruptError, NativeSession,
    OpenSession, RequestAnswer, RollbackTarget, RuntimePolicy, Selection, Snapshot, SteerError,
    SteerInput, TurnInput,
};
use crate::approvals::may_steer_or_stop;
use crate::capabilities::Capabilities;
use crate::engine::EngineKind;
use crate::gate::SharedGate;
use crate::ids::{RequestId, TurnId};
use crate::items::Attachment;
use crate::modes::{self, ModeSupport};
use crate::output::{EngineOutput, OutputSink};
use crate::transport::{ProcessControl, Spawner, Stdin};

use protocol as wire;
use translate::{Effect, State, Stop};

pub const INTERRUPT_TIMEOUT: Duration = Duration::from_secs(10);
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);
pub const THREAD_TIMEOUT: Duration = Duration::from_secs(90);
pub const CALL_TIMEOUT: Duration = Duration::from_secs(60);
pub const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

pub type Observer = Arc<dyn Fn(&Value) + Send + Sync>;
pub type Skills = Arc<dyn Fn(&str) -> Vec<(String, String)> + Send + Sync>;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

pub fn needs_own_turn(text: &str) -> bool {
    let text = text.trim_start();
    text.starts_with('/') && !text.starts_with("//")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallError {
    Refused { code: i64, message: String },
    Stopped(String),
    Timeout,
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused { message, .. } if !message.trim().is_empty() => {
                f.write_str(message.trim())
            }
            Self::Refused { code, .. } => write!(f, "Codex refused the request ({code})."),
            Self::Stopped(message) => f.write_str(message),
            Self::Timeout => f.write_str("Codex didn't answer in time."),
        }
    }
}

#[derive(Clone)]
pub struct CodexAdapter {
    spawner: Arc<dyn Spawner>,
    gate: SharedGate,
    observer: Option<Observer>,
    skills: Option<Skills>,
    thread_config: Value,
    interrupt_timeout: Duration,
    client_version: String,
}

impl CodexAdapter {
    pub fn new(spawner: Arc<dyn Spawner>, gate: SharedGate) -> Self {
        Self {
            spawner,
            gate,
            observer: None,
            skills: None,
            thread_config: Value::Null,
            interrupt_timeout: INTERRUPT_TIMEOUT,
            client_version: env!("CARGO_PKG_VERSION").to_owned(),
        }
    }

    pub fn with_observer(mut self, observer: Observer) -> Self {
        self.observer = Some(observer);
        self
    }

    pub fn with_skills(mut self, skills: Skills) -> Self {
        self.skills = Some(skills);
        self
    }

    pub fn with_thread_config(mut self, config: Value) -> Self {
        self.thread_config = config;
        self
    }

    pub fn with_interrupt_timeout(mut self, timeout: Duration) -> Self {
        self.interrupt_timeout = timeout;
        self
    }

    pub fn open(&self, input: OpenSession, out: OutputSink) -> CodexSession {
        let native = input
            .resume
            .as_ref()
            .map(|native| native.session_id.clone());
        let plan = args::native_mode(&input.policy).plan;
        let shared = Arc::new(Shared {
            out,
            spawner: Arc::clone(&self.spawner),
            gate: Arc::clone(&self.gate),
            observer: self.observer.clone(),
            skills: self.skills.clone(),
            thread_config: self.thread_config.clone(),
            interrupt_timeout: self.interrupt_timeout,
            client_version: self.client_version.clone(),
            state: Mutex::new(State::new(input.thread.clone(), native, plan)),
            launch: Mutex::new(Launch {
                open: input,
                relaunch: false,
                opened_sandbox: None,
            }),
            proc: tokio::sync::Mutex::new(None),
            waiters: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(0),
            generation: AtomicU64::new(0),
            progress: Notify::new(),
        });
        CodexSession {
            shared,
            caps: Capabilities::for_engine(EngineKind::Codex),
        }
    }
}

impl EngineAdapter for CodexAdapter {
    fn engine(&self) -> EngineKind {
        EngineKind::Codex
    }

    fn static_capabilities(&self) -> Capabilities {
        Capabilities::for_engine(EngineKind::Codex)
    }

    fn modes(&self, caps: &Capabilities, sandboxed: bool) -> ModeSupport {
        modes::support(EngineKind::Codex, caps, sandboxed, &[])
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
    opened_sandbox: Option<String>,
}

struct Proc {
    stdin: Option<Stdin>,
    control: Arc<dyn ProcessControl>,
    generation: u64,
    reader: tokio::task::JoinHandle<()>,
}

type Waiter = oneshot::Sender<Result<Value, CallError>>;

struct Shared {
    out: OutputSink,
    spawner: Arc<dyn Spawner>,
    gate: SharedGate,
    observer: Option<Observer>,
    skills: Option<Skills>,
    thread_config: Value,
    interrupt_timeout: Duration,
    client_version: String,
    state: Mutex<State>,
    launch: Mutex<Launch>,
    proc: tokio::sync::Mutex<Option<Proc>>,
    waiters: Mutex<HashMap<u64, Waiter>>,
    next_id: AtomicU64,
    generation: AtomicU64,
    progress: Notify,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn to_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

fn typed<T: DeserializeOwned>(value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}

impl Shared {
    fn emit(&self, outputs: Vec<EngineOutput>) {
        for output in outputs {
            (self.out)(output);
        }
        self.progress.notify_waiters();
    }

    fn state<R>(&self, change: impl FnOnce(&mut State) -> R) -> R {
        change(&mut lock(&self.state))
    }

    async fn write(&self, frame: &Value) -> Result<(), String> {
        let mut proc = self.proc.lock().await;
        let stdin = proc
            .as_mut()
            .and_then(|proc| proc.stdin.as_mut())
            .ok_or_else(|| "Codex is not running.".to_owned())?;
        let mut line = frame.to_string();
        line.push('\n');
        stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|error| error.to_string())?;
        stdin.flush().await.map_err(|error| error.to_string())
    }

    async fn call(
        &self,
        method: &str,
        params: Value,
        wait: Option<Duration>,
    ) -> Result<Value, CallError> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let (send, receive) = oneshot::channel();
        lock(&self.waiters).insert(id, send);
        let frame = json!({ "id": id, "method": method, "params": params });
        if let Err(error) = self.write(&frame).await {
            lock(&self.waiters).remove(&id);
            return Err(CallError::Stopped(error));
        }
        let answered = match wait {
            Some(wait) => match tokio::time::timeout(wait, receive).await {
                Ok(answered) => answered,
                Err(_) => {
                    lock(&self.waiters).remove(&id);
                    return Err(CallError::Timeout);
                }
            },
            None => receive.await,
        };
        answered
            .unwrap_or_else(|_| Err(CallError::Stopped(translate::STOPPED_BEFORE_ANSWER.into())))
    }

    async fn notify(&self, method: &str) -> Result<(), String> {
        self.write(&json!({ "method": method })).await
    }
}

fn run_effects(shared: &Arc<Shared>, effects: Vec<Effect>) {
    let mut outputs = Vec::new();
    for effect in effects {
        match effect {
            Effect::Out(output) => outputs.push(output),
            Effect::Reply { id, result } => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    let _ = shared.write(&json!({ "id": id, "result": result })).await;
                });
            }
            Effect::ReplyError { id, message } => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    let _ = shared
                        .write(&json!({
                            "id": id,
                            "error": { "code": translate::UNSUPPORTED_REQUEST, "message": message }
                        }))
                        .await;
                });
            }
            Effect::Gate { native, ask } => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    let verdict = shared.gate.decide(ask).await;
                    let effects =
                        shared.state(|state| state.gate_result(&native, verdict, now_ms()));
                    run_effects(&shared, effects);
                });
            }
            Effect::Granted(grant) => shared.gate.granted(grant),
            Effect::Steer { text } => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    let _ = steer_text(&shared, &text).await;
                });
            }
            Effect::PlanTurn { text, plan } => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    continue_after_plan(&shared, text, plan).await;
                });
            }
        }
    }
    shared.emit(outputs);
}

async fn steer_text(shared: &Arc<Shared>, text: &str) -> Result<(), CallError> {
    let (thread, turn) = shared.state(|state| {
        (
            state.native_thread().map(str::to_owned),
            state.native_turn().map(str::to_owned),
        )
    });
    let (Some(thread), Some(turn)) = (thread, turn) else {
        return Err(CallError::Stopped("No turn is running.".into()));
    };
    let params = wire::TurnSteerParams {
        client_user_message_id: None,
        expected_turn_id: turn,
        input: args::user_input(text, &[], &[]),
        thread_id: thread,
        ..Default::default()
    };
    shared
        .call(
            wire::client_request::TURN_STEER,
            to_value(&params),
            Some(CALL_TIMEOUT),
        )
        .await
        .map(|_| ())
}

async fn continue_after_plan(shared: &Arc<Shared>, text: String, plan: bool) {
    let (outputs, same_turn) = shared.state(|state| {
        state.set_plan_mode(plan);
        state.set_plan_approved(!plan);
        if state.take_resume() {
            (Vec::new(), true)
        } else {
            (state.continue_turn(&text, now_ms()), false)
        }
    });
    if outputs.is_empty() && !same_turn {
        return;
    }
    shared.emit(outputs);
    if let Err(error) = send_turn(shared, &text, &[], Some(plan)).await {
        let outputs = shared.state(|state| state.failed_to_start(&error, now_ms()));
        shared.emit(outputs);
    }
}

async fn read_output(
    shared: Arc<Shared>,
    stdout: crate::transport::Stdout,
    control: Arc<dyn ProcessControl>,
    generation: u64,
) {
    let mut lines = BufReader::new(stdout).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if let Some(observer) = shared.observer.as_ref() {
            observer(&value);
        }
        if value.get("method").is_none() {
            let id = value["id"].as_u64();
            if let Some(waiter) = id.and_then(|id| lock(&shared.waiters).remove(&id)) {
                let answer = match value.get("error") {
                    Some(error) => Err(CallError::Refused {
                        code: error["code"].as_i64().unwrap_or(0),
                        message: crate::redact::redact_secrets(
                            error["message"].as_str().unwrap_or(""),
                        ),
                    }),
                    None => Ok(value.get("result").cloned().unwrap_or(Value::Null)),
                };
                let _ = waiter.send(answer);
            }
            continue;
        }
        let effects = shared.state(|state| state.on_message(&value, now_ms()));
        run_effects(&shared, effects);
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
        let _ = waiter.send(Err(CallError::Stopped(
            translate::STOPPED_BEFORE_ANSWER.into(),
        )));
    }
    let outputs = shared.state(|state| state.process_ended(now_ms()));
    shared.emit(outputs);
}

async fn ensure_process(shared: &Arc<Shared>) -> Result<(), String> {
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
    }
    let spec = {
        let mut launch = lock(&shared.launch);
        launch.relaunch = false;
        args::command(&launch.open)
    };
    let spawned = shared
        .spawner
        .spawn(spec)
        .await
        .map_err(|error| format!("Codex couldn't start: {error}"))?;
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
    shared
        .call(
            wire::client_request::INITIALIZE,
            to_value(&args::initialize(&shared.client_version)),
            Some(HANDSHAKE_TIMEOUT),
        )
        .await
        .map_err(|error| error.to_string())?;
    shared.notify("initialized").await?;
    let native = shared.state(|state| state.native_thread().map(str::to_owned));
    let (method, params, sandbox) = {
        let launch = lock(&shared.launch);
        let sandbox = args::native_mode(&launch.open.policy).sandbox;
        match native.as_deref() {
            Some(thread) => (
                wire::client_request::THREAD_RESUME,
                to_value(&args::thread_resume(
                    &launch.open,
                    &shared.thread_config,
                    thread,
                )),
                sandbox,
            ),
            None => (
                wire::client_request::THREAD_START,
                to_value(&args::thread_start(&launch.open, &shared.thread_config)),
                sandbox,
            ),
        }
    };
    let opened = shared
        .call(method, params, Some(THREAD_TIMEOUT))
        .await
        .map_err(|error| error.to_string())?;
    // A version that doesn't know the rules, or a setting that counts before them, would open
    // folders that are closed to the agent.
    if let Some(wanted) = args::profile_name(&shared.thread_config) {
        if opened["activePermissionProfile"]["id"].as_str() != Some(wanted) {
            return Err(
                "Codex started without Misty's rules for folders, so Misty stopped it. Update \
                 Codex and try again."
                    .into(),
            );
        }
    }
    let thread = opened["thread"]["id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .or(native)
        .ok_or_else(|| "Codex opened no thread.".to_owned())?;
    lock(&shared.launch).opened_sandbox = Some(sandbox);
    let outputs = shared.state(|state| {
        state.opened(
            &thread,
            opened["model"].as_str().map(str::to_owned),
            opened["reasoningEffort"].as_str().map(str::to_owned),
        )
    });
    shared.emit(outputs);
    Ok(())
}

async fn shut(shared: &Arc<Shared>) {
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

async fn send_turn(
    shared: &Arc<Shared>,
    text: &str,
    attachments: &[Attachment],
    plan: Option<bool>,
) -> Result<(), String> {
    let (thread, served) = shared.state(|state| {
        (
            state.native_thread().map(str::to_owned),
            state.model().map(str::to_owned),
        )
    });
    let thread = thread.ok_or_else(|| "Codex opened no thread.".to_owned())?;
    if let Some((method, params)) = args::native_call(text, &thread, !attachments.is_empty()) {
        return shared
            .call(method, params, Some(CALL_TIMEOUT))
            .await
            .map(|_| ())
            .map_err(|error| error.to_string());
    }
    let skills = shared
        .skills
        .as_ref()
        .map(|skills| skills(text))
        .unwrap_or_default();
    let params = {
        let launch = lock(&shared.launch);
        args::turn_start(args::TurnParts {
            thread: &thread,
            input: args::user_input(text, attachments, &skills),
            policy: &launch.open.policy,
            selection: &launch.open.selection,
            served_model: served.as_deref(),
            plan,
        })?
    };
    let started = shared
        .call(
            wire::client_request::TURN_START,
            to_value(&params),
            Some(CALL_TIMEOUT),
        )
        .await
        .map_err(|error| error.to_string())?;
    if let Some(turn) = typed::<wire::TurnStartResponse>(&started)
        .map(|response| response.turn.id)
        .or_else(|| started["turn"]["id"].as_str().map(str::to_owned))
    {
        let output = shared.state(|state| state.turn_started(&turn));
        shared.emit(output.into_iter().collect());
    }
    Ok(())
}

#[derive(Clone)]
pub struct CodexSession {
    shared: Arc<Shared>,
    caps: Capabilities,
}

impl CodexSession {
    pub fn native_session(&self) -> Option<String> {
        self.shared
            .state(|state| state.native_thread().map(str::to_owned))
    }

    pub fn open_turn(&self) -> Option<TurnId> {
        self.shared.state(|state| state.turn_open().cloned())
    }

    pub fn native_turn(&self) -> Option<String> {
        self.shared
            .state(|state| state.native_turn().map(str::to_owned))
    }

    pub fn has_request(&self, request: &RequestId) -> bool {
        self.shared.state(|state| state.has_request(request))
    }

    pub async fn running(&self) -> bool {
        self.shared.proc.lock().await.is_some()
    }

    pub async fn call(&self, method: &str, params: Value) -> Result<Value, CallError> {
        ensure_process(&self.shared)
            .await
            .map_err(CallError::Stopped)?;
        self.shared.call(method, params, Some(CALL_TIMEOUT)).await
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
        let mut replies = Vec::new();
        let mut rest = Vec::new();
        for effect in effects {
            match effect {
                Effect::Reply { id, result } => replies.push(json!({ "id": id, "result": result })),
                other => rest.push(other),
            }
        }
        for frame in replies {
            self.shared
                .write(&frame)
                .await
                .map_err(AdapterError::Transport)?;
        }
        run_effects(&self.shared, rest);
        Ok(())
    }

    async fn wait_for<F: Fn(&State) -> bool>(&self, done: F, wait: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            let notified = self.shared.progress.notified();
            if self.shared.state(|state| done(state)) {
                return true;
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                return self.shared.state(|state| done(state));
            }
        }
    }
}

impl EngineSession for CodexSession {
    fn capabilities(&self) -> &Capabilities {
        &self.caps
    }

    fn start_turn(&mut self, input: TurnInput) -> BoxFuture<'_, Result<(), AdapterError>> {
        Box::pin(async move {
            if self.open_turn().is_some() {
                return Err(AdapterError::ThreadInUse);
            }
            ensure_process(&self.shared)
                .await
                .map_err(|message| AdapterError::TurnStart {
                    refused_before_prompt: true,
                    message,
                })?;
            let plan = {
                let launch = lock(&self.shared.launch);
                args::native_mode(&launch.open.policy).plan
            };
            let outputs = self.shared.state(|state| {
                state.set_plan_mode(plan);
                state.set_plan_approved(false);
                state.begin_turn(&input, now_ms())
            });
            self.shared.emit(outputs);
            if let Err(message) =
                send_turn(&self.shared, &input.text, &input.attachments, None).await
            {
                let outputs = self
                    .shared
                    .state(|state| state.failed_to_start(&message, now_ms()));
                self.shared.emit(outputs);
                return Err(AdapterError::TurnStart {
                    refused_before_prompt: true,
                    message,
                });
            }
            Ok(())
        })
    }

    fn steer(&mut self, input: SteerInput) -> BoxFuture<'_, Result<(), SteerError>> {
        Box::pin(async move {
            let (open, sender, thread, native) = self.shared.state(|state| {
                (
                    state.turn_open().cloned(),
                    state.turn_sender().map(str::to_owned),
                    state.native_thread().map(str::to_owned),
                    state.native_turn().map(str::to_owned),
                )
            });
            if open.as_ref() != Some(&input.turn) {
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
            let (Some(thread), Some(native)) = (thread, native) else {
                return Err(SteerError::NotActive);
            };
            let params = wire::TurnSteerParams {
                client_user_message_id: Some(input.client_message_id.clone()),
                expected_turn_id: native,
                input: args::user_input(&input.text, &input.attachments, &[]),
                thread_id: thread,
                ..Default::default()
            };
            match self
                .shared
                .call(
                    wire::client_request::TURN_STEER,
                    to_value(&params),
                    Some(CALL_TIMEOUT),
                )
                .await
            {
                Ok(_) => {
                    let outputs = self
                        .shared
                        .state(|state| state.steered(&input.text, &input.sender, now_ms()));
                    self.shared.emit(outputs);
                    Ok(())
                }
                Err(CallError::Refused { message, .. }) => Err(SteerError::Declined(message)),
                Err(_) => Err(SteerError::NotActive),
            }
        })
    }

    fn interrupt(&mut self, turn: TurnId) -> BoxFuture<'_, Result<(), InterruptError>> {
        Box::pin(async move {
            if self.open_turn().as_ref() != Some(&turn) {
                return Err(InterruptError::NotActive);
            }
            self.shared.state(|state| state.set_stop(Stop::Interrupt));
            if self.shared.state(|state| state.holds_plan()) {
                let outputs = self.shared.state(|state| state.end_held(now_ms()));
                self.shared.emit(outputs);
                return Ok(());
            }
            let timeout = self.shared.interrupt_timeout;
            let started = self
                .wait_for(
                    |state| state.native_turn().is_some() || state.turn_open().is_none(),
                    timeout,
                )
                .await;
            let (thread, native) = self.shared.state(|state| {
                (
                    state.native_thread().map(str::to_owned),
                    state.native_turn().map(str::to_owned),
                )
            });
            if self.open_turn().as_ref() != Some(&turn) {
                return Ok(());
            }
            let (true, Some(thread), Some(native)) = (started, thread, native) else {
                let outputs = self
                    .shared
                    .state(|state| state.interrupt_unanswered(now_ms()));
                self.shared.emit(outputs);
                return Err(InterruptError::Timeout);
            };
            let params = wire::TurnInterruptParams {
                thread_id: thread,
                turn_id: native,
            };
            if let Err(CallError::Stopped(message)) = self
                .shared
                .call(
                    wire::client_request::TURN_INTERRUPT,
                    to_value(&params),
                    Some(timeout),
                )
                .await
            {
                return Err(InterruptError::Transport(message));
            }
            let ended = self
                .wait_for(|state| state.turn_open() != Some(&turn), timeout)
                .await;
            if ended {
                return Ok(());
            }
            let outputs = self
                .shared
                .state(|state| state.interrupt_unanswered(now_ms()));
            self.shared.emit(outputs);
            Err(InterruptError::Timeout)
        })
    }

    fn force_stop(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.shared.state(|state| state.set_stop(Stop::Force));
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
            let by = self.shared.state(|state| {
                state
                    .turn_sender()
                    .or_else(|| state.last_sender())
                    .unwrap_or("")
                    .to_owned()
            });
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
            let Some(thread) = self.native_session() else {
                return Err(AdapterError::Rollback(
                    "this thread has no engine session yet".into(),
                ));
            };
            let before = match target {
                RollbackTarget::ThreadStart => {
                    shut(&self.shared).await;
                    self.shared.state(|state| state.set_native_thread(None));
                    return Ok(Snapshot {
                        native: None,
                        native_turns: Vec::new(),
                        items: Vec::new(),
                    });
                }
                RollbackTarget::BeforeTurn { native_turn, .. } => native_turn.ok_or_else(|| {
                    AdapterError::Rollback("Misty doesn't know Codex's own id for that turn".into())
                })?,
            };
            ensure_process(&self.shared)
                .await
                .map_err(AdapterError::Rollback)?;
            let params = wire::ThreadRevertParams {
                before_turn_id: before,
                thread_id: thread.clone(),
            };
            let reverted = self
                .shared
                .call(
                    wire::client_request::THREAD_REVERT,
                    to_value(&params),
                    Some(CALL_TIMEOUT),
                )
                .await
                .map_err(|error| AdapterError::Rollback(error.to_string()))?;
            Ok(snapshot_of(&thread, &reverted))
        })
    }

    fn fork(&mut self, input: ForkInput) -> BoxFuture<'_, Result<NativeSession, AdapterError>> {
        Box::pin(async move {
            let Some(thread) = self.native_session() else {
                return Err(AdapterError::Unsupported(
                    "fork a thread with no engine session",
                ));
            };
            ensure_process(&self.shared)
                .await
                .map_err(AdapterError::Transport)?;
            let params = {
                let launch = lock(&self.shared.launch);
                wire::ThreadForkParams {
                    cwd: Some(launch.open.folder.to_string_lossy().into_owned()),
                    exclude_turns: Some(true),
                    last_turn_id: input.native_turn.clone(),
                    thread_id: thread,
                    ..Default::default()
                }
            };
            let forked = self
                .shared
                .call(
                    wire::client_request::THREAD_FORK,
                    to_value(&params),
                    Some(CALL_TIMEOUT),
                )
                .await
                .map_err(|error| AdapterError::Protocol(error.to_string()))?;
            let session = forked["thread"]["id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or_else(|| {
                    AdapterError::Protocol("Codex made no thread for the fork.".into())
                })?;
            Ok(NativeSession {
                session_id: session.to_owned(),
                last_turn: input.native_turn,
                last_message: None,
                fork: false,
            })
        })
    }

    fn read_snapshot(&mut self) -> BoxFuture<'_, Result<Snapshot, AdapterError>> {
        Box::pin(async move {
            let Some(thread) = self.native_session() else {
                return Err(AdapterError::Unsupported(
                    "read a thread with no engine session",
                ));
            };
            ensure_process(&self.shared)
                .await
                .map_err(AdapterError::Transport)?;
            let params = wire::ThreadReadParams {
                include_turns: Some(true),
                thread_id: thread.clone(),
            };
            let read = self
                .shared
                .call(
                    wire::client_request::THREAD_READ,
                    to_value(&params),
                    Some(CALL_TIMEOUT),
                )
                .await
                .map_err(|error| AdapterError::Protocol(error.to_string()))?;
            Ok(snapshot_of(&thread, &read))
        })
    }

    fn set_mode(&mut self, policy: RuntimePolicy) -> BoxFuture<'_, Result<Applied, AdapterError>> {
        Box::pin(async move {
            let after = args::native_mode(&policy);
            let mut launch = lock(&self.shared.launch);
            launch.open.policy = policy;
            let sandbox_changed = launch
                .opened_sandbox
                .as_deref()
                .is_some_and(|opened| opened != after.sandbox);
            if sandbox_changed {
                launch.relaunch = true;
            }
            Ok(Applied::NextTurn)
        })
    }

    fn set_selection(
        &mut self,
        selection: Selection,
    ) -> BoxFuture<'_, Result<Applied, AdapterError>> {
        Box::pin(async move {
            lock(&self.shared.launch).open.selection = selection;
            Ok(Applied::NextTurn)
        })
    }

    fn background_pending(&self) -> u32 {
        0
    }

    fn close(self: Box<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            shut(&self.shared).await;
        })
    }
}

fn snapshot_of(thread: &str, response: &Value) -> Snapshot {
    let native_turns = response["thread"]["turns"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|turn| turn["id"].as_str())
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    Snapshot {
        native: Some(NativeSession {
            session_id: thread.to_owned(),
            last_turn: native_turns.last().cloned(),
            last_message: None,
            fork: false,
        }),
        native_turns,
        items: Vec::new(),
    }
}
