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

use std::sync::Arc;

use futures_util::future::BoxFuture;
use misty_core::clock::now_ms;

use crate::engine::harness::{
    AdapterError, EngineSession, ForkInput, InterruptError, NativeSession, OpenSession,
    RequestAnswer, RollbackTarget, Snapshot, SteerError, SteerInput, TurnInput,
};
use crate::engine::ids::{RequestId, TurnId};
use crate::engine::output::OutputSink;
use crate::engine::process::{wait_until, CallError, Setup};
use crate::engine::turn_book::Stop;

use process::{ensure_process, failure_of, interrupt_native, run_effects, send_turn, tell, Shared};
use translate::{Effect, State};

const COMPACT: &str = "/compact";

#[derive(Clone)]
pub struct MuseSession {
    shared: Arc<Shared>,
}

impl MuseSession {
    pub fn open(setup: Setup, input: OpenSession, out: OutputSink) -> Self {
        Self {
            shared: Arc::new(Shared::new(setup, input, out)),
        }
    }

    pub fn native_session(&self) -> Option<String> {
        self.shared
            .state(|state| state.session().map(str::to_owned))
    }

    pub fn open_turn(&self) -> Option<TurnId> {
        self.shared.state(|state| state.book.turn_open().cloned())
    }

    pub async fn running(&self) -> bool {
        self.shared.process.is_running().await
    }

    async fn wait_for(&self, done: impl Fn(&State) -> bool) -> bool {
        let done = || self.shared.state(|state| done(state));
        wait_until(&self.shared.progress, self.shared.interrupt_timeout, done).await
    }

    fn unanswered(&self) -> InterruptError {
        let outputs = self
            .shared
            .state(|state| state.book.interrupt_unanswered(now_ms()));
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
                        .book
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
                .state(|state| state.failed_to_start(failure_of(&error), now_ms()));
            self.shared.emit(outputs);
            if !refused_before_prompt {
                self.shared.process.close().await;
            }
            Err(AdapterError::TurnStart {
                refused_before_prompt,
                message,
            })
        })
    }

    fn steer(&mut self, input: SteerInput) -> BoxFuture<'_, Result<(), SteerError>> {
        Box::pin(async move {
            let compacting = self.shared.state(|state| {
                let (turn, text) = (&input.turn, &input.text);
                state.book.may_steer(turn, text, &input.sender)?;
                Ok(state.compacting())
            })?;
            if compacting {
                return Err(SteerError::Declined(
                    "Muse is shortening this chat. Send the message after that.".into(),
                ));
            }
            let accepted = self
                .wait_for(|state| state.accepted() || state.book.turn_open() != Some(&input.turn))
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
            self.shared
                .state(|state| state.book.set_stop(Stop::Interrupt));
            // Muse has no way to stop shortening a chat, so its server is closed.
            if self.shared.state(|state| state.compacting()) {
                self.shared.process.close().await;
                return Ok(());
            }
            let over = |state: &State| state.book.turn_open() != Some(&turn);
            let ready = self.wait_for(|state| state.accepted() || over(state)).await;
            if self.shared.state(|state| over(state)) {
                return Ok(());
            }
            if !ready {
                return Err(self.unanswered());
            }
            let natives = self.shared.state(|state| state.native_turns());
            for native in &natives {
                if let Err(CallError::Stopped(why)) =
                    interrupt_native(&self.shared, native, self.shared.interrupt_timeout).await
                {
                    return Err(InterruptError::Transport(why));
                }
            }
            if self.wait_for(over).await {
                Ok(())
            } else {
                Err(self.unanswered())
            }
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
            self.shared.process.close().await;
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
        Box::pin(async move { self.shared.process.close().await })
    }
}
