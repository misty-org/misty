mod about;
pub mod args;
mod failures;
mod guarded;
mod lifecycle;
pub mod protocol;
pub mod translate;
mod words;

pub use about::Codex;

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::{oneshot, Notify};

use crate::engine::bot_lockdown::BotLockdownConfig;
use crate::engine::gate::SharedGate;
use crate::engine::guard::{self, link::Link};
use crate::engine::harness::{
    AdapterError, EngineSession, ForkInput, InterruptError, NativeSession, OpenSession,
    RequestAnswer, RollbackTarget, Snapshot, SteerError, SteerInput, TurnInput,
};
use crate::engine::ids::{RequestId, TurnId};
use crate::engine::lock;
use crate::engine::output::{EngineOutput, OutputSink};
use crate::engine::process::{wait_until, CallError, Observer, Output, Process, Setup};
use crate::engine::turn_book::Stop;
use misty_core::clock::now_ms;

use lifecycle::{ask_again, ensure_process, send_turn, snapshot_of};
use protocol as wire;
use translate::{Effect, State};

pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);
pub const THREAD_TIMEOUT: Duration = Duration::from_secs(90);
pub const CALL_TIMEOUT: Duration = Duration::from_secs(60);
pub const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

const MOST_TERMINAL_PAGES: usize = 20;

pub type Skills = Arc<dyn Fn(&str) -> Vec<(String, String)> + Send + Sync>;

pub(super) struct Launch {
    pub(super) open: OpenSession,
    pub(super) pending_fork: Option<NativeSession>,
    pub(super) pending_rollback_before_turn: Option<String>,
}

pub(super) struct Shared {
    out: OutputSink,
    gate: SharedGate,
    observer: Option<Observer>,
    pub(super) skills: Skills,
    pub(super) thread_config: Value,
    interrupt_timeout: Duration,
    pub(super) bot_lockdown: Option<BotLockdownConfig>,
    state: Mutex<State>,
    pub(super) launch: Mutex<Launch>,
    /// Keeps Codex's way to the guard for as long as it runs.
    pub(super) process: Process<Option<Link>>,
    progress: Notify,
    /// Steps the guard holds, each with its hook that waits.
    steps: Mutex<HashMap<String, oneshot::Sender<Option<String>>>>,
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

    /// Sends a request now. What comes back waits for its answer.
    pub(super) fn call(
        &self,
        method: &str,
        params: Value,
        wait: Duration,
    ) -> impl Future<Output = Result<Value, CallError>> + Send + 'static {
        let request = json!({ "method": method, "params": params });
        self.process.call(request, wait)
    }

    pub(super) async fn notify(&self, method: &str) -> Result<(), String> {
        self.process.lines.send(json!({ "method": method })).await
    }
}

fn run_effects(shared: &Arc<Shared>, effects: Vec<Effect>) {
    let mut outputs = Vec::new();
    for effect in effects {
        match effect {
            Effect::Out(output) => outputs.push(output),
            Effect::Reply { id, result } => {
                drop(
                    shared
                        .process
                        .lines
                        .send(json!({ "id": id, "result": result })),
                );
            }
            Effect::ReplyError { id, message } => {
                drop(shared.process.lines.send(json!({
                    "id": id,
                    "error": { "code": translate::UNSUPPORTED_REQUEST, "message": message }
                })));
            }
            Effect::Gate {
                native,
                ask,
                granted,
            } => {
                let shared = Arc::clone(shared);
                tokio::spawn(async move {
                    let verdict = guard::gate::ask(&shared.gate, ask, granted).await;
                    let effects =
                        shared.state(|state| state.gate_result(&native, verdict, now_ms()));
                    run_effects(&shared, effects);
                });
            }
            Effect::Granted(grant) => shared.gate.granted(grant),
            Effect::Step { step, no, stop } => guarded::answered(shared, &step, no, stop),
            Effect::Steer { text } => steer_text(shared, &text),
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

async fn background_terminals(shared: &Arc<Shared>) -> Result<Vec<Value>, CallError> {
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
                Duration::from_secs(5),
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

async fn stop_helper(
    shared: &Arc<Shared>,
    thread_id: String,
    turn_id: String,
) -> Result<(), CallError> {
    shared
        .call(
            wire::client_request::TURN_INTERRUPT,
            to_value(&wire::TurnInterruptParams { thread_id, turn_id }),
            shared.interrupt_timeout,
        )
        .await
        .map(|_| ())
}

async fn stop_command(
    shared: &Arc<Shared>,
    thread_id: String,
    process: String,
) -> Result<(), CallError> {
    let params = wire::ThreadBackgroundTerminalsTerminateParams {
        thread_id,
        terminal_id: Some(process.clone()),
        process_id: Some(process),
    };
    shared
        .call(
            wire::client_request::THREAD_BACKGROUND_TERMINALS_TERMINATE,
            to_value(&params),
            CALL_TIMEOUT,
        )
        .await
        .map(|_| ())
}

fn steer_text(shared: &Arc<Shared>, text: &str) {
    let (thread, turn) = shared.state(|state| {
        (
            state.native_thread().map(str::to_owned),
            state.native_turn().map(str::to_owned),
        )
    });
    let (Some(thread), Some(turn)) = (thread, turn) else {
        return;
    };
    let params = wire::TurnSteerParams {
        client_user_message_id: None,
        expected_turn_id: turn,
        input: args::user_input(text, &[], &[]),
        thread_id: thread,
    };
    tokio::spawn(shared.call(
        wire::client_request::TURN_STEER,
        to_value(&params),
        CALL_TIMEOUT,
    ));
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

pub(super) async fn read_output(shared: Arc<Shared>, mut output: Output) {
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

#[derive(Clone)]
pub struct CodexSession {
    shared: Arc<Shared>,
}

impl CodexSession {
    /// `skills` finds the ones a message names, with their files.
    pub fn open(
        setup: Setup,
        skills: Skills,
        mut thread_config: Value,
        bot_lockdown: Option<BotLockdownConfig>,
        input: OpenSession,
        out: OutputSink,
    ) -> Self {
        let pending_rollback_before_turn = thread_config
            .as_object_mut()
            .and_then(|config| config.remove("misty_rollback_before_turn"))
            .and_then(|turn| turn.as_str().map(str::to_owned))
            .filter(|turn| !turn.is_empty());
        let native = input.resume.clone();
        let (pending_fork, native) = native
            .filter(|native| !native.session_id.is_empty())
            .map_or((None, None), |native| match native.fork {
                true => (Some(native), None),
                false => (None, Some(native.session_id)),
            });
        let plan = args::native_mode(&input.policy).plan;
        let mut state = State::new(input.thread.clone(), native, plan);
        state.set_pictures(crate::engine::pictures::folder());
        let shared = Arc::new(Shared {
            out,
            gate: setup.gate,
            observer: setup.observer,
            skills,
            thread_config,
            interrupt_timeout: setup.interrupt_timeout,
            bot_lockdown,
            state: Mutex::new(state),
            launch: Mutex::new(Launch {
                open: input,
                pending_fork,
                pending_rollback_before_turn,
            }),
            process: Process::new("Codex", setup.spawner, CLOSE_TIMEOUT),
            progress: Notify::new(),
            steps: Mutex::new(HashMap::new()),
        });
        Self { shared }
    }

    pub fn native_session(&self) -> Option<String> {
        self.shared
            .state(|state| state.native_thread().map(str::to_owned))
    }

    pub fn open_turn(&self) -> Option<TurnId> {
        self.shared.state(|state| state.book.turn_open().cloned())
    }

    pub fn native_turn(&self) -> Option<String> {
        self.shared
            .state(|state| state.native_turn().map(str::to_owned))
    }

    pub async fn running(&self) -> bool {
        self.shared.process.is_running().await
    }

    pub async fn call(&self, method: &str, params: Value) -> Result<Value, CallError> {
        ensure_process(&self.shared)
            .await
            .map_err(CallError::Stopped)?;
        self.shared.call(method, params, CALL_TIMEOUT).await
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
                CALL_TIMEOUT,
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
                CALL_TIMEOUT,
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
                ..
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
                CALL_TIMEOUT,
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
        stop_command(&self.shared, thread_id, terminal_id.to_owned())
            .await
            .map_err(|error| error.to_string())
    }

    /// Ends every command in the background at once. `false` when there was nothing to ask, or Codex is too old for it.
    pub async fn clean_background_terminals(&self) -> Result<bool, String> {
        let Some(thread_id) = self.native_session() else {
            return Ok(false);
        };
        if !self.running().await {
            return Ok(false);
        }
        let params = wire::ThreadBackgroundTerminalsCleanParams { thread_id };
        match self
            .shared
            .call(
                wire::client_request::THREAD_BACKGROUND_TERMINALS_CLEAN,
                to_value(&params),
                CALL_TIMEOUT,
            )
            .await
        {
            Ok(_) => Ok(true),
            Err(CallError::Refused { code: -32601, .. }) => Ok(false),
            Err(error) => Err(error.to_string()),
        }
    }

    async fn wait_for(&self, done: impl Fn(&State) -> bool) -> bool {
        let done = || self.shared.state(|state| done(state));
        wait_until(&self.shared.progress, self.shared.interrupt_timeout, done).await
    }
}

impl EngineSession for CodexSession {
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
            let (thread, native) = self.shared.state(|state| {
                let (turn, text) = (&input.turn, &input.text);
                state.book.may_steer(turn, text, &input.sender)?;
                Ok((
                    state.native_thread().map(str::to_owned),
                    state.native_turn().map(str::to_owned),
                ))
            })?;
            let (Some(thread), Some(native)) = (thread, native) else {
                return Err(SteerError::NotActive);
            };
            let params = wire::TurnSteerParams {
                client_user_message_id: Some(input.client_message_id.clone()),
                expected_turn_id: native,
                input: args::user_input(&input.text, &input.attachments, &[]),
                thread_id: thread,
            };
            match self
                .shared
                .call(
                    wire::client_request::TURN_STEER,
                    to_value(&params),
                    CALL_TIMEOUT,
                )
                .await
            {
                Ok(_) => {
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
            self.shared
                .state(|state| state.book.set_stop(Stop::Interrupt));
            if self.shared.state(|state| state.between()) {
                let outputs = self.shared.state(|state| state.end_held(now_ms()));
                self.shared.emit(outputs);
                return Ok(());
            }
            let started = self
                .wait_for(|state| state.native_turn().is_some() || state.book.turn_open().is_none())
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
                    .state(|state| state.book.interrupt_unanswered(now_ms()));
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
            // Codex ends the turn and leaves the commands it waited for running.
            for process in self.shared.state(|state| state.running_commands()) {
                let shared = Arc::clone(&self.shared);
                let thread = thread.clone();
                tokio::spawn(async move {
                    let _ = stop_command(&shared, thread, process).await;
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
                    self.shared.interrupt_timeout,
                )
                .await
            {
                return Err(InterruptError::Transport(message));
            }
            let ended = self
                .wait_for(|state| state.book.turn_open() != Some(&turn))
                .await;
            if ended {
                return Ok(());
            }
            let outputs = self
                .shared
                .state(|state| state.book.interrupt_unanswered(now_ms()));
            self.shared.emit(outputs);
            Err(InterruptError::Timeout)
        })
    }

    fn force_stop(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.shared.state(|state| state.book.set_stop(Stop::Force));
            self.shared.process.kill().await;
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
            let (said, rest): (Vec<_>, Vec<_>) = effects
                .into_iter()
                .partition(|effect| matches!(effect, Effect::Reply { .. }));
            for effect in said {
                if let Effect::Reply { id, result } = effect {
                    let said = json!({ "id": id, "result": result });
                    let sent = self.shared.process.lines.send(said).await;
                    sent.map_err(AdapterError::Transport)?;
                }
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
            let Some(thread) = self.native_session() else {
                return Err(AdapterError::Rollback(
                    "this thread has no engine session yet".into(),
                ));
            };
            let before = match target {
                RollbackTarget::ThreadStart => {
                    self.shared.process.close().await;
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
                    CALL_TIMEOUT,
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
                    CALL_TIMEOUT,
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

    fn background_pending(&self) -> u32 {
        self.shared.state(|state| state.background_pending())
    }

    fn close(self: Box<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            self.shared.process.close().await;
        })
    }
}
