//! The workers. One takes a ticket and owns it to its end: it asks the permission wall, tells the runner what to do,
//! saves everything the agent says and tells the windows. Nothing else writes a ticket's turn.

use std::sync::Arc;
use std::time::{Duration, Instant};

use misty_core::clock::now_ms;
use misty_core::protocol::agent_runs::AgentRun;
use serde_json::json;
use tokio::sync::{mpsc, oneshot, OwnedSemaphorePermit};

use super::runner::{Heard, NotSent};
use super::ticket::{Prepared, State, Ticket};
use super::transcript::{with_ended_step, Transcript};
use super::{lock, native, replay, switching, wall};
use crate::engine::harness::NativeSession;
use crate::engine::items::Item;
use crate::engine::outlived::can_outlive;
use crate::engine::output::{Disposition, EngineOutput, FailureClass, TerminalOutcome};
use crate::engine::turn_runner::RESUME_AFTER_LIMIT_PROMPT;
use crate::engine::TurnId;
use crate::host::mcp::mcp_proxy::USUAL_PORT;
use crate::host::mcp::mcp_server::HostMcpServer;
use crate::host::remote::remote_control::RemoteControl;
use crate::host::runs::agent_runs::TrackedRun;

/// How often a turn that is being written is saved.
const SAVE_EVERY: Duration = Duration::from_secs(1);
/// The queue is looked at again after this, whatever happens.
const LOOK_AGAIN: Duration = Duration::from_secs(30);
const TRY_AGAIN_MS: i64 = 3_000;
const CRASHED: &str =
    "Misty stopped while this was running, and the agent's own session doesn't say how it ended. \
Look at what changed before you ask again.";

/// A turn as it is right now.
#[derive(Debug, Default)]
pub(crate) struct TurnNow {
    pub said: Vec<(u64, String)>,
    /// The last output that is in it.
    pub seq: u64,
}

/// What a window or tool wants from the worker that has a ticket.
pub(crate) enum Tell {
    Now(oneshot::Sender<TurnNow>),
    /// A step of Misty's own, such as an agent this one started.
    Show(Box<Item>),
}

/// Why a ticket didn't start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NoStart {
    /// It stays in the queue.
    Later {
        why: String,
        held: &'static str,
        after_ms: i64,
    },
    Over {
        state: State,
        why: String,
    },
}

impl NoStart {
    pub(crate) fn later(why: impl Into<String>, after_ms: i64) -> Self {
        Self::Later {
            why: why.into(),
            held: "",
            after_ms,
        }
    }

    pub(crate) fn failed(why: impl Into<String>) -> Self {
        Self::Over {
            state: State::Failed,
            why: why.into(),
        }
    }

    pub(crate) fn stopped() -> Self {
        Self::Over {
            state: State::Stopped,
            why: String::new(),
        }
    }
}

struct Started {
    prepared: Prepared,
    transcript: Transcript,
    hears: mpsc::UnboundedReceiver<Heard>,
}

struct Following {
    ticket: Ticket,
    key: String,
    transcript: Transcript,
    hears: mpsc::UnboundedReceiver<Heard>,
    told: mpsc::UnboundedReceiver<Tell>,
    permit: Option<OwnedSemaphorePermit>,
    run: AgentRun,
    began: Instant,
    /// The last output in the transcript.
    heard: u64,
    dirty: bool,
    saved: Instant,
    /// Whether what the program says now belongs to this ticket.
    ours: bool,
    over: bool,
    pending: u32,
    cost_usd: f64,
    after_limit: Option<super::ticket::AfterLimit>,
}

impl RemoteControl {
    /// Starts looking after the queue. What an earlier start of this program left behind comes first.
    pub(crate) fn run_threads(self: &Arc<Self>) {
        let this = Arc::downgrade(self);
        self.runtime.spawn(async move {
            if let Some(control) = this.upgrade() {
                control.settle_left_tickets().await;
            }
            loop {
                let Some(control) = this.upgrade() else {
                    return;
                };
                let wait = control.start_waiting_tickets();
                let threads = control.threads.clone();
                drop(control);
                tokio::select! {
                    () = threads.poked.notified() => {}
                    () = tokio::time::sleep(wait) => {}
                }
            }
        });
    }

    /// Gives free workers the tickets that may start, and says when to look again.
    fn start_waiting_tickets(self: &Arc<Self>) -> Duration {
        let account = self.threads_account();
        let Ok(store) = self.threads.store() else {
            return LOOK_AGAIN;
        };
        while let Ok(permit) = self.threads.workers.clone().try_acquire_owned() {
            match store.take_next(&account) {
                Ok(Some(ticket)) => self.give_to_worker(ticket, permit),
                Ok(None) => break,
                Err(why) => {
                    tracing::warn!(%why, "the queue couldn't be read");
                    break;
                }
            }
        }
        match store.next_due(&account) {
            Ok(Some(due)) => {
                let wait = u64::try_from((due - now_ms()).max(50)).unwrap_or(50);
                Duration::from_millis(wait).min(LOOK_AGAIN)
            }
            _ => LOOK_AGAIN,
        }
    }

    fn give_to_worker(self: &Arc<Self>, ticket: Ticket, permit: OwnedSemaphorePermit) {
        let this = self.clone();
        self.runtime.spawn(async move {
            let id = ticket.id.clone();
            let worker = {
                let this = this.clone();
                this.runtime
                    .clone()
                    .spawn(async move { this.work_on(ticket, permit).await })
            };
            if worker.await.is_err() {
                tracing::warn!(ticket = %id, "a worker crashed, and another one takes over its ticket");
                this.take_over(&id).await;
            }
            lock(&this.threads.working).remove(&id);
            this.threads.poke();
        });
    }

    async fn work_on(self: &Arc<Self>, mut ticket: Ticket, permit: OwnedSemaphorePermit) {
        self.tell_ticket(&ticket);
        match self.start_ticket(&mut ticket).await {
            Ok(started) => {
                let run = started.prepared.run.clone();
                let after_limit = started.prepared.after_limit.clone();
                self.follow(Following::new(
                    self,
                    ticket,
                    started.transcript,
                    started.hears,
                    Some(permit),
                    run,
                    after_limit,
                ))
                .await;
            }
            Err(no) => self.not_started(ticket, no).await,
        }
    }

    async fn not_started(self: &Arc<Self>, mut ticket: Ticket, no: NoStart) {
        let Ok(store) = self.threads.store() else {
            return;
        };
        self.give_back_run(&ticket.id);
        match no {
            NoStart::Later {
                why,
                held,
                after_ms,
            } => {
                let saved = store
                    .wait_again(&ticket.id, &why, held, now_ms() + after_ms)
                    .and_then(|()| store.unsave_turn(&ticket));
                if let Err(error) = saved {
                    tracing::warn!(ticket = %ticket.id, %error, "a ticket couldn't be put back");
                }
                ticket.state = State::Waiting;
                ticket.why = why;
                held.clone_into(&mut ticket.held);
                self.tell_ticket(&ticket);
            }
            NoStart::Over { state, why } => {
                let mut transcript = Transcript::new(&ticket);
                transcript.end(state, &why);
                self.save(&mut ticket, &transcript, &why);
                self.tell_ticket(&ticket);
                self.ticket_over(&ticket, "").await;
            }
        }
    }

    /// Whether someone stopped the ticket while it was being started.
    fn was_stopped(&self, ticket: &Ticket) -> bool {
        lock(&self.threads.stopped).remove(&ticket.id)
    }

    async fn start_ticket(self: &Arc<Self>, ticket: &mut Ticket) -> Result<Started, NoStart> {
        let store = self.threads.store().map_err(NoStart::failed)?;
        wall::on_this_computer(self, ticket)?;
        if self.is_thread_busy(ticket) {
            return Err(NoStart::later(
                "This thread is working on something else.",
                TRY_AGAIN_MS,
            ));
        }
        let mut prepared = self.prepare(ticket).await?;
        if self.was_stopped(ticket) {
            return Err(NoStart::stopped());
        }
        let run = wall::ask(self, ticket, &prepared.run).await?;
        // What the agent that wrote this had read is behind it, also when that agent is gone by now.
        self.mcp_server
            .carry_sources(&run.mcp_token, &ticket.work.sources);
        ticket.folder = prepared.spec.folder.to_string_lossy().into_owned();
        ticket
            .setup
            .remember(&prepared, &crate::engine::run_env::usual_run_env());
        store.keep_setup(ticket).map_err(NoStart::failed)?;
        self.add_own_parts(&mut prepared, &run, ticket).await;
        // The owner's window on another computer can't see a turn that starts by itself here.
        if let Err(why) = self
            .wakes
            .go_on_with_messages(&ticket.thread, ticket.setup.elsewhere.is_some())
        {
            tracing::warn!(thread = %ticket.thread, %why, "how a chat goes on couldn't be kept");
        }

        // The agent's own session goes on, and it hears what it missed.
        let kept = store
            .session(&ticket.account, &ticket.thread, &ticket.engine)
            .map_err(NoStart::failed)?
            .filter(|kept| kept.folder == ticket.folder && !prepared.fresh);
        if prepared.fresh {
            store.forget_session(ticket).map_err(NoStart::failed)?;
        }
        let copied = prepared.resume.is_some();
        // The program that is open here already goes on in its own session.
        let as_copy = match &kept {
            Some(kept) if !copied && !self.threads.runner.can_reuse(ticket, &prepared) => {
                let last_here = store.last_here(ticket).unwrap_or(0);
                let (ticket, kept) = (ticket.clone(), kept.clone());
                tokio::task::spawn_blocking(move || {
                    replay::is_open_elsewhere(&ticket, &kept, last_here)
                })
                .await
                .unwrap_or(false)
            }
            _ => false,
        };
        prepared.spec.resume = prepared.resume.clone().or_else(|| {
            kept.as_ref().map(|kept| NativeSession {
                session_id: kept.session_id.clone(),
                fork: as_copy,
                ..NativeSession::default()
            })
        });
        let is_new = prepared.spec.resume.is_none();
        let seen_at = match &kept {
            // A copy or a session that was set back holds all the turns that are left.
            _ if copied => i64::MAX,
            Some(kept) => kept.seen_at,
            None if prepared.fresh => i64::MAX,
            None => 0,
        };
        let turns = store
            .turns_after(ticket, seen_at)
            .map_err(NoStart::failed)?;
        // A command of the agent's own has to come first in its message, so what was missed waits for the next one.
        let is_command = prepared.text.trim_start().starts_with('/');
        let text = if is_command {
            prepared.text.clone()
        } else {
            let mut text = String::new();
            if is_new && !prepared.first.is_empty() {
                text.push_str(&prepared.first);
                text.push_str("\n\n");
            }
            if is_new && turns.is_empty() && !prepared.fresh {
                text.push_str(&prepared.history);
            }
            text.push_str(&switching::missed(&turns));
            text.push_str(&switching::signed(ticket, &prepared.text));
            text
        };
        let has_all = !is_command || turns.is_empty();

        ticket.started_at = Some(now_ms());
        let mut transcript = Transcript::new(ticket);
        let mut switched = None;
        if let Some(from) = self
            .threads
            .store()
            .ok()
            .and_then(|store| store.last_engine(ticket).ok().flatten())
            .filter(|from| *from != ticket.engine)
        {
            let item = switching::switch_item(ticket, &from);
            transcript.note(&item);
            switched = Some(item);
        }
        // Saved before it is sent, so after a crash it is known that it may have arrived.
        ticket.state = State::Sending;
        store
            .save_turn(ticket, State::Sending, "", &transcript.document())
            .map_err(NoStart::failed)?;
        if self.was_stopped(ticket) {
            return Err(NoStart::stopped());
        }
        let hears = self
            .threads
            .runner
            .open(ticket, &mut prepared)
            .await
            .map_err(not_sent)?;
        self.threads
            .runner
            .send(ticket, text, &prepared)
            .await
            .map_err(not_sent)?;
        for told in std::mem::take(&mut prepared.meanwhile) {
            told.is_told();
        }
        if has_all {
            let _ = store.has_seen(ticket);
            lock(&self.threads.unseen).remove(&ticket.id);
        } else {
            lock(&self.threads.unseen).insert(ticket.id.clone());
        }
        lock(&self.threads.on_pages).remove(&ticket.id);
        transcript.began();
        self.save(ticket, &transcript, "");
        self.tell_ticket(ticket);
        if let Some(item) = switched {
            self.show_item(ticket, item);
        }
        if let Some(asker) = ticket.written_by.agent.as_ref() {
            if ticket.started_by == "ticket" {
                self.show_in_asker(ticket, asker, "");
            }
        }
        // The stop came while the message was on its way.
        if self.was_stopped(ticket) {
            self.threads
                .runner
                .stop(&ticket.session_key(), ticket.owner(), false)
                .await;
        }
        Ok(Started {
            prepared,
            transcript,
            hears,
        })
    }

    /// Shows a step of Misty's own in every window.
    fn show_item(&self, ticket: &Ticket, item: Item) {
        let output = serde_json::to_string(&EngineOutput::ItemUpserted(Box::new(item)));
        self.tell_threads(json!({
            "type": "output",
            "ticket": ticket.id,
            "thread": ticket.thread,
            "seq": 0,
            "output": output.unwrap_or_default(),
        }));
    }

    /// Whether something that isn't a ticket works in this thread, such as a message from the phone.
    fn is_thread_busy(&self, ticket: &Ticket) -> bool {
        self.turn_is_open(&ticket.thread)
    }

    /// Makes the start. An agent that another one started has no request of its own, and starts with what that one gave it.
    async fn prepare(self: &Arc<Self>, ticket: &Ticket) -> Result<Prepared, NoStart> {
        #[cfg(test)]
        let binary = lock(&self.binary_override).clone();
        #[cfg(not(test))]
        let binary = None;
        let (stop, stopped) = oneshot::channel();
        lock(&self.threads.preparing).insert(ticket.id.clone(), stop);
        let making = async {
            if let Some(from) = &ticket.setup.elsewhere {
                self.prepare_from_elsewhere(ticket, from, binary).await
            } else if ticket.setup.request.is_object() && binary.is_none() {
                let page = lock(&self.threads.on_pages)
                    .get(&ticket.id)
                    .cloned()
                    .unwrap_or_default();
                self.make_start(ticket, &page)
                    .await
                    .map_err(NoStart::failed)
            } else {
                native::prepare(ticket, binary).map_err(NoStart::failed)
            }
        };
        let made = tokio::select! {
            made = making => made,
            Ok(()) = stopped => Err(NoStart::stopped()),
        };
        lock(&self.threads.preparing).remove(&ticket.id);
        if made.is_err() {
            self.was_stopped(ticket);
        }
        made
    }

    /// Misty's own label, tools and files, for this session only.
    async fn add_own_parts(&self, prepared: &mut Prepared, run: &TrackedRun, ticket: &Ticket) {
        native::add_label(&mut prepared.spec, ticket.is_buddys());
        // Misty's tools are the owner's, and nobody is signed in on a server that is reached over SSH.
        if ticket.account.is_empty() {
            return;
        }
        let has_command = self.runs.has_command() && native::uses_command(&prepared.spec, ticket);
        if has_command {
            let shell_file = self.runs.shell_file();
            native::add_command(&mut prepared.spec, &run.mcp_token, shell_file);
        } else if let Ok(port) = self.mcp_proxy.port(USUAL_PORT).await {
            // The programs on the Agent Client Protocol have no search over tools of their own.
            let tools = if matches!(prepared.spec.engine, crate::engine::EngineKind::Acp(_)) {
                HostMcpServer::mcp_config_for_bot(port, &run.mcp_token)
            } else {
                HostMcpServer::mcp_config_for(port, &run.mcp_token)
            };
            native::add_tools(&mut prepared.spec, tools);
        }
        let mut read = prepared.read.clone();
        crate::host::memory::memory_brief::mark(&prepared.run.memory, &mut read);
        self.mcp_server.carry_sources(
            &run.mcp_token,
            &crate::host::runs::wakes::WakeSources::from_taint(&read),
        );
        for told in &prepared.meanwhile {
            self.mcp_server.carry_sources(&run.mcp_token, &told.sources);
        }
    }

    /// Saves the turn and the state it says the ticket is in.
    fn save(&self, ticket: &mut Ticket, transcript: &Transcript, why: &str) {
        let state = transcript.state();
        ticket.state = state;
        why.clone_into(&mut ticket.why);
        let saved = self
            .threads
            .store()
            .and_then(|store| store.save_turn(ticket, state, why, &transcript.document()));
        if let Err(error) = saved {
            tracing::warn!(ticket = %ticket.id, %error, "a turn couldn't be saved, and is saved again soon");
        }
    }

    async fn follow(self: &Arc<Self>, mut following: Following) {
        let mut closed = false;
        loop {
            let left = SAVE_EVERY.saturating_sub(following.saved.elapsed());
            tokio::select! {
                heard = following.hears.recv() => match heard {
                    Some(Heard::Closed) => {
                        closed = true;
                        break;
                    }
                    None => break,
                    Some(heard) => self.hear(&mut following, heard).await,
                },
                Some(tell) = following.told.recv() => match tell {
                    Tell::Now(answer) => {
                        let _ = answer.send(TurnNow {
                            said: following.transcript.said(),
                            seq: following.heard,
                        });
                    }
                    Tell::Show(item) => {
                        following.transcript.note(&item);
                        following.dirty = true;
                        self.show_item(&following.ticket, *item);
                    }
                },
                () = tokio::time::sleep(left), if following.dirty => following.save(self),
            }
        }
        if !following.over {
            following.transcript.end(
                State::Failed,
                "The agent's program closed before it was done.",
            );
            self.end_turn(&mut following).await;
        } else if closed && following.transcript.cut_off_steps() {
            following.save(self);
            self.tell_step_ended(&following.ticket);
        }
        // Without `closed`, the program goes on with the thread's next ticket.
        self.tell_threads(json!({
            "type": "closed", "ticket": following.ticket.id, "closed": closed,
        }));
    }

    async fn hear(self: &Arc<Self>, following: &mut Following, heard: Heard) {
        match heard {
            Heard::Output { seq, output, raw } => {
                self.hear_output(following, seq, &output, raw).await
            }
            Heard::Gate { ask, gate } => {
                let has_app = !following.ticket.setup.request.is_null()
                    && self.tell_threads(json!({
                        "type": "gate",
                        "ticket": following.ticket.id,
                        "ask": ask,
                        "gate": gate,
                    }));
                // Nobody can say yes for the person, so with no app open the agent asks and waits.
                if !has_app {
                    self.threads
                        .runner
                        .verdict(&following.key, ask, r#"{"verdict":"ask"}"#);
                }
            }
            Heard::Granted(grant) => {
                self.tell_threads(json!({
                    "type": "granted", "ticket": following.ticket.id, "grant": grant,
                }));
            }
            Heard::Frame(frame) => {
                self.tell_threads(json!({
                    "type": "frame", "ticket": following.ticket.id, "frame": frame,
                }));
            }
            Heard::Closed => {}
        }
    }

    async fn hear_output(
        self: &Arc<Self>,
        following: &mut Following,
        seq: u64,
        output: &EngineOutput,
        raw: String,
    ) {
        following.notice_turn(output);
        match output {
            EngineOutput::SessionUpdated(record) => {
                if let Some(session) = record.native_session_id.as_deref() {
                    self.keep_session(&following.ticket, session);
                }
            }
            EngineOutput::BackgroundWork { pending } => {
                following.pending = *pending;
                self.keep_open(following);
            }
            EngineOutput::UsageUpdated(usage) => {
                following.cost_usd = usage.cost_usd.unwrap_or(following.cost_usd);
            }
            _ => {}
        }
        if !following.ours {
            if let EngineOutput::ItemUpserted(item) = output {
                self.end_earlier_step(&following.ticket, item);
            }
            return;
        }
        // Work in the background woke the agent up, after its turn had ended.
        if following.over
            && matches!(output, EngineOutput::TurnUpdated(record) if !record.status.is_terminal())
        {
            following.over = false;
            following.began = Instant::now();
            if let Err(no) = wall::ask(self, &following.ticket, &following.run).await {
                tracing::info!(ticket = %following.ticket.id, ?no, "an agent that went on may not go on");
                self.threads
                    .runner
                    .stop(&following.key, following.ticket.owner(), false)
                    .await;
            }
        }
        let before = following.transcript.state();
        let matters = following.transcript.hear(seq, output, raw.clone());
        following.heard = seq;
        following.dirty = true;
        self.tell_threads(json!({
            "type": "output",
            "ticket": following.ticket.id,
            "thread": following.ticket.thread,
            "seq": seq,
            "output": raw,
        }));
        let state = following.transcript.state();
        if state.is_over() && !following.over {
            let broken = match output {
                EngineOutput::Terminal(end) => {
                    end.disposition == Disposition::Broken
                        || matches!(end.outcome, TerminalOutcome::Failed { .. })
                }
                _ => false,
            };
            self.end_turn(following).await;
            if let EngineOutput::Terminal(end) = output {
                if let TerminalOutcome::Failed { failure } = &end.outcome {
                    if failure.class == FailureClass::UsageLimit {
                        self.go_on_after_limit(following, failure.reset_at_ms);
                    }
                }
            }
            if broken {
                self.threads.runner.close(&following.key).await;
            }
            return;
        }
        if matters {
            following.save(self);
            if following.over {
                self.tell_step_ended(&following.ticket);
            }
        }
        if state != before {
            // While it waits for the person its worker does something else.
            match state {
                State::NeedsYou => {
                    following.permit = None;
                    self.threads.poke();
                }
                State::Running if following.permit.is_none() => {
                    following.permit = self.threads.workers.clone().try_acquire_owned().ok();
                }
                _ => {}
            }
            self.tell_ticket(&following.ticket);
        }
    }

    /// A helper or command that went on after an earlier turn is over. Its end belongs to that turn.
    fn end_earlier_step(&self, now: &Ticket, item: &Item) {
        if !item.status.is_terminal()
            || !(can_outlive(&item.body) || item.parent_id.is_some())
            || now.id.starts_with("buddy-")
        {
            return;
        }
        let id = item.turn_id.as_str().split('+').next().unwrap_or_default();
        let Ok(store) = self.threads.store() else {
            return;
        };
        let earlier = store.get(id).ok().flatten().filter(|ticket| {
            ticket.state.is_over() && ticket.account == now.account && ticket.thread == now.thread
        });
        let Some(ticket) = earlier else {
            return;
        };
        let changed = store
            .document(&ticket)
            .ok()
            .flatten()
            .and_then(|document| with_ended_step(&document, item));
        let Some(document) = changed else {
            return;
        };
        if let Err(why) = store.change_document(&ticket, &document) {
            tracing::warn!(ticket = %ticket.id, %why, "the end of a step couldn't be saved");
            return;
        }
        self.tell_step_ended(&ticket);
    }

    /// A turn that is over says something new, so the windows read it again.
    fn tell_step_ended(&self, ticket: &Ticket) {
        self.tell_threads(json!({
            "type": "step_ended", "ticket": ticket.id, "thread": ticket.thread,
        }));
    }

    fn keep_session(&self, ticket: &Ticket, session: &str) {
        let Ok(store) = self.threads.store() else {
            return;
        };
        let kept = store.keep_session(ticket, session).and_then(|()| {
            if lock(&self.threads.unseen).contains(&ticket.id) {
                Ok(())
            } else {
                store.has_seen(ticket)
            }
        });
        if let Err(why) = kept {
            tracing::warn!(ticket = %ticket.id, %why, "an agent's session couldn't be kept");
        }
    }

    /// The program stays open while something still goes on in it, or while its plan waits for an answer.
    fn keep_open(&self, following: &Following) {
        let waits = following.transcript.has_waiting_plan();
        self.threads
            .runner
            .keep(&following.key, following.pending > 0 || waits);
    }

    async fn end_turn(self: &Arc<Self>, following: &mut Following) {
        following.over = true;
        following.save(self);
        following.permit = None;
        self.keep_open(following);
        self.threads.runner.close_when_idle(&following.key);
        lock(&self.threads.unseen).remove(&following.ticket.id);
        if lock(&self.threads.unresponsive).remove(&following.ticket.id) {
            self.tell_threads(json!({
                "type": "unresponsive", "ticket": following.ticket.id, "waiting": false,
            }));
        }
        // The person sees the end at once. What comes next can wait for the server.
        let ticket = following.ticket.clone();
        self.tell_ticket(&ticket);
        let state = following.transcript.state();
        #[allow(
            clippy::cast_possible_truncation,
            reason = "a turn costs a few dollars at most"
        )]
        let used = (
            i64::try_from(following.began.elapsed().as_secs()).unwrap_or(i64::MAX),
            (following.cost_usd * 100.0).round() as i64,
        );
        self.finish_agent_run(&following.ticket.id, state.of_run(), used)
            .await;
        if self.clients.apps() == 0 {
            if let Some(journal) = self.runs.journal().get(&following.ticket.id) {
                self.runs
                    .notices()
                    .turn_ended(&journal.meta(), state == State::Failed, false);
            }
        }
        self.ticket_over(&ticket, following.transcript.reply())
            .await;
        self.threads.poke();
    }

    fn go_on_after_limit(self: &Arc<Self>, following: &Following, at_ms: Option<i64>) {
        let (Some(after), Some(at_ms)) = (following.after_limit.as_ref(), at_ms) else {
            return;
        };
        if at_ms - now_ms() > after.longest_wait_ms {
            return;
        }
        let ticket = &following.ticket;
        let mut next = ticket.clone();
        next.id = format!("{}-resumed", ticket.id);
        next.started_by = "limit_reset".to_owned();
        next.parent.clone_from(&ticket.parent);
        next.work = super::ticket::Work {
            shown: if after.text.is_empty() {
                RESUME_AFTER_LIMIT_PROMPT.to_owned()
            } else {
                after.text.clone()
            },
            by_itself: true,
            ..super::ticket::Work::default()
        };
        next.work.text.clone_from(&next.work.shown);
        next.not_before = at_ms;
        next.setup.request = super::again(&ticket.setup.request, &next.work.text);
        match self.add_ticket(next, &[], true) {
            Ok(_) => {
                self.tell_threads(json!({
                    "type": "limit",
                    "ticket": ticket.id,
                    "next": format!("{}-resumed", ticket.id),
                    "resetAtMs": at_ms,
                }));
            }
            Err(why) => tracing::warn!(%why, "a turn can't go on after the usage limit"),
        }
    }

    /// Another worker goes on with the ticket of one that crashed. The agent's program is still running, so nothing
    /// starts twice: everything it said is read again from the first word.
    async fn take_over(self: &Arc<Self>, id: &str) {
        let Ok(store) = self.threads.store() else {
            return;
        };
        let Ok(Some(ticket)) = store.get(id) else {
            return;
        };
        match ticket.state {
            State::Checking => {
                self.not_started(ticket, NoStart::later("", TRY_AGAIN_MS))
                    .await;
            }
            State::Sending | State::Running | State::NeedsYou => {
                match self.threads.runner.listen_again(&ticket, "") {
                    Some(hears) => {
                        let transcript = Transcript::new(&ticket);
                        let (run, after) =
                            (ticket.setup.run.clone(), ticket.setup.after_limit.clone());
                        let permit = self.threads.workers.clone().try_acquire_owned().ok();
                        self.follow(Following::new(
                            self, ticket, transcript, hears, permit, run, after,
                        ))
                        .await;
                    }
                    None => self.settle_left(ticket).await,
                }
            }
            _ => {}
        }
    }

    /// Finds out what became of the tickets this program was working on when it last ended.
    pub(super) async fn settle_left_tickets(self: &Arc<Self>) {
        let Ok(store) = self.threads.store() else {
            return;
        };
        if let Err(why) = store.cut_off_steps() {
            tracing::warn!(%why, "what went on in the background couldn't be ended");
        }
        let _ = store.tidy_up();
        // No agent runs yet, so nobody reads these anymore.
        let _ = tokio::task::spawn_blocking(crate::starts::reader::sweep_staging_dirs).await;
        match store.left_open() {
            Ok(left) => {
                for ticket in left {
                    self.settle_left(ticket).await;
                }
            }
            Err(why) => tracing::warn!(%why, "the tickets of the last start couldn't be read"),
        }
    }

    async fn settle_left(self: &Arc<Self>, mut ticket: Ticket) {
        let Ok(store) = self.threads.store() else {
            return;
        };
        let session = store
            .session(&ticket.account, &ticket.thread, &ticket.engine)
            .ok()
            .flatten();
        let looked = {
            let ticket = ticket.clone();
            tokio::task::spawn_blocking(move || replay::look(&ticket, session.as_ref()))
                .await
                .unwrap_or(replay::Found::CantTell)
        };
        let found = match &looked {
            replay::Found::NotThere => "not there",
            replay::Found::Ended(_) => "ended",
            replay::Found::Began => "began",
            replay::Found::CantTell => "can't tell",
        };
        tracing::info!(ticket = %ticket.id, found, "a ticket was left open");
        match looked {
            replay::Found::NotThere if ticket.state == State::Sending => {
                self.not_started(ticket, NoStart::later("", 0)).await;
            }
            replay::Found::Ended(reply) => {
                let mut transcript = Transcript::new(&ticket);
                transcript.began();
                transcript.restore(&reply);
                transcript.end(State::Done, "");
                self.save(&mut ticket, &transcript, "");
                self.tell_ticket(&ticket);
                self.ticket_over(&ticket, &reply).await;
            }
            _ => {
                let mut transcript = store
                    .document(&ticket)
                    .ok()
                    .flatten()
                    .and_then(|document| Transcript::read(&ticket, &document))
                    .unwrap_or_else(|| Transcript::new(&ticket));
                transcript.end(State::Unknown, CRASHED);
                self.save(&mut ticket, &transcript, CRASHED);
                self.tell_ticket(&ticket);
                self.ticket_over(&ticket, "").await;
            }
        }
    }
}

fn not_sent(why: NotSent) -> NoStart {
    match why {
        NotSent::Busy => NoStart::later("This agent is still busy.", TRY_AGAIN_MS),
        NotSent::Failed(why) => NoStart::failed(why),
    }
}

impl Following {
    fn new(
        control: &RemoteControl,
        ticket: Ticket,
        transcript: Transcript,
        hears: mpsc::UnboundedReceiver<Heard>,
        permit: Option<OwnedSemaphorePermit>,
        run: AgentRun,
        after_limit: Option<super::ticket::AfterLimit>,
    ) -> Self {
        let (tells, told) = mpsc::unbounded_channel();
        lock(&control.threads.working).insert(ticket.id.clone(), tells);
        Self {
            key: ticket.session_key(),
            ticket,
            transcript,
            hears,
            told,
            permit,
            run,
            began: Instant::now(),
            heard: 0,
            dirty: false,
            saved: Instant::now(),
            ours: false,
            over: false,
            pending: 0,
            cost_usd: 0.0,
            after_limit,
        }
    }

    fn save(&mut self, control: &RemoteControl) {
        let why = std::mem::take(&mut self.ticket.why);
        control.save(&mut self.ticket, &self.transcript, &why);
        self.dirty = false;
        self.saved = Instant::now();
    }

    /// One program does all the turns of its thread, so its outputs say which one they belong to. A turn that goes on
    /// after its end has the same name with a number behind it.
    fn notice_turn(&mut self, output: &EngineOutput) {
        let of = |turn: &TurnId| {
            turn.as_str()
                .strip_prefix(self.ticket.id.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('+'))
        };
        let named = match output {
            EngineOutput::TurnUpdated(record) => Some(of(&record.turn_id)),
            EngineOutput::ItemUpserted(item) => Some(of(&item.turn_id)),
            EngineOutput::Terminal(end) => Some(of(&end.turn_id)),
            _ => None,
        };
        self.ours = named.unwrap_or(self.ours);
    }
}
