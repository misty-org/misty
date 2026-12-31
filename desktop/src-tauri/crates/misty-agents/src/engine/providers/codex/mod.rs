mod about;
pub mod args;
mod failures;
mod lifecycle;
pub mod protocol;
pub mod translate;
mod words;

pub use about::Codex;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{oneshot, Notify};

use crate::engine::approvals::may_steer_or_stop;
use crate::engine::bot_lockdown::BotLockdownConfig;
use crate::engine::capabilities::Capabilities;
use crate::engine::engine::EngineKind;
use crate::engine::gate::SharedGate;
use crate::engine::harness::{
    is_agent_command, AdapterError, Applied, EngineAdapter, EngineSession, ForkInput,
    InterruptError, NativeSession, OpenSession, RequestAnswer, RollbackTarget, RuntimePolicy,
    Selection, Snapshot, SteerError, SteerInput, TurnInput,
};
use crate::engine::ids::{RequestId, TurnId};
use crate::engine::modes::{self, ModeSupport};
use crate::engine::output::{EngineOutput, OutputSink};
use crate::engine::transport::{ProcessControl, Spawner, Stdin};
use misty_core::clock::now_ms;

use lifecycle::{ask_again, ensure_process, send_turn, shut, snapshot_of};
use protocol as wire;
use translate::{Effect, State, Stop};

pub const INTERRUPT_TIMEOUT: Duration = Duration::from_secs(10);
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);
pub const THREAD_TIMEOUT: Duration = Duration::from_secs(90);
pub const CALL_TIMEOUT: Duration = Duration::from_secs(60);
pub const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

const MOST_TERMINAL_PAGES: usize = 20;

pub type Observer = Arc<dyn Fn(&Value) + Send + Sync>;
pub type Skills = Arc<dyn Fn(&str) -> Vec<(String, String)> + Send + Sync>;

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
    pending_rollback_before_turn: Option<String>,
    interrupt_timeout: Duration,
    client_version: String,
    bot_lockdown: Option<BotLockdownConfig>,
}

impl CodexAdapter {
    pub fn new(spawner: Arc<dyn Spawner>, gate: SharedGate) -> Self {
        Self {
            spawner,
            gate,
            observer: None,
            skills: None,
            thread_config: Value::Null,
            pending_rollback_before_turn: None,
            interrupt_timeout: INTERRUPT_TIMEOUT,
            client_version: env!("CARGO_PKG_VERSION").to_owned(),
            bot_lockdown: None,
        }
    }

    pub fn with_bot_lockdown(mut self, config: BotLockdownConfig) -> Self {
        self.bot_lockdown = Some(config);
        self
    }

    pub fn with_observer(mut self, observer: Observer) -> Self {
        self.observer = Some(observer);
        self
    }

    pub fn with_skills(mut self, skills: Skills) -> Self {
        self.skills = Some(skills);
        self
    }

    pub fn with_thread_config(mut self, mut config: Value) -> Self {
        if let Some(obj) = config.as_object_mut() {
            if let Some(before) = obj
                .remove("misty_rollback_before_turn")
                .and_then(|value| value.as_str().map(str::to_owned))
                .filter(|value| !value.is_empty())
            {
                self.pending_rollback_before_turn = Some(before);
            }
        }
        self.thread_config = config;
        self
    }

    pub fn with_interrupt_timeout(mut self, timeout: Duration) -> Self {
        self.interrupt_timeout = timeout;
        self
    }

    pub fn open(&self, input: OpenSession, out: OutputSink) -> CodexSession {
        let pending_fork = input
            .resume
            .as_ref()
            .filter(|native| native.fork && !native.session_id.is_empty())
            .cloned();
        let native = input
            .resume
            .as_ref()
            .filter(|native| !native.fork && !native.session_id.is_empty())
            .map(|native| native.session_id.clone());
        let plan = args::native_mode(&input.policy).plan;
        let mut state = State::new(input.thread.clone(), native, plan);
        state.set_pictures(crate::engine::pictures::folder());
        let shared = Arc::new(Shared {
            out,
            spawner: Arc::clone(&self.spawner),
            gate: Arc::clone(&self.gate),
            observer: self.observer.clone(),
            skills: self.skills.clone(),
            thread_config: self.thread_config.clone(),
            interrupt_timeout: self.interrupt_timeout,
            client_version: self.client_version.clone(),
            bot_lockdown: self.bot_lockdown.clone(),
            state: Mutex::new(state),
            launch: Mutex::new(Launch {
                open: input,
                relaunch: false,
                opened_sandbox: None,
                pending_fork,
                pending_rollback_before_turn: self.pending_rollback_before_turn.clone(),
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

    fn open_session<'a>(
        &'a self,
        input: OpenSession,
        out: OutputSink,
    ) -> BoxFuture<'a, Result<Box<dyn EngineSession>, AdapterError>> {
        let session = self.open(input, out);
        Box::pin(async move { Ok(Box::new(session) as Box<dyn EngineSession>) })
    }
}

pub(super) struct Launch {
    pub(super) open: OpenSession,
    pub(super) relaunch: bool,
    pub(super) opened_sandbox: Option<String>,
    pub(super) pending_fork: Option<NativeSession>,
    pub(super) pending_rollback_before_turn: Option<String>,
}

pub(super) struct Proc {
    pub(super) stdin: Option<Stdin>,
    pub(super) control: Arc<dyn ProcessControl>,
    pub(super) generation: u64,
    pub(super) reader: tokio::task::JoinHandle<()>,
}

type Waiter = oneshot::Sender<Result<Value, CallError>>;

pub(super) struct Shared {
    out: OutputSink,
    pub(super) spawner: Arc<dyn Spawner>,
    gate: SharedGate,
    observer: Option<Observer>,
    pub(super) skills: Option<Skills>,
    pub(super) thread_config: Value,
    interrupt_timeout: Duration,
    pub(super) client_version: String,
    pub(super) bot_lockdown: Option<BotLockdownConfig>,
    state: Mutex<State>,
    pub(super) launch: Mutex<Launch>,
    pub(super) proc: tokio::sync::Mutex<Option<Proc>>,
    waiters: Mutex<HashMap<u64, Waiter>>,
    pub(super) next_id: AtomicU64,
    pub(super) generation: AtomicU64,
    progress: Notify,
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(super) fn to_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

pub(super) fn typed<T: DeserializeOwned>(value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}

impl Shared {
    pub(super) fn emit(&self, outputs: Vec<EngineOutput>) {
        for output in outputs {
            (self.out)(output);
        }
        self.progress.notify_waiters();
    }

    pub(super) fn state<R>(&self, change: impl FnOnce(&mut State) -> R) -> R {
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

    pub(super) async fn call(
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

    pub(super) async fn notify(&self, method: &str) -> Result<(), String> {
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
            Effect::Again {
                turn,
                attempt,
                after_ms,
            } => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    let wait = Duration::from_millis(u64::try_from(after_ms).unwrap_or(0));
                    tokio::time::sleep(wait).await;
                    let Some(plan) = shared.state(|state| state.take_again(&turn, attempt)) else {
                        return;
                    };
                    if let Err(error) = ask_again(&shared, plan).await {
                        let outputs = shared.state(|state| state.failed_to_start(&error, now_ms()));
                        shared.emit(outputs);
                    }
                });
            }
            Effect::CheckCommands { items } => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    // Codex that can't say runs nothing Misty could follow.
                    let live: HashSet<String> = background_terminals(&shared)
                        .await
                        .unwrap_or_default()
                        .iter()
                        .filter_map(terminal_process)
                        .collect();
                    let outputs =
                        shared.state(|state| state.settle_exited(&items, &live, now_ms()));
                    shared.emit(outputs);
                });
            }
        }
    }
    shared.emit(outputs);
}

fn terminal_process(terminal: &Value) -> Option<String> {
    ["processId", "terminalId", "id"]
        .iter()
        .find_map(|key| terminal[*key].as_str())
        .map(str::to_owned)
}

async fn background_terminals(shared: &Shared) -> Result<Vec<Value>, CallError> {
    let Some(thread_id) = shared.state(|state| state.native_thread().map(str::to_owned)) else {
        return Ok(Vec::new());
    };
    let mut terminals = Vec::new();
    let mut cursor = None;
    for _ in 0..MOST_TERMINAL_PAGES {
        let params = wire::ThreadBackgroundTerminalsListParams {
            cursor,
            thread_id: thread_id.clone(),
        };
        let page = shared
            .call(
                wire::client_request::THREAD_BACKGROUND_TERMINALS_LIST,
                to_value(&params),
                Some(Duration::from_secs(5)),
            )
            .await?;
        let listed = ["data", "terminals", "items", "processes"]
            .iter()
            .find_map(|key| page.get(*key).and_then(Value::as_array))
            .or_else(|| page.as_array());
        terminals.extend(listed.into_iter().flatten().cloned());
        cursor = page["nextCursor"]
            .as_str()
            .filter(|next| !next.is_empty())
            .map(str::to_owned);
        if cursor.is_none() {
            break;
        }
    }
    Ok(terminals)
}

async fn stop_helper(shared: &Shared, thread_id: String, turn_id: String) -> Result<(), CallError> {
    shared
        .call(
            wire::client_request::TURN_INTERRUPT,
            to_value(&wire::TurnInterruptParams { thread_id, turn_id }),
            Some(shared.interrupt_timeout),
        )
        .await
        .map(|_| ())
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

pub(super) async fn read_output(
    shared: Arc<Shared>,
    stdout: crate::engine::transport::Stdout,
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
                        message: crate::engine::redact::redact_secrets(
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

    pub fn cached_goal(&self) -> Option<wire::ThreadGoal> {
        self.shared.state(|state| state.goal())
    }

    pub async fn goal_get(&self, refresh: bool) -> Result<Option<wire::ThreadGoal>, String> {
        if !refresh {
            if let Some(cached) = self.cached_goal() {
                return Ok(Some(cached));
            }
        }
        let Some(thread_id) = self.native_session() else {
            return Ok(self.cached_goal());
        };
        if !self.running().await {
            return Ok(self.cached_goal());
        }
        let params = wire::ThreadGoalGetParams { thread_id };
        match self
            .shared
            .call(
                wire::client_request::THREAD_GOAL_GET,
                to_value(&params),
                Some(CALL_TIMEOUT),
            )
            .await
        {
            Ok(response) => {
                let goal = translate::parse_goal_value(&response, now_ms());
                self.shared.state(|state| state.set_goal(goal.clone()));
                Ok(goal)
            }
            Err(CallError::Refused { code: -32601, .. }) => Ok(self.cached_goal()),
            Err(error) => Err(error.to_string()),
        }
    }

    pub async fn goal_set(
        &self,
        objective: String,
        token_budget: Option<u64>,
        status: Option<wire::CodexGoalStatus>,
    ) -> Result<wire::ThreadGoal, String> {
        let trimmed = objective.trim().to_owned();
        if trimmed.is_empty() {
            return Err("Enter a goal before saving.".into());
        }
        let Some(thread_id) = self.native_session() else {
            return Err("no_session: Codex hasn't opened a thread for this chat yet.".into());
        };
        ensure_process(&self.shared).await?;
        let existing = self.cached_goal();
        let effective_budget =
            token_budget.or_else(|| existing.as_ref().and_then(|g| g.token_budget));
        let params = wire::ThreadGoalSetParams {
            thread_id,
            objective: Some(trimmed.clone()),
            status,
            token_budget: effective_budget,
        };
        match self
            .shared
            .call(
                wire::client_request::THREAD_GOAL_SET,
                to_value(&params),
                Some(CALL_TIMEOUT),
            )
            .await
        {
            Ok(response) => {
                let now = now_ms();
                let goal = translate::parse_goal_value(&response, now).unwrap_or_else(|| {
                    let prev = existing.unwrap_or_default();
                    wire::ThreadGoal {
                        objective: trimmed,
                        status: status.unwrap_or(if prev.objective.is_empty() {
                            wire::CodexGoalStatus::Active
                        } else {
                            prev.status
                        }),
                        token_budget: effective_budget,
                        tokens_used: prev.tokens_used,
                        time_used_seconds: prev.time_used_seconds,
                        updated_at: now / 1000,
                    }
                });
                self.shared
                    .state(|state| state.set_goal(Some(goal.clone())));
                Ok(goal)
            }
            Err(CallError::Refused {
                code: -32601,
                message,
            }) => Err(format!("method_not_found: {message}")),
            Err(error) => Err(error.to_string()),
        }
    }

    pub async fn goal_pause(&self) -> Result<wire::ThreadGoal, String> {
        let existing = match self.cached_goal() {
            Some(goal) => goal,
            None => self
                .goal_get(true)
                .await?
                .ok_or_else(|| "no_goal: No goal is set for this conversation.".to_owned())?,
        };
        self.goal_set(
            existing.objective,
            existing.token_budget,
            Some(wire::CodexGoalStatus::Paused),
        )
        .await
    }

    pub async fn goal_resume(&self) -> Result<wire::ThreadGoal, String> {
        let existing = match self.cached_goal() {
            Some(goal) => goal,
            None => self
                .goal_get(true)
                .await?
                .ok_or_else(|| "no_goal: No goal is set for this conversation.".to_owned())?,
        };
        if existing.status == wire::CodexGoalStatus::Complete {
            return Err("This goal is already complete.".into());
        }
        self.goal_set(
            existing.objective,
            existing.token_budget,
            Some(wire::CodexGoalStatus::Active),
        )
        .await
    }

    pub async fn goal_clear(&self) -> Result<(), String> {
        let Some(thread_id) = self.native_session() else {
            self.shared.state(|state| state.set_goal(None));
            return Ok(());
        };
        if !self.running().await {
            self.shared.state(|state| state.set_goal(None));
            return Ok(());
        }
        let params = wire::ThreadGoalClearParams { thread_id };
        match self
            .shared
            .call(
                wire::client_request::THREAD_GOAL_CLEAR,
                to_value(&params),
                Some(CALL_TIMEOUT),
            )
            .await
        {
            Ok(_) | Err(CallError::Refused { code: -32601, .. }) => {
                self.shared.state(|state| state.set_goal(None));
                Ok(())
            }
            Err(error) => Err(error.to_string()),
        }
    }

    pub async fn list_background_terminals(&self) -> Vec<Value> {
        if !self.running().await {
            return Vec::new();
        }
        background_terminals(&self.shared).await.unwrap_or_default()
    }

    pub async fn terminate_background_terminal(&self, terminal_id: &str) -> Result<(), String> {
        let Some(thread_id) = self.native_session() else {
            return Err("Codex isn't running for this chat.".into());
        };
        if !self.running().await {
            return Err("Codex isn't running for this chat.".into());
        }
        let helper = self.shared.state(|state| state.helper_named(terminal_id));
        if let Some((thread, turn)) = helper {
            return stop_helper(&self.shared, thread, turn)
                .await
                .map_err(|error| error.to_string());
        }
        let params = wire::ThreadBackgroundTerminalsTerminateParams {
            thread_id,
            terminal_id: Some(terminal_id.to_owned()),
            process_id: Some(terminal_id.to_owned()),
        };
        self.shared
            .call(
                wire::client_request::THREAD_BACKGROUND_TERMINALS_TERMINATE,
                to_value(&params),
                Some(CALL_TIMEOUT),
            )
            .await
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    pub async fn clean_background_terminals(&self) -> Result<(), String> {
        let Some(thread_id) = self.native_session() else {
            return Ok(());
        };
        if !self.running().await {
            return Ok(());
        }
        let params = wire::ThreadBackgroundTerminalsCleanParams { thread_id };
        match self
            .shared
            .call(
                wire::client_request::THREAD_BACKGROUND_TERMINALS_CLEAN,
                to_value(&params),
                Some(CALL_TIMEOUT),
            )
            .await
        {
            Ok(_) | Err(CallError::Refused { code: -32601, .. }) => Ok(()),
            Err(error) => Err(error.to_string()),
        }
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
            if is_agent_command(&input.text) {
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
                    let outputs = self.shared.state(|state| {
                        state.steered(
                            &input.text,
                            &input.sender,
                            &input.client_message_id,
                            now_ms(),
                        )
                    });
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
            if self.shared.state(|state| state.between()) {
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
            // A stop is for the whole turn, with the helpers it started.
            for (thread, turn) in self.shared.state(|state| state.helper_turns()) {
                let shared = Arc::clone(&self.shared);
                tokio::spawn(async move {
                    let _ = stop_helper(&shared, thread, turn).await;
                });
            }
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
                args::thread_fork(
                    &launch.open,
                    &self.shared.thread_config,
                    &thread,
                    input.native_turn.clone(),
                    input.target_folder.clone(),
                )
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
        self.shared.state(|state| state.background_pending())
    }

    fn close(self: Box<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            shut(&self.shared).await;
        })
    }
}
