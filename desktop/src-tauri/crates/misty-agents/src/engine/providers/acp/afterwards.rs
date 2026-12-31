//! What goes on once a prompt has its answer: helpers and commands in the background, and agents that go on talking by
//! themselves, which is told as another part of the same turn.

use super::*;

/// How long an agent that talks by itself must be quiet before it counts as done, once it said that a reply is over
/// and when it didn't.
const QUIET_AFTER_REPLY_MS: i64 = 3_000;
const QUIET_MS: i64 = 120_000;
/// How long the answer to a prompt may still come after the agent said it is done.
const IDLE_GRACE_MS: i64 = 1_500;
/// A command in the background that says nothing for this long is no longer waited for.
const SILENT_MS: i64 = 30 * 60_000;

/// The turn that ended last, which an agent can add to by itself.
pub(super) struct Last {
    turn: String,
    sender: Option<String>,
    more: u32,
    wakes: bool,
}

fn told_by_agent(kind: &str) -> bool {
    matches!(
        kind,
        "agent_message_chunk"
            | "agent_message"
            | "agent_thought_chunk"
            | "agent_thought"
            | "tool_call"
            | "tool_call_update"
            | "tool_call_content_chunk"
    )
}

impl State {
    /// How much goes on without a turn.
    pub fn background(&self) -> u32 {
        let timers = u32::try_from(self.timers.len()).unwrap_or(u32::MAX);
        self.outlived
            .pending()
            .saturating_add(timers)
            .saturating_add(u32::from(self.held))
    }

    pub(super) fn tell_background(&mut self) -> Option<EngineOutput> {
        // A timer of the running turn is part of that turn.
        if self.turn.is_some() && self.told_background == 0 {
            return None;
        }
        let pending = self.background();
        (pending != self.told_background).then(|| {
            self.told_background = pending;
            EngineOutput::BackgroundWork { pending }
        })
    }

    /// Whether the open turn is one the agent began by itself, so no prompt of Misty's will end it.
    pub fn woken(&self) -> bool {
        self.turn.as_ref().is_some_and(|turn| turn.woken)
    }

    /// Whether stopping the prompt would also stop work in the background.
    pub fn has_background_work(&self) -> bool {
        let working = self.helpers.iter().any(|(native, id)| {
            let open = self.turn.as_ref().and_then(|turn| turn.store.get(id));
            self.background.contains(native) && open.is_some_and(|item| !item.status.is_terminal())
        });
        working || self.background() > 0
    }

    pub(super) fn wakes(&self) -> bool {
        self.turn.is_none() && self.last.as_ref().is_some_and(|last| last.wakes)
    }

    /// The agent did something of its own. Opens another part of the last turn for it if none is open.
    pub(super) fn heard(&mut self, kind: &str, update: &Value, now: i64) -> Vec<EngineOutput> {
        let said = match kind {
            "tool_call" => !self.call_outlived(update),
            "agent_message_chunk" | "agent_message" | "agent_thought_chunk" | "agent_thought" => {
                !calls::message_text(&update["content"]).trim().is_empty()
            }
            _ => false,
        };
        let mut out = Vec::new();
        if said && self.wakes() {
            if self.flavor.wakes_after_commands() {
                out.extend(self.end_commands(ItemStatus::Completed, now));
            }
            out.extend(self.wake(now));
        }
        if told_by_agent(kind) {
            out.extend(self.retry_over(now));
        }
        if let Some(turn) = self.turn.as_mut() {
            turn.heard = now;
            if told_by_agent(kind) {
                turn.replying = true;
            } else if kind == "usage_update" {
                turn.replying = false;
            }
        }
        out
    }

    pub(super) fn wake(&mut self, now: i64) -> Vec<EngineOutput> {
        let Some(last) = self.last.as_mut() else {
            return Vec::new();
        };
        last.more += 1;
        let turn = TurnId::new(format!("{}+{}", last.turn, last.more));
        let mut record = TurnRecord::new(self.thread.clone(), turn.clone(), last.sender.clone());
        record.status = TurnStatus::Running;
        record.started_at_ms = Some(now);
        let store = ItemStore::new(self.thread.clone(), turn);
        self.turn = Some(Turn {
            woken: true,
            heard: now,
            ..Turn::new(record.clone(), store, self.cost_so_far())
        });
        vec![EngineOutput::TurnUpdated(record)]
    }

    pub(super) fn retrying(
        &mut self,
        failure: Failure,
        retry: Retry,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let body = ItemBody::Error {
            failure,
            retry: Some(retry),
        };
        if let Some(id) = &turn.retry {
            return turn
                .store
                .update(id, now, |item| item.body = body)
                .into_iter()
                .collect();
        }
        let mut out = Self::close_text(turn, now);
        let (id, upsert) = turn.store.begin(body, None, None, now);
        out.extend(upsert);
        out.extend(
            turn.store
                .update(&id, now, |item| item.status = ItemStatus::Running),
        );
        turn.retry = Some(id);
        out
    }

    pub(super) fn retry_over(&mut self, now: i64) -> Option<EngineOutput> {
        let turn = self.turn.as_mut()?;
        let id = turn.retry.take()?;
        turn.store.complete(&id, ItemStatus::Completed, now)
    }

    pub(super) fn working(&mut self) {
        if let Some(turn) = self.turn.as_mut() {
            turn.worked = true;
            turn.idle_at = None;
        }
    }

    /// The agent says it is done. Its prompt can stay open for a command it left running.
    pub(super) fn idle(&mut self, now: i64) -> Vec<EngineOutput> {
        if let Some(mut turn) = self.turn.take_if(|turn| turn.woken) {
            let outcome = match self.dialect.failed().or_else(|| turn.failure.take()) {
                Some(failure) => TerminalOutcome::Failed { failure },
                None => TerminalOutcome::Completed,
            };
            return self.finish(turn, outcome, Disposition::Reusable, now);
        }
        if let Some(turn) = self.turn.as_mut() {
            if turn.worked && turn.stop.is_none() {
                turn.idle_at = Some(now);
            }
        }
        Vec::new()
    }

    /// When the open turn ends by itself, unless something more comes first.
    fn turn_due(&self) -> Option<i64> {
        let turn = self.turn.as_ref().filter(|turn| turn.stop.is_none())?;
        if !turn.woken {
            return turn.idle_at.map(|at| at + IDLE_GRACE_MS);
        }
        let lives = self.lives(turn);
        let works = turn.store.items().iter().any(|item| {
            let step = matches!(
                item.body,
                ItemBody::Tool { .. }
                    | ItemBody::Command { .. }
                    | ItemBody::FileChange { .. }
                    | ItemBody::Search { .. }
                    | ItemBody::Subagent { .. }
            );
            step && !item.status.is_terminal() && !lives.contains(&item.id)
        });
        if works || !self.pending.is_empty() || !self.asking.is_empty() {
            return None;
        }
        let quiet = if turn.replying && !self.flavor.replies_whole() {
            QUIET_MS
        } else {
            QUIET_AFTER_REPLY_MS
        };
        Some(turn.heard + quiet)
    }

    /// When silence ends the commands in the background.
    fn silence_due(&self) -> Option<i64> {
        let waits = !self.held && !self.outlived_commands().is_empty();
        waits.then_some(self.outlived_heard + SILENT_MS)
    }

    fn outlived_commands(&self) -> Vec<ItemId> {
        self.tools
            .values()
            .filter_map(|id| self.outlived.get(id))
            .filter(|item| matches!(item.body, ItemBody::Command { .. }))
            .map(|item| item.id.clone())
            .collect()
    }

    fn end_commands(&mut self, status: ItemStatus, now: i64) -> Vec<EngineOutput> {
        self.outlived_commands()
            .iter()
            .flat_map(|id| self.outlived.complete(id, status, now))
            .collect()
    }

    /// When to look again whether something is over.
    pub fn due(&mut self) -> Option<i64> {
        let due = [self.turn_due(), self.silence_due()]
            .into_iter()
            .flatten()
            .min();
        self.watched &= due.is_some();
        due
    }

    /// Whether someone has to start looking.
    pub fn start_watch(&mut self) -> bool {
        let start = !self.watched && self.due().is_some();
        self.watched |= start;
        start
    }

    /// Ends what is over by now.
    pub fn tick(&mut self, now: i64) -> Vec<Effect> {
        let mut effects = Vec::new();
        let mut out = Vec::new();
        if self.silence_due().is_some_and(|due| due <= now) {
            out.extend(self.end_commands(ItemStatus::Interrupted, now));
        }
        if self.turn_due().is_some_and(|due| due <= now) {
            if let Some(mut turn) = self.turn.take() {
                if !turn.woken {
                    self.held = true;
                    effects.push(Effect::LetPromptGo);
                }
                let outcome = match self.dialect.failed().or_else(|| turn.failure.take()) {
                    Some(failure) => TerminalOutcome::Failed { failure },
                    None => TerminalOutcome::Completed,
                };
                out.extend(self.finish(turn, outcome, Disposition::Reusable, now));
            }
        }
        out.extend(self.tell_background());
        effects.extend(out.into_iter().map(Effect::Out));
        effects
    }

    /// The answer to a prompt Misty no longer waited for. Nothing is left running behind it.
    pub fn held_over(&mut self, now: i64) -> Vec<EngineOutput> {
        self.held = false;
        let mut out = self.end_commands(ItemStatus::Completed, now);
        out.extend(self.tell_background());
        out
    }

    /// Ends a turn the agent began by itself, once it was told to stop.
    pub fn stop_woken(&mut self, now: i64) -> Vec<EngineOutput> {
        let stopped = self.turn.take_if(|turn| turn.woken && turn.stop.is_some());
        let Some(turn) = stopped else {
            return Vec::new();
        };
        let outcome = match turn.stop {
            Some(Stop::Cancel) => TerminalOutcome::Cancelled,
            _ => TerminalOutcome::Interrupted,
        };
        self.finish(turn, outcome, Disposition::Reusable, now)
    }

    /// The agent's program is gone, and all it left running with it.
    pub fn process_gone(&mut self, now: i64) -> Vec<EngineOutput> {
        self.asking.clear();
        self.asked_again.clear();
        self.children.clear();
        self.waiting_helpers.clear();
        self.dialect = self.flavor.dialect();
        self.last = None;
        let mut out = self.end_background(now);
        out.extend(self.tell_background());
        out
    }

    fn end_background(&mut self, now: i64) -> Vec<EngineOutput> {
        self.held = false;
        self.timers.clear();
        self.background.clear();
        self.outlived.settle(ItemStatus::Interrupted, now)
    }

    /// The open steps of a turn that really go on after it.
    fn lives(&self, turn: &Turn) -> HashSet<ItemId> {
        let flavor = self.flavor;
        turn.store
            .items()
            .iter()
            .filter(|item| {
                let Some(native) = item.native.as_ref().map(NativeRef::id) else {
                    return false;
                };
                match &item.body {
                    ItemBody::Subagent { .. } => {
                        flavor.tells_helpers_end() && self.background.contains(native)
                    }
                    ItemBody::Command { .. } => self
                        .calls
                        .get(native)
                        .is_some_and(|call| flavor.goes_on(call, self.held)),
                    _ => false,
                }
            })
            .map(|item| item.id.clone())
            .collect()
    }

    /// Ends a turn's open steps, except the ones that go on, and tells how many those are.
    pub(super) fn settle(
        &mut self,
        turn: &mut Turn,
        outcome: &TerminalOutcome,
        disposition: Disposition,
        now: i64,
    ) -> Vec<EngineOutput> {
        let done = *outcome == TerminalOutcome::Completed && disposition == Disposition::Reusable;
        if done {
            let lives = self.lives(turn);
            self.outlived
                .take_from(&mut turn.store, |item| lives.contains(&item.id));
            self.outlived_heard = now;
        }
        let mut out = turn.store.settle(outcome.item_status(), now);
        let stopped = matches!(
            outcome,
            TerminalOutcome::Cancelled | TerminalOutcome::Interrupted
        );
        if disposition == Disposition::Broken || (stopped && self.flavor.stop_ends_background()) {
            out.extend(self.end_background(now));
        }
        self.forget_calls();
        let pending = self.background();
        if pending > 0 || self.told_background > 0 {
            self.told_background = pending;
            out.push(EngineOutput::BackgroundWork { pending });
        }
        if !done {
            self.last = None;
        } else if !turn.woken {
            self.last = Some(Last {
                turn: turn.record.turn_id.to_string(),
                sender: turn.record.sender.clone(),
                more: 0,
                wakes: pending > 0 || self.flavor.speaks_by_itself(),
            });
        }
        out
    }

    /// Lets go of what was known about calls, except about those that go on.
    fn forget_calls(&mut self) {
        let kept: HashSet<String> = self
            .tools
            .iter()
            .chain(&self.helpers)
            .filter(|(_, id)| self.outlived.get(id).is_some())
            .map(|(native, _)| native.clone())
            .collect();
        self.calls
            .retain(|native, _| kept.contains(native) || self.timers.contains(native));
        self.helper_words.retain(|native, _| kept.contains(native));
        self.waiting_helpers.retain(|native| kept.contains(native));
        self.background.retain(|native| kept.contains(native));
    }
}
