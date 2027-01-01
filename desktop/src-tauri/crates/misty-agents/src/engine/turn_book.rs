//! What every agent's turn keeps in the same way: its record, its steps, and the cards that wait for a person. An
//! agent adds what only it needs as `own`.

use crate::engine::approvals::{may_steer_or_stop, ApprovalAnswer};
use crate::engine::harness::{
    is_agent_command, PlanDecision, RequestAnswer, SteerError, TurnInput,
};
use crate::engine::ids::{derive_request_id, ItemId, NativeRef, RequestId, ThreadId, TurnId};
use crate::engine::item_store::ItemStore;
use crate::engine::items::{
    Attachment, InputIntent, Item, ItemBody, ItemStatus, NoticeLevel, PlanReviewState,
};
use crate::engine::output::{
    Disposition, EngineOutput, Failure, Retry, TerminalOutcome, TurnRecord, TurnStatus,
    TurnTerminal,
};

const MOST_WARNINGS: usize = 5;

/// How a person stopped the turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Only until the agent has read what the person adds.
    Steer,
    Interrupt,
    Cancel,
    Force,
}

pub struct OpenTurn<T> {
    pub record: TurnRecord,
    pub store: ItemStore,
    pub stop: Option<Stop>,
    /// The row that tells the agent is trying again.
    pub retry: Option<ItemId>,
    pub own: T,
}

pub struct TurnBook<T> {
    pub thread: ThreadId,
    pub turn: Option<OpenTurn<T>>,
    /// The last turn a person began, and who that was.
    pub last: Option<(TurnId, Option<String>)>,
    /// How many parts the agent added to it by itself.
    more: u32,
    /// Shown in the next turn, because none was open.
    warnings: Vec<String>,
    requests: u32,
}

impl<T> OpenTurn<T> {
    pub fn new(thread: &ThreadId, id: TurnId, sender: Option<String>, own: T, now: i64) -> Self {
        let mut record = TurnRecord::new(thread.clone(), id.clone(), sender);
        record.status = TurnStatus::Running;
        record.started_at_ms = Some(now);
        Self {
            record,
            store: ItemStore::new(thread.clone(), id),
            stop: None,
            retry: None,
            own,
        }
    }

    pub fn told(&self) -> EngineOutput {
        EngineOutput::TurnUpdated(self.record.clone())
    }

    /// Adds a step that is over as soon as it is there. One the agent named before stays as it is.
    pub fn add(
        &mut self,
        body: ItemBody,
        native: Option<NativeRef>,
        now: i64,
    ) -> (ItemId, Vec<EngineOutput>) {
        let (id, begun) = self.store.begin(body, native, None, now);
        let Some(begun) = begun else {
            return (id, Vec::new());
        };
        let over = self.store.complete(&id, ItemStatus::Completed, now);
        (id, [begun].into_iter().chain(over).collect())
    }

    pub fn message(
        &mut self,
        text: &str,
        attachments: &[Attachment],
        intent: InputIntent,
        sender: Option<String>,
        native: Option<NativeRef>,
        now: i64,
    ) -> (ItemId, Vec<EngineOutput>) {
        let body = ItemBody::UserMessage {
            text: text.to_owned(),
            attachments: attachments.to_vec(),
            intent,
            sender,
        };
        self.add(body, native, now)
    }

    pub fn notice(&mut self, level: NoticeLevel, message: &str, now: i64) -> Vec<EngineOutput> {
        let message = message.to_owned();
        self.add(ItemBody::Notice { level, message }, None, now).1
    }

    /// Puts up a card and waits for the person.
    pub fn ask(
        &mut self,
        request: &RequestId,
        body: ItemBody,
        native: NativeRef,
        parent: Option<ItemId>,
        now: i64,
    ) -> (ItemId, Vec<EngineOutput>) {
        let (id, begun) = self.store.begin(body, Some(native), parent, now);
        let mut out: Vec<EngineOutput> = begun.into_iter().collect();
        // A plan starts as a step like any other.
        if self
            .store
            .get(&id)
            .is_some_and(|item| item.status != ItemStatus::Waiting)
        {
            out.extend(self.wait(&id, now));
        }
        out.push(self.waiting(request));
        (id, out)
    }

    fn wait(&mut self, id: &ItemId, now: i64) -> Option<EngineOutput> {
        self.store
            .update(id, now, |item| item.status = ItemStatus::Waiting)
    }

    pub fn waiting(&mut self, request: &RequestId) -> EngineOutput {
        self.record.status = TurnStatus::Waiting;
        self.record.waiting_on = Some(request.clone());
        self.told()
    }

    /// What a stop makes of the turn.
    pub fn stopped(&self) -> Option<TerminalOutcome> {
        match self.stop? {
            Stop::Steer => None,
            Stop::Cancel => Some(TerminalOutcome::Cancelled),
            Stop::Interrupt | Stop::Force => Some(TerminalOutcome::Interrupted),
        }
    }

    /// Closes the record. The steps have to be settled before.
    pub fn close(
        &mut self,
        outcome: TerminalOutcome,
        disposition: Disposition,
        prompt_dropped: bool,
        now: i64,
    ) -> [EngineOutput; 2] {
        self.record.status = outcome.turn_status();
        self.record.ended_at_ms = Some(now);
        self.record.waiting_on = None;
        let over = TurnTerminal {
            thread_id: self.record.thread_id.clone(),
            turn_id: self.record.turn_id.clone(),
            outcome,
            disposition,
            prompt_dropped,
        };
        [self.told(), EngineOutput::Terminal(over)]
    }
}

impl<T> TurnBook<T> {
    pub fn new(thread: ThreadId) -> Self {
        Self {
            thread,
            turn: None,
            last: None,
            more: 0,
            warnings: Vec::new(),
            requests: 0,
        }
    }

    /// Opens the turn a person asked for, with their message. `native` is the agent's own name for it.
    pub fn begin(
        &mut self,
        input: &TurnInput,
        native: Option<String>,
        own: T,
        now: i64,
    ) -> Vec<EngineOutput> {
        let sender = Some(input.sender.clone());
        let mut turn = OpenTurn::new(&self.thread, input.turn.clone(), sender.clone(), own, now);
        turn.record.native.turn_id = native;
        let mut out = vec![turn.told()];
        let (text, files) = (&input.text, &input.attachments);
        out.extend(
            turn.message(text, files, input.intent, sender.clone(), None, now)
                .1,
        );
        for warning in self.warnings.drain(..) {
            out.extend(turn.notice(NoticeLevel::Warning, &warning, now));
        }
        self.turn = Some(turn);
        self.last = Some((input.turn.clone(), sender));
        self.more = 0;
        out
    }

    /// Opens another part of the last turn, for what the agent does by itself. `None` when there was none.
    pub fn go_on(&mut self, own: T, now: i64) -> Option<&mut OpenTurn<T>> {
        let (last, sender) = self.last.clone()?;
        self.more += 1;
        let id = TurnId(format!("{last}+{}", self.more));
        Some(
            self.turn
                .insert(OpenTurn::new(&self.thread, id, sender, own, now)),
        )
    }

    pub fn turn_open(&self) -> Option<&TurnId> {
        self.turn.as_ref().map(|turn| &turn.record.turn_id)
    }

    /// The open turn, or else the last one.
    pub fn latest(&self) -> Option<&TurnId> {
        self.turn_open()
            .or_else(|| self.last.as_ref().map(|last| &last.0))
    }

    pub fn turn_sender(&self) -> Option<&str> {
        self.turn.as_ref()?.record.sender.as_deref()
    }

    /// Whether the person may add `text` to `turn` while it runs.
    pub fn may_steer(&self, turn: &TurnId, text: &str, by: &str) -> Result<(), SteerError> {
        if self.turn_open() != Some(turn) {
            return Err(SteerError::NotActive);
        }
        let declined = if !may_steer_or_stop(self.turn_sender().unwrap_or(""), by) {
            "Only the person who sent this turn can steer it."
        } else if is_agent_command(text) {
            "A command needs a turn of its own."
        } else {
            return Ok(());
        };
        Err(SteerError::Declined(declined.to_owned()))
    }

    pub fn set_stop(&mut self, stop: Stop) {
        if let Some(turn) = self.turn.as_mut() {
            if turn.stop != Some(Stop::Force) {
                turn.stop = Some(stop);
            }
        }
    }

    pub fn notice(&mut self, level: NoticeLevel, message: &str, now: i64) -> Vec<EngineOutput> {
        match self.turn.as_mut() {
            Some(turn) => turn.notice(level, message, now),
            None => Vec::new(),
        }
    }

    /// Shows a warning in the open turn, or in the next one.
    pub fn warn(&mut self, warning: String, now: i64) -> Vec<EngineOutput> {
        if self.turn.is_some() {
            return self.notice(NoticeLevel::Warning, &warning, now);
        }
        if self.warnings.len() < MOST_WARNINGS && !self.warnings.contains(&warning) {
            self.warnings.push(warning);
        }
        Vec::new()
    }

    /// Shows that the agent didn't stop when it was asked to.
    pub fn interrupt_unanswered(&mut self, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let body = ItemBody::InterruptRequest {
            by_user: turn.record.sender.clone().unwrap_or_default(),
            unresponsive_at_ms: Some(now),
        };
        let (id, begun) = turn.store.begin(body, None, None, now);
        begun.into_iter().chain(turn.wait(&id, now)).collect()
    }

    /// One row for all tries in a row, open until the agent goes on.
    pub fn retrying(&mut self, failure: Failure, retry: Retry, now: i64) -> Option<EngineOutput> {
        let turn = self.turn.as_mut()?;
        let body = ItemBody::Error {
            failure,
            retry: Some(retry),
        };
        if let Some(id) = &turn.retry {
            return turn.store.update(id, now, |item| item.body = body);
        }
        let (id, begun) = turn.store.begin(body, None, None, now);
        turn.retry = Some(id);
        begun
    }

    pub fn end_retry(&mut self, now: i64) -> Option<EngineOutput> {
        let turn = self.turn.as_mut()?;
        let id = turn.retry.take()?;
        turn.store.complete(&id, ItemStatus::Completed, now)
    }

    /// A new request in the open turn. `native` is the agent's own name for it.
    pub fn next_request(&mut self, native: &str) -> Option<(RequestId, &mut OpenTurn<T>)> {
        let turn = self.turn.as_mut()?;
        self.requests += 1;
        let id = derive_request_id(&turn.record.turn_id, Some(native), self.requests);
        Some((id, turn))
    }

    /// One card is over. The turn goes on, or waits for another `open` one.
    pub fn resumed(&mut self, open: Option<RequestId>) -> Option<EngineOutput> {
        let turn = self.turn.as_mut()?;
        if turn.record.status != TurnStatus::Waiting {
            return None;
        }
        if open.is_none() {
            turn.record.status = TurnStatus::Running;
        }
        turn.record.waiting_on = open;
        Some(turn.told())
    }

    /// Writes what the person answered on a card of the open turn.
    pub fn answered(
        &mut self,
        card: &ItemId,
        answer: &RequestAnswer,
        by: &str,
        now: i64,
    ) -> Option<EngineOutput> {
        let turn = self.turn.as_mut()?;
        turn.store
            .update(card, now, |item| write_answer(item, answer, by, now))
    }
}

/// Writes what a person answered on its card, and closes the card.
pub fn write_answer(item: &mut Item, given: &RequestAnswer, by: &str, now: i64) {
    let by = by.to_owned();
    match (&mut item.body, given) {
        (ItemBody::ApprovalRequest { answer, .. }, RequestAnswer::Approval(decision)) => {
            *answer = Some(ApprovalAnswer {
                decision: decision.clone(),
                by_user: by,
                at_ms: now,
            });
        }
        (
            ItemBody::InputRequest {
                answers, by_user, ..
            },
            RequestAnswer::Input(given),
        ) => {
            *answers = Some(given.clone());
            *by_user = Some(by);
        }
        (ItemBody::ProposedPlan { review, .. }, RequestAnswer::Plan(decision)) => {
            let by_user = Some(by);
            *review = match decision {
                PlanDecision::Approve => PlanReviewState::Approved { by_user },
                PlanDecision::KeepPlanning { note } => PlanReviewState::KeepPlanning {
                    note: note.clone(),
                    by_user,
                },
            };
        }
        // The person didn't want to answer.
        _ => return item.finish(ItemStatus::Cancelled, now),
    }
    item.finish(ItemStatus::Completed, now);
}
