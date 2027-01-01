//! The runner: keeps the real agent programs open and passes messages and outputs both ways. It decides nothing about
//! what an agent may do, writes nothing to the threads and never talks to the server. That is the worker's part.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use misty_core::protocol::{HostError, HostEvent, Reply};
use serde_json::Value;
use tokio::sync::mpsc;

use super::ticket::{Prepared, Staged, Ticket};
use crate::engine::harness::{RequestAnswer, TurnInput};
use crate::engine::items::InputIntent;
use crate::engine::output::EngineOutput;
use crate::engine::turn_runner::{SendOutcome, StopOutcome};
use crate::engine::TurnId;
use crate::host::clients::Clients;
use crate::host::runs::engines::{Engines, OpenRequest};

/// The runner's own name among those the engine sessions report to. No window ever has it.
pub(crate) const RUNNER_CLIENT: u64 = 1 << 61;
/// How long a program stays open after its last turn, so the next message starts at once.
const KEEP_OPEN: Duration = Duration::from_secs(30 * 60);
/// How many programs stay open with nothing to do. Each takes memory, so the one that waited longest closes first.
const MOST_IDLE: usize = 6;

/// What an agent's program said, in the order it said it.
#[derive(Debug)]
pub(crate) enum Heard {
    Output {
        seq: u64,
        output: Box<EngineOutput>,
        raw: String,
    },
    /// Something the agent wants to do, which needs a yes or a no.
    Gate {
        ask: u64,
        gate: String,
    },
    Granted(String),
    Frame(String),
    Closed,
}

struct Open {
    fingerprint: String,
    /// The worker that listens now.
    hears: mpsc::UnboundedSender<Heard>,
    /// Goes up with every turn, so an old timer never closes a program that works again.
    turn: u64,
    /// When it got its last turn or ended one.
    used: Instant,
    /// The agent waits for an answer to its plan after its turn, or has work going in the background.
    keep: bool,
    /// What the program was started with. The files go with it.
    staged: Staged,
}

pub(crate) struct Runner {
    engines: Arc<Engines>,
    open: Mutex<HashMap<String, Open>>,
    runtime: tokio::runtime::Handle,
}

/// Why a message didn't get to its agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotSent {
    /// The program is still busy with something else.
    Busy,
    Failed(String),
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn answer_in<T: serde::de::DeserializeOwned>(reply: Reply) -> Option<T> {
    match reply {
        Reply::Engine(raw) => serde_json::from_str(&raw).ok(),
        _ => None,
    }
}

impl Runner {
    pub(crate) fn new(
        engines: Arc<Engines>,
        clients: &Clients,
        runtime: tokio::runtime::Handle,
    ) -> Arc<Self> {
        let runner = Arc::new(Self {
            engines,
            open: Mutex::default(),
            runtime,
        });
        let hears = Arc::downgrade(&runner);
        clients.insert_sink(
            RUNNER_CLIENT,
            Arc::new(move |event| {
                if let Some(runner) = hears.upgrade() {
                    runner.hear(event);
                }
            }),
        );
        runner
    }

    fn hear(&self, event: HostEvent) {
        let (session, heard) = match event {
            HostEvent::EngineOutput {
                session,
                seq,
                output,
            } => match serde_json::from_str(&output) {
                Ok(read) => (
                    session,
                    Heard::Output {
                        seq,
                        output: Box::new(read),
                        raw: output,
                    },
                ),
                Err(error) => {
                    // The error itself can quote what the agent said.
                    let (kind, at) = (error.classify(), error.column());
                    tracing::warn!(?kind, at, "an agent said something Misty can't read");
                    return;
                }
            },
            HostEvent::EngineGate { session, ask, gate } => (session, Heard::Gate { ask, gate }),
            HostEvent::EngineGranted { session, grant } => (session, Heard::Granted(grant)),
            HostEvent::EngineFrame { session, frame } => (session, Heard::Frame(frame)),
            HostEvent::EngineClosed { session } => (session, Heard::Closed),
            _ => return,
        };
        let mut open = lock(&self.open);
        if matches!(heard, Heard::Closed) {
            if let Some(gone) = open.remove(&session) {
                let _ = gone.hears.send(heard);
            }
            return;
        }
        if let Some(one) = open.get(&session) {
            let _ = one.hears.send(heard);
        }
    }

    /// Whether the agent's program is open and does nothing right now.
    fn is_free(&self, key: &str) -> bool {
        self.engines
            .session_info(key)
            .is_some_and(|info| info.open_turn.is_none())
    }

    pub(crate) fn has_open_turn(&self, key: &str) -> bool {
        self.engines
            .session_info(key)
            .is_some_and(|info| info.open_turn.is_some())
    }

    /// Whether the program does this ticket's turn right now, or one that went on from it.
    pub(crate) fn works_on(&self, key: &str, ticket: &str) -> bool {
        self.engines
            .session_info(key)
            .and_then(|info| info.open_turn)
            .is_some_and(|turn| {
                turn.strip_prefix(ticket)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('+'))
            })
    }

    /// Whether the ticket can go on in the program that is open, and nothing new has to start.
    pub(crate) fn can_reuse(&self, ticket: &Ticket, prepared: &Prepared) -> bool {
        let key = ticket.session_key();
        !prepared.fresh
            && prepared.resume.is_none()
            && prepared.rollback_before_turn.is_none()
            // Claude Code takes a cost limit only when it starts.
            && prepared.spec.caps.turn_cost_usd.is_none()
            && !prepared.fingerprint.is_empty()
            && lock(&self.open)
                .get(&key)
                .is_some_and(|open| open.fingerprint == prepared.fingerprint)
            && self.is_free(&key)
    }

    /// Opens the agent's program for a ticket, or takes the one that is open. What it says from now on goes to the
    /// receiver.
    pub(crate) async fn open(
        self: &Arc<Self>,
        ticket: &Ticket,
        prepared: &mut Prepared,
    ) -> Result<mpsc::UnboundedReceiver<Heard>, NotSent> {
        let key = ticket.session_key();
        let (hears, heard) = mpsc::unbounded_channel();
        if self.can_reuse(ticket, prepared) {
            if let Some(open) = lock(&self.open).get_mut(&key) {
                open.hears = hears;
                open.turn += 1;
                open.used = Instant::now();
                open.keep = false;
                open.staged.add(std::mem::take(&mut prepared.staged));
                return Ok(heard);
            }
        }
        if self.has_open_turn(&key) {
            return Err(NotSent::Busy);
        }
        self.close(&key).await;
        let spec = serde_json::to_string(&prepared.spec)
            .map_err(|error| NotSent::Failed(error.to_string()))?;
        lock(&self.open).insert(
            key.clone(),
            Open {
                fingerprint: prepared.fingerprint.clone(),
                hears,
                turn: 1,
                used: Instant::now(),
                keep: false,
                staged: std::mem::take(&mut prepared.staged),
            },
        );
        let opened = self.engines.open(
            RUNNER_CLIENT,
            OpenRequest {
                session: key.clone(),
                run_id: ticket.id.clone(),
                account: ticket.owner().to_owned(),
                spec,
                // Only so that the thread says it goes on after a limit. The queue does the waiting.
                wake: prepared.after_limit.is_some(),
            },
        );
        if let Err(error) = opened {
            lock(&self.open).remove(&key);
            return Err(NotSent::Failed(error.to_string()));
        }
        Ok(heard)
    }

    /// Gives the agent the ticket's message.
    pub(crate) async fn send(
        &self,
        ticket: &Ticket,
        text: String,
        prepared: &Prepared,
    ) -> Result<(), NotSent> {
        let input = TurnInput {
            turn: TurnId::from(ticket.id.as_str()),
            text,
            attachments: prepared.attachments.clone(),
            sender: ticket.owner().to_owned(),
            intent: InputIntent::TurnStart,
        };
        match self
            .pass(ticket, input, &ticket.id, prepared.skills.clone())
            .await?
        {
            SendOutcome::Started => Ok(()),
            _ => Err(NotSent::Busy),
        }
    }

    /// Adds something to what the agent is doing. False when it can't take anything right now.
    pub(crate) async fn steer(
        &self,
        ticket: &Ticket,
        text: String,
        message_id: &str,
        skills: Vec<(String, String)>,
    ) -> Result<bool, NotSent> {
        let turn = self
            .engines
            .session_info(&ticket.session_key())
            .and_then(|info| info.open_turn)
            .ok_or(NotSent::Busy)?;
        let input = TurnInput {
            turn: TurnId::from(turn.as_str()),
            text,
            attachments: Vec::new(),
            sender: ticket.owner().to_owned(),
            intent: InputIntent::Steer,
        };
        Ok(matches!(
            self.pass(ticket, input, message_id, skills).await?,
            SendOutcome::Steered
        ))
    }

    async fn pass(
        &self,
        ticket: &Ticket,
        input: TurnInput,
        message_id: &str,
        skills: Vec<(String, String)>,
    ) -> Result<SendOutcome, NotSent> {
        let failed = |error: HostError| NotSent::Failed(error.to_string());
        let input =
            serde_json::to_string(&input).map_err(|error| NotSent::Failed(error.to_string()))?;
        let sending = self
            .engines
            .send(
                &ticket.session_key(),
                ticket.id.clone(),
                &input,
                message_id.to_owned(),
                skills,
            )
            .map_err(failed)?;
        let reply = sending.await.map_err(failed)?;
        answer_in(reply)
            .ok_or_else(|| NotSent::Failed("The agent's program answered nothing.".to_owned()))
    }

    /// Stops the agent. The end of its turn comes as an output like any other.
    pub(crate) async fn stop(&self, key: &str, by: &str, force: bool) -> Option<StopOutcome> {
        let stopping = self.engines.stop(key, by.to_owned(), force).ok()?;
        answer_in(stopping.await.ok()?)
    }

    pub(crate) async fn answer(
        &self,
        key: &str,
        request: &str,
        answer: &RequestAnswer,
        by: &str,
    ) -> Result<(), String> {
        let answer = serde_json::to_string(answer).map_err(|error| error.to_string())?;
        self.engines
            .answer(key, request.to_owned(), &answer, by.to_owned())
            .map_err(|error| error.to_string())?
            .await
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    /// Asks the program something that is no message, such as how full its context is.
    pub(crate) async fn call(&self, key: &str, call: &Value) -> Result<Value, String> {
        let reply = self
            .engines
            .call(key, &call.to_string())
            .map_err(|error| error.to_string())?
            .await
            .map_err(|error| error.to_string())?;
        Ok(answer_in(reply).unwrap_or(Value::Null))
    }

    pub(crate) fn verdict(&self, key: &str, ask: u64, verdict: &str) {
        let _ = self.engines.verdict(key, ask, verdict);
    }

    /// Listens to a program again from its first output, after the worker that listened is gone.
    pub(crate) fn listen_again(
        &self,
        ticket: &Ticket,
        fingerprint: &str,
    ) -> Option<mpsc::UnboundedReceiver<Heard>> {
        let key = ticket.session_key();
        self.engines.session_info(&key)?;
        let (hears, heard) = mpsc::unbounded_channel();
        {
            let mut open = lock(&self.open);
            let turn = open.get(&key).map_or(1, |known| known.turn + 1);
            let (fingerprint, staged) = open.remove(&key).map_or_else(
                || (fingerprint.to_owned(), Staged::default()),
                |known| (known.fingerprint, known.staged),
            );
            open.insert(
                key.clone(),
                Open {
                    fingerprint,
                    hears,
                    turn,
                    used: Instant::now(),
                    keep: false,
                    staged,
                },
            );
        }
        self.engines.attach(RUNNER_CLIENT, &key, 0).ok()?;
        Some(heard)
    }

    /// Whether the program has to stay open although its turn is over.
    pub(crate) fn keep(&self, key: &str, keep: bool) {
        if let Some(open) = lock(&self.open).get_mut(key) {
            open.keep = keep;
        }
    }

    pub(crate) fn is_kept(&self, key: &str) -> bool {
        lock(&self.open).get(key).is_some_and(|open| open.keep)
    }

    /// Keeps only so many programs open that do nothing.
    fn close_the_oldest(self: &Arc<Self>) {
        let mut idle: Vec<(Instant, u64, String)> = lock(&self.open)
            .iter()
            .filter(|(_, open)| !open.keep)
            .map(|(key, open)| (open.used, open.turn, key.clone()))
            .collect();
        idle.retain(|(_, _, key)| self.is_free(key));
        idle.sort_unstable();
        let too_many = idle.len().saturating_sub(MOST_IDLE);
        for (_, turn, key) in idle.into_iter().take(too_many) {
            let runner = Arc::clone(self);
            self.runtime.spawn(async move {
                let same = lock(&runner.open)
                    .get(&key)
                    .is_some_and(|open| open.turn == turn && !open.keep);
                if same && runner.is_free(&key) {
                    runner.close(&key).await;
                }
            });
        }
    }

    /// Closes the program later, unless it gets something to do before that.
    pub(crate) fn close_when_idle(self: &Arc<Self>, key: &str) {
        let Some(turn) = lock(&self.open).get_mut(key).map(|open| {
            open.used = Instant::now();
            open.turn
        }) else {
            return;
        };
        self.close_the_oldest();
        let (runner, key) = (Arc::downgrade(self), key.to_owned());
        self.runtime.spawn(async move {
            loop {
                tokio::time::sleep(KEEP_OPEN).await;
                let Some(runner) = runner.upgrade() else {
                    return;
                };
                let kept = lock(&runner.open)
                    .get(&key)
                    .filter(|open| open.turn == turn)
                    .map(|open| open.keep);
                match kept {
                    None => return,
                    Some(true) => {}
                    Some(false) if runner.is_free(&key) => {
                        runner.close(&key).await;
                        return;
                    }
                    Some(false) => {}
                }
            }
        });
    }

    pub(crate) async fn close(&self, key: &str) {
        let _ = self.engines.close(key).await;
        if let Some(gone) = lock(&self.open).remove(key) {
            let _ = gone.hears.send(Heard::Closed);
        }
    }

    /// Closes the programs of a thread that do nothing.
    pub(crate) async fn close_idle(&self, account: &str, thread: Option<&str>) {
        let idle: Vec<String> = lock(&self.open)
            .keys()
            .filter(|key| {
                let mut parts = key.split('\n').skip(1);
                parts.next() == Some(account)
                    && thread.is_none_or(|thread| parts.next() == Some(thread))
            })
            .filter(|key| !self.has_open_turn(key))
            .cloned()
            .collect();
        for key in idle {
            self.close(&key).await;
        }
    }
}
