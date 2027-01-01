//! Muse, over the server its own program runs (`muse serve`).

mod about;
mod asks;
mod launch;
mod limits;
pub mod models;
mod process;
mod steps;
pub mod translate;
mod wire;

pub use about::Muse;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use misty_core::clock::now_ms;
use serde_json::Value;

use crate::engine::approvals::may_steer_or_stop;
use crate::engine::gate::SharedGate;
use crate::engine::harness::{
    is_agent_command, AdapterError, EngineSession, ForkInput, InterruptError, NativeSession,
    OpenSession, RequestAnswer, RollbackTarget, Snapshot, SteerError, SteerInput, TurnInput,
};
use crate::engine::ids::{RequestId, TurnId};
use crate::engine::output::OutputSink;
use crate::engine::transport::Spawner;

use process::{
    ensure_process, interrupt_native, run_effects, send_turn, shut, tell, CallError, Shared,
};
use translate::{Effect, State, Stop};

pub const INTERRUPT_TIMEOUT: Duration = Duration::from_secs(10);

const COMPACT: &str = "/compact";

pub type Observer = Arc<dyn Fn(&Value) + Send + Sync>;

#[derive(Clone)]
pub struct MuseAdapter {
    spawner: Arc<dyn Spawner>,
    gate: SharedGate,
    observer: Option<Observer>,
    writable: Vec<PathBuf>,
    interrupt_timeout: Duration,
}

impl MuseAdapter {
    pub fn new(spawner: Arc<dyn Spawner>, gate: SharedGate) -> Self {
        Self {
            spawner,
            gate,
            observer: None,
            writable: Vec::new(),
            interrupt_timeout: INTERRUPT_TIMEOUT,
        }
    }

    pub fn with_observer(mut self, observer: Observer) -> Self {
        self.observer = Some(observer);
        self
    }

    /// The folders beside the chat's own where edits may be accepted without asking.
    pub fn with_writable(mut self, writable: Vec<PathBuf>) -> Self {
        self.writable = writable;
        self
    }

    pub fn with_interrupt_timeout(mut self, timeout: Duration) -> Self {
        self.interrupt_timeout = timeout;
        self
    }

    pub fn open(&self, input: OpenSession, out: OutputSink) -> MuseSession {
        let session = input
            .resume
            .as_ref()
            .filter(|native| !native.session_id.is_empty())
            .map(|native| native.session_id.clone());
        let mut write_roots = vec![input.folder.clone()];
        for dir in &self.writable {
            let dir = input.folder.join(dir);
            if !write_roots.contains(&dir) {
                write_roots.push(dir);
            }
        }
        let state = State::new(input.thread.clone(), session);
        MuseSession {
            shared: Arc::new(Shared::new(
                out,
                Arc::clone(&self.spawner),
                Arc::clone(&self.gate),
                self.observer.clone(),
                write_roots,
                state,
                input,
            )),
            interrupt_timeout: self.interrupt_timeout,
        }
    }
}

#[derive(Clone)]
pub struct MuseSession {
    shared: Arc<Shared>,
    interrupt_timeout: Duration,
}

impl MuseSession {
    pub fn native_session(&self) -> Option<String> {
        self.shared
            .state(|state| state.session().map(str::to_owned))
    }

    pub fn open_turn(&self) -> Option<TurnId> {
        self.shared.state(|state| state.turn_open().cloned())
    }

    pub async fn running(&self) -> bool {
        self.shared.running().await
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

    fn unanswered(&self) -> InterruptError {
        let outputs = self
            .shared
            .state(|state| state.interrupt_unanswered(now_ms()));
        self.shared.emit(outputs);
        InterruptError::Timeout
    }
}

impl EngineSession for MuseSession {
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
            let compact = input.text.trim() == COMPACT && input.attachments.is_empty();
            let native = (!compact).then(launch::new_id);
            // Muse may have begun a turn of its own while its server started.
            let outputs = self
                .shared
                .state(|state| {
                    state
                        .turn_open()
                        .is_none()
                        .then(|| state.begin_turn(&input, native.clone(), now_ms()))
                })
                .ok_or(AdapterError::ThreadInUse)?;
            self.shared.emit(outputs);
            let sent = match &native {
                Some(native) => {
                    send_turn(&self.shared, native, &input.text, &input.attachments).await
                }
                None => process::compact(&self.shared).await,
            };
            let Err(error) = sent else {
                return Ok(());
            };
            let message = error.to_string();
            // Without an answer Muse may still work on it, and nobody would see what it does.
            let refused_before_prompt = matches!(error, CallError::Refused { .. });
            let outputs = self
                .shared
                .state(|state| state.failed_to_start(error.failure(), now_ms()));
            self.shared.emit(outputs);
            if !refused_before_prompt {
                shut(&self.shared).await;
            }
            Err(AdapterError::TurnStart {
                refused_before_prompt,
                message,
            })
        })
    }

    fn steer(&mut self, input: SteerInput) -> BoxFuture<'_, Result<(), SteerError>> {
        Box::pin(async move {
            let (open, sender, compacting) = self.shared.state(|state| {
                (
                    state.turn_open().cloned(),
                    state.turn_sender().map(str::to_owned),
                    state.compacting(),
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
            if compacting {
                return Err(SteerError::Declined(
                    "Muse is shortening this chat. Send the message after that.".into(),
                ));
            }
            let accepted = self
                .wait_for(
                    |state| state.accepted() || state.turn_open() != Some(&input.turn),
                    self.interrupt_timeout,
                )
                .await;
            if !accepted || self.open_turn().as_ref() != Some(&input.turn) {
                return Err(SteerError::NotActive);
            }
            let parts = launch::input(None, &input.text, &input.attachments)
                .map_err(SteerError::Declined)?;
            match process::steer(&self.shared, parts).await {
                Ok(()) => {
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
                Err(error @ CallError::Refused { .. }) => {
                    Err(SteerError::Declined(error.to_string()))
                }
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
            // Muse has no way to stop shortening a chat, so its server is closed.
            if self.shared.state(|state| state.compacting()) {
                shut(&self.shared).await;
                return Ok(());
            }
            let over = |state: &State| state.turn_open() != Some(&turn);
            let ready = self
                .wait_for(
                    |state| state.accepted() || over(state),
                    self.interrupt_timeout,
                )
                .await;
            if self.shared.state(|state| over(state)) {
                return Ok(());
            }
            if !ready {
                return Err(self.unanswered());
            }
            let natives = self.shared.state(|state| state.native_turns());
            for native in &natives {
                if let Err(CallError::Stopped(why)) =
                    interrupt_native(&self.shared, native, self.interrupt_timeout).await
                {
                    return Err(InterruptError::Transport(why));
                }
            }
            if self.wait_for(over, self.interrupt_timeout).await {
                Ok(())
            } else {
                Err(self.unanswered())
            }
        })
    }

    fn force_stop(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.shared.state(|state| state.set_stop(Stop::Force));
            process::kill(&self.shared).await;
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
                .map_err(|why| match why {
                    "unknown" => AdapterError::UnknownRequest(request),
                    why => AdapterError::Protocol(why.to_owned()),
                })?;
            let (said, rest): (Vec<Effect>, Vec<Effect>) = effects
                .into_iter()
                .partition(|effect| matches!(effect, Effect::Tell { .. }));
            let mut failed = None;
            for effect in said {
                if let Effect::Tell { method, params } = effect {
                    if let Err(CallError::Stopped(why)) = tell(&self.shared, method, params).await {
                        failed = Some(why);
                    }
                }
            }
            run_effects(&self.shared, rest);
            failed.map_or(Ok(()), |why| Err(AdapterError::Transport(why)))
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
            if target != RollbackTarget::ThreadStart {
                return Err(AdapterError::Rollback(
                    "Muse can't go back to an earlier message".into(),
                ));
            }
            shut(&self.shared).await;
            self.shared.state(State::forget_session);
            Ok(Snapshot {
                native: None,
                native_turns: Vec::new(),
                items: Vec::new(),
            })
        })
    }

    fn fork(&mut self, _input: ForkInput) -> BoxFuture<'_, Result<NativeSession, AdapterError>> {
        Box::pin(async { Err(AdapterError::Unsupported("fork a thread")) })
    }

    fn background_pending(&self) -> u32 {
        self.shared.state(|state| state.background_pending())
    }

    fn close(self: Box<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async move { shut(&self.shared).await })
    }
}
