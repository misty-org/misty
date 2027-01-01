use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::engine::approvals::may_owner_steer_or_stop;
use crate::engine::engine::EngineKind;
use crate::engine::harness::{
    AdapterError, EngineSession, InterruptError, SteerError, SteerInput, TurnInput,
};
use crate::engine::ids::{derive_item_id, ItemId, ThreadId, TurnId};
use crate::engine::items::{Attachment, Item, ItemBody, ItemStatus, NoticeLevel};
use crate::engine::outlived::can_outlive;
use crate::engine::output::{
    Disposition, EngineOutput, Failure, FailureClass, OutputSink, TerminalOutcome, TurnTerminal,
};
use crate::engine::usage::TokenUsage;
pub use misty_core::clock::now_ms;

pub const CAP_REACHED_MESSAGE: &str = "This turn reached its spending cap, so Misty stopped it.";
pub const LIMIT_RESUMES_MESSAGE: &str =
    "The engine's usage limit was reached. Misty sends this turn again once the limit resets.";
pub const LIMIT_WAITS_MESSAGE: &str =
    "The engine's usage limit was reached. Send the turn again once the limit resets.";
pub const RESUME_AFTER_LIMIT_PROMPT: &str =
    "Your usage limit has reset. Continue where you left off.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UsageCounting {
    PerCall,
    TurnTotal,
}

impl UsageCounting {
    pub fn for_engine(kind: EngineKind) -> Self {
        match kind {
            EngineKind::Codex => Self::PerCall,
            EngineKind::Claude | EngineKind::Acp(_) => Self::TurnTotal,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Caps {
    pub turn_tokens: Option<u64>,
    pub turn_cost_usd: Option<f64>,
}

impl Caps {
    pub fn is_empty(&self) -> bool {
        self.turn_tokens.is_none() && self.turn_cost_usd.is_none()
    }
}

#[derive(Clone, Debug)]
pub struct RunnerConfig {
    pub thread: ThreadId,
    pub counting: UsageCounting,
    pub caps: Caps,
    pub reports_cost: bool,
    pub counts_during_turn: bool,
    pub resume_after_limit: bool,
    /// When true (single-owner host / Bot runs), any confirmed device of the
    /// owner may stop or steer active turns, including scheduled/automation turns.
    pub same_owner_control: bool,
}

impl RunnerConfig {
    pub fn new(thread: ThreadId, engine: EngineKind) -> Self {
        let caps = crate::engine::capabilities::Capabilities::for_engine(engine);
        Self {
            thread,
            counting: UsageCounting::for_engine(engine),
            caps: Caps::default(),
            reports_cost: caps.caps.reports_cost,
            counts_during_turn: caps.caps.counts_during_turn,
            resume_after_limit: false,
            same_owner_control: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reason", content = "why", rename_all = "snake_case")]
pub enum QueueReason {
    NotTheSender,
    NoSteering,
    Compacting,
    Stopping,
    Declined(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", content = "queue", rename_all = "snake_case")]
pub enum SendOutcome {
    Started,
    Steered,
    Queue(QueueReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopOutcome {
    Interrupted,
    Unresponsive,
    ForceStopped,
    NothingRunning,
    NotAllowed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WakeReason {
    UsageLimitReset { failure: Failure },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wake {
    pub thread: ThreadId,
    pub turn: TurnId,
    pub at_ms: i64,
    pub sender: String,
    pub text: String,
    #[serde(skip)]
    pub attachments: Vec<Attachment>,
    pub reason: WakeReason,
}

pub type Waker = Arc<dyn Fn(Wake) + Send + Sync>;
type Interrupter = Arc<dyn Fn(TurnId) + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Eq)]
enum StopState {
    None,
    Requested,
    Unresponsive,
}

#[derive(Clone, Debug)]
struct Open {
    turn: TurnId,
    sender: String,
    text: String,
    attachments: Vec<Attachment>,
    stop: StopState,
    cap: Option<Failure>,
    tokens: u64,
    cost: f64,
    before: Option<u64>,
}

impl Open {
    fn of(input: &TurnInput) -> Self {
        Self {
            turn: input.turn.clone(),
            sender: input.sender.clone(),
            text: input.text.clone(),
            attachments: input.attachments.clone(),
            stop: StopState::None,
            cap: None,
            tokens: 0,
            cost: 0.0,
            before: None,
        }
    }
}

#[derive(Default)]
struct State {
    open: Option<Open>,
    last: Option<Open>,
    items: BTreeMap<ItemId, Item>,
    compacting: bool,
    /// How much the agent says goes on in the background.
    background: u32,
    ordinal: u32,
    settled: Vec<TurnId>,
    disposition: Option<Disposition>,
    wake: Option<Wake>,
    wake_task: Option<tokio::task::JoinHandle<()>>,
    closed: bool,
}

impl State {
    fn forget_wake(&mut self) -> Option<Wake> {
        if let Some(task) = self.wake_task.take() {
            task.abort();
        }
        self.wake.take()
    }

    fn forget_wake_of(&mut self, by: &str, same_owner_control: bool) {
        if self
            .wake
            .as_ref()
            .is_some_and(|wake| may_owner_steer_or_stop(&wake.sender, by, same_owner_control))
        {
            self.forget_wake();
        }
    }

    fn was_settled(&self, turn: &TurnId) -> bool {
        self.settled.iter().any(|kept| kept == turn)
    }

    fn mark_settled(&mut self, turn: TurnId) {
        self.settled.push(turn);
        if self.settled.len() > 16 {
            self.settled.remove(0);
        }
    }
}

pub struct RunnerCore {
    config: RunnerConfig,
    out: OutputSink,
    state: Mutex<State>,
    interrupter: Mutex<Option<Interrupter>>,
    waker: Mutex<Option<Waker>>,
}

impl RunnerCore {
    pub fn new(config: RunnerConfig, out: OutputSink) -> Arc<Self> {
        Arc::new(Self {
            config,
            out,
            state: Mutex::new(State::default()),
            interrupter: Mutex::new(None),
            waker: Mutex::new(None),
        })
    }

    pub fn sink(self: &Arc<Self>) -> OutputSink {
        let core = Arc::downgrade(self);
        Arc::new(move |output| {
            if let Some(core) = core.upgrade() {
                core.observe(output);
            }
        })
    }

    pub fn set_waker(&self, waker: Option<Waker>) {
        *lock(&self.waker) = waker;
    }

    fn resumes(&self) -> bool {
        self.config.resume_after_limit || lock(&self.waker).is_some()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    fn emit(&self, outputs: Vec<EngineOutput>) {
        for output in outputs {
            (self.out)(output);
        }
    }

    pub fn observe(self: &Arc<Self>, output: EngineOutput) {
        let mut cap_hit = None;
        let mut schedule = None;
        let forward = {
            let mut state = self.state();
            match output {
                EngineOutput::ItemUpserted(item) => {
                    self.track(&mut state, &item);
                    vec![EngineOutput::ItemUpserted(item)]
                }
                EngineOutput::TurnUpdated(record) => {
                    let continues = state.open.is_none()
                        && !record.status.is_terminal()
                        && state.last.as_ref().is_some_and(|last| {
                            record.turn_id != last.turn
                                && record
                                    .turn_id
                                    .as_str()
                                    .starts_with(&format!("{}+", base_of(&last.turn)))
                        });
                    if continues {
                        if let Some(last) = state.last.clone() {
                            state.open = Some(Open {
                                turn: record.turn_id.clone(),
                                stop: StopState::None,
                                cap: None,
                                tokens: 0,
                                cost: 0.0,
                                before: None,
                                ..last
                            });
                        }
                    }
                    vec![EngineOutput::TurnUpdated(record)]
                }
                EngineOutput::UsageUpdated(usage) => {
                    cap_hit = self.count(&mut state, &usage);
                    vec![EngineOutput::UsageUpdated(usage)]
                }
                EngineOutput::Terminal(terminal) => {
                    if state.was_settled(&terminal.turn_id) {
                        Vec::new()
                    } else {
                        let (outputs, wake) = self.settle(&mut state, terminal);
                        schedule = wake;
                        outputs
                    }
                }
                EngineOutput::BackgroundWork { pending } => {
                    state.background = pending;
                    vec![EngineOutput::BackgroundWork { pending }]
                }
                other => vec![other],
            }
        };
        self.emit(forward);
        if let Some(turn) = cap_hit {
            if let Some(interrupt) = lock(&self.interrupter).clone() {
                interrupt(turn);
            }
        }
        if let Some(wake) = schedule {
            self.schedule(wake);
        }
    }

    fn track(&self, state: &mut State, item: &Item) {
        state.ordinal = state.ordinal.max(item.ordinal);
        if let ItemBody::Compaction { .. } = item.body {
            state.compacting = !item.status.is_terminal();
        }
        if item.status.is_terminal() {
            state.items.remove(&item.id);
        } else {
            state.items.insert(item.id.clone(), item.clone());
        }
    }

    fn count(&self, state: &mut State, usage: &TokenUsage) -> Option<TurnId> {
        let caps = self.config.caps;
        let counting = self.config.counting;
        let reports_cost = self.config.reports_cost;
        let open = state.open.as_mut()?;
        match counting {
            UsageCounting::PerCall => match usage.thread_total {
                Some(thread_total) => {
                    let before = *open
                        .before
                        .get_or_insert(thread_total.saturating_sub(usage.total));
                    open.tokens = open.tokens.max(thread_total.saturating_sub(before));
                    open.cost = open.cost.max(usage.cost_usd.unwrap_or(0.0));
                }
                None => {
                    open.tokens = open.tokens.saturating_add(usage.total);
                    open.cost += usage.cost_usd.unwrap_or(0.0);
                }
            },
            UsageCounting::TurnTotal => {
                open.tokens = open.tokens.max(usage.total);
                open.cost = open.cost.max(usage.cost_usd.unwrap_or(0.0));
            }
        }
        if open.cap.is_some() || caps.is_empty() || !self.config.counts_during_turn {
            return None;
        }
        let over_tokens = caps.turn_tokens.is_some_and(|cap| open.tokens > cap);
        let over_cost = reports_cost && caps.turn_cost_usd.is_some_and(|cap| open.cost > cap);
        if !over_tokens && !over_cost {
            return None;
        }
        open.cap = Some(Failure {
            retryable: Some(false),
            ..Failure::new(FailureClass::CapReached, CAP_REACHED_MESSAGE)
        });
        Some(open.turn.clone())
    }

    fn runner_item(&self, state: &mut State, turn: &TurnId, kind: &str, body: ItemBody) -> Item {
        state.ordinal += 1;
        let mut item = Item::new(
            derive_item_id(turn, kind, Some("runner"), state.ordinal),
            self.config.thread.clone(),
            turn.clone(),
            state.ordinal,
            body,
        );
        let now = now_ms();
        item.started_at_ms = Some(now);
        item.finish(ItemStatus::Completed, now);
        item
    }

    fn settle(
        &self,
        state: &mut State,
        mut terminal: TurnTerminal,
    ) -> (Vec<EngineOutput>, Option<Wake>) {
        let now = now_ms();
        let mut out = Vec::new();
        let status = terminal.outcome.item_status();
        // The agent leaves a helper or command open on purpose while it goes on without its turn.
        let broken = terminal.disposition == Disposition::Broken;
        let goes_on =
            |item: &Item| !broken && state.background > 0 && item.turn_id == terminal.turn_id;
        let left: Vec<ItemId> = state
            .items
            .values()
            .filter(|item| goes_on(item) && can_outlive(&item.body))
            .map(|item| item.id.clone())
            .collect();
        let open_ids: Vec<ItemId> = state
            .items
            .iter()
            .filter(|(_, item)| broken || item.turn_id == terminal.turn_id)
            .filter(|(id, item)| {
                !left.contains(id) && !item.parent_id.as_ref().is_some_and(|id| left.contains(id))
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in open_ids {
            if let Some(mut item) = state.items.remove(&id) {
                if item.settle(status, now) {
                    out.push(EngineOutput::ItemUpserted(Box::new(item)));
                }
            }
        }
        let open = state.open.take_if(|open| open.turn == terminal.turn_id);
        if let Some(cap) = open.as_ref().and_then(|open| open.cap.clone()) {
            if !matches!(terminal.outcome, TerminalOutcome::Completed) {
                let item = self.runner_item(
                    state,
                    &terminal.turn_id,
                    "error",
                    ItemBody::Error {
                        failure: cap.clone(),
                        retry: None,
                    },
                );
                out.push(EngineOutput::ItemUpserted(Box::new(item)));
                terminal.outcome = TerminalOutcome::Failed { failure: cap };
            }
        }
        let mut wake = None;
        if let TerminalOutcome::Failed { failure } = &terminal.outcome {
            if failure.class == FailureClass::UsageLimit {
                if let (Some(at_ms), Some(open)) = (failure.reset_at_ms, open.as_ref()) {
                    wake = Some(Wake {
                        thread: self.config.thread.clone(),
                        turn: base_of(&terminal.turn_id),
                        at_ms,
                        sender: open.sender.clone(),
                        text: open.text.clone(),
                        attachments: open.attachments.clone(),
                        reason: WakeReason::UsageLimitReset {
                            failure: failure.clone(),
                        },
                    });
                }
                let message = if wake.is_some() && self.resumes() {
                    LIMIT_RESUMES_MESSAGE
                } else {
                    LIMIT_WAITS_MESSAGE
                };
                let item = self.runner_item(
                    state,
                    &terminal.turn_id,
                    "notice",
                    ItemBody::Notice {
                        level: NoticeLevel::Warning,
                        message: message.to_owned(),
                    },
                );
                out.push(EngineOutput::ItemUpserted(Box::new(item)));
            }
        }
        if let Some(open) = open {
            state.last = Some(open);
        }
        state.compacting = false;
        state.disposition = Some(terminal.disposition);
        state.mark_settled(terminal.turn_id.clone());
        // Told again with every turn, because work of an earlier turn may go on as well.
        if state.background > 0 {
            if broken {
                state.background = 0;
            }
            out.push(EngineOutput::BackgroundWork {
                pending: state.background,
            });
        }
        out.push(EngineOutput::Terminal(terminal));
        let wake = wake.filter(|_| self.resumes());
        if let Some(wake) = wake.clone() {
            state.forget_wake();
            state.wake = Some(wake);
        }
        (out, wake)
    }

    fn schedule(self: &Arc<Self>, wake: Wake) {
        let delay = Duration::from_millis((wake.at_ms - now_ms()).max(0) as u64);
        let core = Arc::clone(self);
        let turn = wake.turn.clone();
        let task = tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            let fired = {
                let mut state = core.state();
                state.wake_task = None;
                let closed = state.closed;
                state.wake.take_if(|kept| kept.turn == turn && !closed)
            };
            let waker = lock(&core.waker).clone();
            if let (Some(wake), Some(waker)) = (fired, waker) {
                waker(wake);
            }
        });
        let mut state = self.state();
        if state
            .wake
            .as_ref()
            .is_some_and(|kept| kept.turn == wake.turn)
            && !state.closed
        {
            if let Some(old) = state.wake_task.replace(task) {
                old.abort();
            }
        } else {
            task.abort();
        }
    }

    #[cfg(test)]
    pub(crate) fn pending_wake(&self) -> Option<Wake> {
        self.state().wake.clone()
    }

    pub fn open_turn(&self) -> Option<TurnId> {
        self.state().open.as_ref().map(|open| open.turn.clone())
    }

    pub fn turn_sender(&self) -> Option<String> {
        self.state().open.as_ref().map(|open| open.sender.clone())
    }

    pub fn reusable(&self) -> bool {
        let state = self.state();
        !state.closed && state.disposition != Some(Disposition::Broken)
    }

    pub fn settle_now(&self, outcome: TerminalOutcome) {
        let terminal = {
            let state = self.state();
            match state.open.as_ref() {
                Some(open) if !state.was_settled(&open.turn) => TurnTerminal {
                    thread_id: self.config.thread.clone(),
                    turn_id: open.turn.clone(),
                    outcome,
                    disposition: Disposition::Broken,
                    prompt_dropped: false,
                },
                _ => return,
            }
        };
        let outputs = {
            let mut state = self.state();
            self.settle(&mut state, terminal).0
        };
        self.emit(outputs);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn base_of(turn: &TurnId) -> TurnId {
    TurnId::from(turn.as_str().split('+').next().unwrap_or(turn.as_str()))
}

enum Plan {
    Start,
    Steer(TurnId),
    Queue(QueueReason),
}

pub struct TurnRunner<S> {
    core: Arc<RunnerCore>,
    session: S,
}

impl<S: Clone> Clone for TurnRunner<S> {
    fn clone(&self) -> Self {
        Self {
            core: Arc::clone(&self.core),
            session: self.session.clone(),
        }
    }
}

impl<S> TurnRunner<S>
where
    S: EngineSession + Clone + Sync + 'static,
{
    pub fn new(core: Arc<RunnerCore>, session: S) -> Self {
        let interrupting = session.clone();
        let interrupter: Interrupter = Arc::new(move |turn: TurnId| {
            let mut session = interrupting.clone();
            tokio::spawn(async move {
                if let Err(InterruptError::Timeout | InterruptError::Transport(_)) =
                    session.interrupt(turn).await
                {
                    session.force_stop().await;
                }
            });
        });
        *lock(&core.interrupter) = Some(interrupter);
        Self { core, session }
    }

    pub fn core(&self) -> &Arc<RunnerCore> {
        &self.core
    }

    pub fn session(&self) -> &S {
        &self.session
    }

    pub async fn send(
        &self,
        input: TurnInput,
        client_message_id: &str,
    ) -> Result<SendOutcome, AdapterError> {
        let plan = {
            let mut state = self.core.state();
            if state.closed {
                return Err(AdapterError::SessionStopped);
            }
            let plan = match state.open.as_ref() {
                None => {
                    state.open = Some(Open::of(&input));
                    Plan::Start
                }
                Some(open) if open.stop != StopState::None => Plan::Queue(QueueReason::Stopping),
                Some(open)
                    if !may_owner_steer_or_stop(
                        &open.sender,
                        &input.sender,
                        self.core.config.same_owner_control,
                    ) =>
                {
                    Plan::Queue(QueueReason::NotTheSender)
                }
                Some(open) => {
                    let turns = self.session.capabilities().turns;
                    if !turns.supports_active_steering {
                        Plan::Queue(QueueReason::NoSteering)
                    } else if state.compacting && !turns.active_steering_during_compaction {
                        Plan::Queue(QueueReason::Compacting)
                    } else {
                        Plan::Steer(open.turn.clone())
                    }
                }
            };
            if matches!(plan, Plan::Start | Plan::Steer(_)) {
                state.forget_wake();
            }
            plan
        };
        match plan {
            Plan::Queue(reason) => Ok(SendOutcome::Queue(reason)),
            Plan::Start => {
                let turn = input.turn.clone();
                let mut session = self.session.clone();
                match session.start_turn(input).await {
                    Ok(()) => Ok(SendOutcome::Started),
                    Err(error) => {
                        let mut state = self.core.state();
                        if state.open.as_ref().is_some_and(|open| open.turn == turn) {
                            state.open = None;
                        }
                        // The agent just went on by itself, so the message waits for that.
                        if error == AdapterError::ThreadInUse {
                            return Ok(SendOutcome::Queue(QueueReason::NoSteering));
                        }
                        Err(error)
                    }
                }
            }
            Plan::Steer(turn) => {
                let mut session = self.session.clone();
                let steer = SteerInput {
                    turn,
                    text: input.text,
                    attachments: input.attachments,
                    sender: input.sender,
                    client_message_id: client_message_id.to_owned(),
                };
                Ok(match session.steer(steer).await {
                    Ok(()) => SendOutcome::Steered,
                    Err(SteerError::Declined(reason)) => {
                        SendOutcome::Queue(QueueReason::Declined(reason))
                    }
                    Err(SteerError::Unsupported | SteerError::NotActive) => {
                        SendOutcome::Queue(QueueReason::NoSteering)
                    }
                })
            }
        }
    }

    pub async fn stop(&self, by: &str) -> StopOutcome {
        self.stop_with_escalation(by, false).await
    }

    pub async fn stop_with_escalation(&self, by: &str, escalate: bool) -> StopOutcome {
        let same_owner = self.core.config.same_owner_control;
        let turn = {
            let mut state = self.core.state();
            let turn = match state.open.as_mut() {
                None => {
                    state.forget_wake_of(by, same_owner);
                    return StopOutcome::NothingRunning;
                }
                Some(open) if !may_owner_steer_or_stop(&open.sender, by, same_owner) => {
                    return StopOutcome::NotAllowed
                }
                Some(open) if open.stop == StopState::Unresponsive => None,
                Some(open) => {
                    open.stop = StopState::Requested;
                    Some(open.turn.clone())
                }
            };
            state.forget_wake();
            turn
        };
        let Some(turn) = turn else {
            return self.force_stop(by).await;
        };
        let mut session = self.session.clone();
        match session.interrupt(turn.clone()).await {
            Ok(()) => StopOutcome::Interrupted,
            Err(InterruptError::NotActive) => StopOutcome::NothingRunning,
            Err(InterruptError::Timeout) => {
                if let Some(open) = self
                    .core
                    .state()
                    .open
                    .as_mut()
                    .filter(|open| open.turn == turn)
                {
                    open.stop = StopState::Unresponsive;
                }
                if escalate {
                    self.force_stop(by).await
                } else {
                    StopOutcome::Unresponsive
                }
            }
            Err(InterruptError::Transport(_)) => self.force_stop(by).await,
        }
    }

    pub async fn force_stop(&self, by: &str) -> StopOutcome {
        let same_owner = self.core.config.same_owner_control;
        {
            let mut state = self.core.state();
            match state.open.as_ref() {
                None => {
                    state.forget_wake_of(by, same_owner);
                    return StopOutcome::NothingRunning;
                }
                Some(open) if !may_owner_steer_or_stop(&open.sender, by, same_owner) => {
                    return StopOutcome::NotAllowed
                }
                Some(_) => {}
            }
            state.forget_wake();
        }
        let mut session = self.session.clone();
        session.force_stop().await;
        self.core.settle_now(TerminalOutcome::Interrupted);
        StopOutcome::ForceStopped
    }

    pub async fn close(&self) {
        {
            let mut state = self.core.state();
            state.closed = true;
            state.forget_wake();
        }
        Box::new(self.session.clone()).close().await;
        self.core.settle_now(TerminalOutcome::Interrupted);
    }
}

#[cfg(test)]
#[path = "turn_runner_tests.rs"]
mod tests;
