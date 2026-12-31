//! Pi's helpers and commands that go on after their turn, and the turns Pi starts by itself when they are done.

use std::collections::HashMap;
use std::time::Duration;

use serde_json::Value;

use super::steps::{end_command, ended, fresh_output, helper_title, some_text};
use crate::engine::ids::{ItemId, NativeRef, TurnId};
use crate::engine::item_store::ItemStore;
use crate::engine::items::{Item, ItemBody, ItemStatus};
use crate::engine::outlived::Outlived;
use crate::engine::output::{EngineOutput, TurnRecord, TurnStatus};
use crate::engine::providers::jsonl::translate::{State, TurnState};

/// The line in which Pi's subagents say how each run in the background is doing.
const RUNS: &str = "PI_SUBAGENT_ASYNC_JSON:";
/// Pi wakes up shortly after its last run is done. Until then the chat still counts as busy.
pub const WAKE_WAIT: Duration = Duration::from_secs(5);

/// What Pi keeps going between turns.
#[derive(Default)]
pub(crate) struct PiSession {
    outlived: Outlived,
    shown: HashMap<String, u64>,
    runs: HashMap<String, Run>,
    /// The runs as Pi last told them. They come before the call that names its run.
    latest: Vec<Value>,
    may_wake: bool,
    told: u32,
    /// The last turn a person started, and how many Pi added to it.
    last: Option<(TurnId, String)>,
    more: u32,
}

/// One run in the background, with the helpers in it.
struct Run {
    turn: TurnId,
    call: String,
    task: String,
    steps: HashMap<String, (ItemId, ItemStatus)>,
    /// Stands for the run until Pi names a helper in it.
    first: Option<ItemId>,
    turn_over: bool,
    next_ordinal: u32,
}

impl Run {
    fn is_between_steps(&self) -> bool {
        self.first.is_none() && self.steps.values().all(|(_, status)| status.is_terminal())
    }
}

fn run_status(state: &Value) -> Option<ItemStatus> {
    Some(match state.as_str()? {
        "queued" => ItemStatus::Pending,
        "running" => ItemStatus::Running,
        "paused" => ItemStatus::Waiting,
        "complete" | "partial" => ItemStatus::Completed,
        "failed" | "rejected" => ItemStatus::Failed,
        "stopped" => ItemStatus::Interrupted,
        _ => return None,
    })
}

impl PiSession {
    pub(crate) fn began(&mut self, turn: &TurnId, sender: &str) {
        self.last = Some((turn.clone(), sender.to_owned()));
        self.more = 0;
        self.may_wake = false;
    }

    /// Keeps steps that go on, just as they are.
    fn keep(&mut self, items: Vec<Item>, now_ms: i64) {
        let Some(first) = items.first() else {
            return;
        };
        let mut store = ItemStore::new(first.thread_id.clone(), first.turn_id.clone());
        for item in items {
            let (id, _) = store.begin(item.body.clone(), None, None, now_ms);
            store.update(&id, now_ms, |kept| *kept = item);
        }
        self.outlived.take_from(&mut store, |_| true);
    }

    fn pending(&self) -> u32 {
        let between = self
            .runs
            .values()
            .filter(|run| run.turn_over && run.is_between_steps())
            .count();
        self.outlived
            .pending()
            .saturating_add(u32::try_from(between).unwrap_or(u32::MAX))
            .saturating_add(u32::from(self.may_wake))
    }

    /// How much goes on in the background, when that changed.
    pub(crate) fn background(&mut self) -> Option<EngineOutput> {
        let pending = self.pending();
        if pending == self.told {
            return None;
        }
        self.told = pending;
        Some(EngineOutput::BackgroundWork { pending })
    }
}

impl TurnState {
    /// Hands the steps that go on without this turn to the session.
    pub(crate) fn leave_pi(&mut self, session: &mut PiSession, stopped: bool, now_ms: i64) {
        let mut going = Vec::new();
        for run in session.runs.values_mut().filter(|run| run.turn == self.id) {
            run.turn_over = true;
            run.next_ordinal = self.next_ordinal;
            let helpers = self.pi.helpers.remove(&run.call).unwrap_or_default();
            going.extend(helpers.into_iter().map(|helper| helper.item));
        }
        // Pi waits for its own calls, so one that is still open was put in the background by another.
        for call in self.pi.nested.iter().filter(|_| !stopped) {
            let is_open = self.tools.get(call).is_some_and(|item| {
                !item.status.is_terminal() && matches!(item.body, ItemBody::Command { .. })
            });
            if is_open {
                going.extend(self.tools.remove(call));
                if let Some(shown) = self.pi.shown.remove(call) {
                    session.shown.insert(call.clone(), shown);
                }
            }
        }
        going.retain(|item| !item.status.is_terminal());
        session.keep(going, now_ms);
    }
}

impl State {
    pub fn pi_pending(&self) -> u32 {
        self.background.pending()
    }

    /// Pi started to work by itself, such as when a run in the background is done.
    pub(crate) fn pi_wake(&mut self, now_ms: i64) -> Vec<EngineOutput> {
        if self.open_turn().is_some() {
            return Vec::new();
        }
        let Some((last, sender)) = self.background.last.clone() else {
            return Vec::new();
        };
        self.background.more += 1;
        self.background.may_wake = false;
        self.stopped = false;
        let id = TurnId::from(format!("{last}+{}", self.background.more));
        let mut record = TurnRecord::new(self.thread.clone(), id.clone(), Some(sender.clone()));
        record.status = TurnStatus::Running;
        record.started_at_ms = Some(now_ms);
        let mut turn = TurnState::new(id, sender, now_ms);
        turn.pi.prompt_read = true;
        self.turn = Some(turn);
        let mut out = vec![EngineOutput::TurnUpdated(record)];
        out.extend(self.background.background());
        out
    }

    /// Adds to a command that outlived its turn. `None` when the call isn't one.
    pub(crate) fn pi_outlived_output(
        &mut self,
        call: &str,
        partial: &Value,
    ) -> Option<Vec<EngineOutput>> {
        let kept = &mut self.background;
        let id = kept.outlived.named("command", call)?.id.clone();
        let chunk = fresh_output(&mut kept.shown, call, partial).unwrap_or_default();
        Some(kept.outlived.output(&id, &chunk).into_iter().collect())
    }

    /// Ends a command that outlived its turn. `None` when the call isn't one.
    pub(crate) fn pi_outlived_end(
        &mut self,
        call: &str,
        result: &Value,
        is_error: bool,
        now_ms: i64,
    ) -> Option<Vec<EngineOutput>> {
        let kept = &mut self.background;
        let id = kept.outlived.named("command", call)?.id.clone();
        kept.shown.remove(call);
        let ended_item = kept.outlived.update(&id, |item| {
            let failed = end_command(&mut item.body, result, is_error);
            item.finish(ended(failed, false), now_ms);
        });
        Some(ended_item.into_iter().chain(kept.background()).collect())
    }

    /// A `subagent` call started a run that goes on by itself.
    pub(crate) fn pi_run_started(
        &mut self,
        id: &str,
        call: &str,
        asked: &Value,
        now_ms: i64,
    ) -> Vec<EngineOutput> {
        if self.background.runs.contains_key(id) {
            return Vec::new();
        }
        let thread = self.thread.clone();
        let Some(turn) = self.pi_turn() else {
            return Vec::new();
        };
        let agent = some_text(&asked["agent"]).or_else(|| Some("Sub-agent".to_owned()));
        let task = asked["task"].as_str().unwrap_or("");
        let at = turn.begin_helper(&thread, call, "run", agent, task, now_ms);
        let item = &turn.pi.helpers[call][at].item;
        let mut out = vec![EngineOutput::upserted(item)];
        let run = Run {
            turn: turn.id.clone(),
            call: call.to_owned(),
            task: task.to_owned(),
            steps: HashMap::new(),
            first: Some(item.id.clone()),
            turn_over: false,
            next_ordinal: 0,
        };
        self.background.runs.insert(id.to_owned(), run);
        let latest = self.background.latest.iter().find(|run| run["id"] == id);
        if let Some(latest) = latest.cloned() {
            out.extend(self.pi_run_told(id, &latest, now_ms));
        }
        out
    }

    /// How the runs in the background are doing. The second part says to call `pi_no_wake` after `WAKE_WAIT`.
    pub(crate) fn pi_runs(&mut self, lines: &Value, now_ms: i64) -> (Vec<EngineOutput>, bool) {
        let mut out = Vec::new();
        let waited = self.background.may_wake;
        for line in lines.as_array().into_iter().flatten() {
            let told = line
                .as_str()
                .and_then(|line| line.strip_prefix(RUNS))
                .and_then(|text| serde_json::from_str::<Value>(text).ok());
            let runs = told.and_then(|mut told| told.get_mut("runs").map(Value::take));
            let Some(Value::Array(runs)) = runs else {
                continue;
            };
            for run in &runs {
                if let Some(id) = run["id"].as_str() {
                    out.extend(self.pi_run_told(id, run, now_ms));
                }
            }
            self.background.latest = runs;
        }
        out.extend(self.background.background());
        (out, self.background.may_wake && !waited)
    }

    pub fn pi_no_wake(&mut self) -> Vec<EngineOutput> {
        self.background.may_wake = false;
        self.background.background().into_iter().collect()
    }

    fn pi_run_told(&mut self, id: &str, told: &Value, now_ms: i64) -> Vec<EngineOutput> {
        let Some(mut run) = self.background.runs.remove(id) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for step in told["children"].as_array().into_iter().flatten() {
            let (Some(key), Some(agent), Some(status)) = (
                step["id"].as_str().filter(|_| step["kind"] == "step"),
                some_text(&step["agent"]),
                run_status(&step["state"]),
            ) else {
                continue;
            };
            let known = run.steps.get(key).cloned();
            if known
                .as_ref()
                .is_some_and(|(_, before)| *before == status || before.is_terminal())
            {
                continue;
            }
            let task = step["task"].as_str().unwrap_or("");
            let item = match (known, run.first.take()) {
                (Some((item, _)), first) => {
                    run.first = first;
                    out.extend(self.pi_change(&item, |item| item.finish(status, now_ms)));
                    item
                }
                (None, Some(item)) => {
                    out.extend(self.pi_change(&item, |item| {
                        let task = if task.is_empty() {
                            run.task.as_str()
                        } else {
                            task
                        };
                        item.title = helper_title(Some(agent), task);
                        item.finish(status, now_ms);
                    }));
                    item
                }
                (None, None) => {
                    let (item, shown) =
                        self.pi_run_step(&mut run, key, agent, task, status, now_ms);
                    out.push(shown);
                    item
                }
            };
            run.steps.insert(key.to_owned(), (item, status));
        }
        // Pi can say that a run is over once before it says so of its last helper.
        let over = run_status(&told["state"])
            .filter(|status| status.is_terminal())
            .filter(|_| run.steps.values().all(|(_, status)| status.is_terminal()));
        let Some(status) = over else {
            self.background.runs.insert(id.to_owned(), run);
            return out;
        };
        if let Some(item) = run.first {
            out.extend(self.pi_change(&item, |item| item.finish(status, now_ms)));
        }
        // A turn that is open gets the result as a message. Otherwise Pi wakes up for it.
        if self.open_turn().is_none() && self.background.runs.is_empty() {
            self.background.may_wake = true;
        }
        out
    }

    /// Adds a helper to the turn that started the run, which may be over.
    fn pi_run_step(
        &mut self,
        run: &mut Run,
        key: &str,
        agent: String,
        task: &str,
        status: ItemStatus,
        now_ms: i64,
    ) -> (ItemId, EngineOutput) {
        let thread = self.thread.clone();
        let open = self.pi_turn().filter(|turn| turn.id == run.turn);
        if let Some(turn) = open {
            let at = turn.begin_helper(&thread, &run.call, key, Some(agent.clone()), task, now_ms);
            if let Some(helper) = turn
                .pi
                .helpers
                .get_mut(&run.call)
                .and_then(|helpers| helpers.get_mut(at))
            {
                helper.item.finish(status, now_ms);
                return (helper.item.id.clone(), EngineOutput::upserted(&helper.item));
            }
        }
        let native = format!("{}:{key}", run.call);
        run.next_ordinal += 1;
        let mut item = Item::new(
            ItemId::from(format!("{}:helper:{native}", run.turn)),
            thread,
            run.turn.clone(),
            run.next_ordinal,
            ItemBody::Subagent {
                subagent_id: native.clone(),
                prompt: task.to_owned(),
                progress: None,
                result: None,
            },
        );
        item.title = helper_title(Some(agent), task);
        item.native = Some(NativeRef::Strong(native));
        item.started_at_ms = Some(now_ms);
        item.finish(status, now_ms);
        let shown = (item.id.clone(), EngineOutput::upserted(&item));
        if !status.is_terminal() {
            self.background.keep(vec![item], now_ms);
        }
        shown
    }

    /// Changes a helper where it stands: in the open turn, or among those that outlived theirs.
    fn pi_change(&mut self, id: &ItemId, change: impl FnOnce(&mut Item)) -> Option<EngineOutput> {
        let helper = self.turn.as_mut().and_then(|turn| {
            turn.pi
                .helpers
                .values_mut()
                .flatten()
                .find(|helper| helper.item.id == *id)
        });
        match helper {
            Some(helper) => {
                change(&mut helper.item);
                Some(EngineOutput::upserted(&helper.item))
            }
            None => self.background.outlived.update(id, change),
        }
    }

    /// Pi closed, and what it had in the background with it.
    pub(crate) fn pi_closed(&mut self, now_ms: i64) -> Vec<EngineOutput> {
        let kept = &mut self.background;
        let mut out = kept.outlived.settle(ItemStatus::Interrupted, now_ms);
        kept.shown.clear();
        kept.runs.clear();
        kept.latest.clear();
        kept.may_wake = false;
        out.extend(kept.background());
        out
    }
}
