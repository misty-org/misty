//! What Muse says, as Misty's turns and steps.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use crate::engine::approvals::{
    declined_message, once_only_options, only_once, ApprovalAnswer, ApprovalDecision, AskContext,
    Grant, Grants,
};
use crate::engine::engine::EngineKind;
use crate::engine::gate::{GateAsk, GateVerdict};
use crate::engine::harness::{RequestAnswer, TurnInput};
use crate::engine::ids::{
    derive_item_id, derive_request_id, ItemId, NativeRef, RequestId, ThreadId, TurnId,
};
use crate::engine::item_store::ItemStore;
use crate::engine::items::{InputIntent, Item, ItemBody, ItemStatus, NoticeLevel};
use crate::engine::outlived::Outlived;
use crate::engine::output::{
    DeltaField, Disposition, EngineOutput, Failure, FailureClass, Retry, SessionRecord,
    StartupPhase, SteerStatus, TerminalOutcome, TurnRecord, TurnStatus, TurnTerminal,
};
use crate::engine::usage::{token_count, LimitWindow, TokenUsage};

use super::asks::{self, Wanted};
use super::{limits, steps, wire};

pub const STOPPED_BEFORE_ANSWER: &str = "Muse stopped before it answered.";
const LOST_TRACK: &str = "Muse lost track of this chat's messages, so Misty stopped it.";
const NOT_ONCE: &str =
    "Muse gave no way to allow this only once, so Misty refused it. Nothing was done.";
const MOST_THOUGHTS: usize = 100;
const MOST_WARNINGS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Interrupt,
    Cancel,
    Force,
}

#[derive(Clone, Debug)]
pub enum Effect {
    Out(EngineOutput),
    /// Answers a request of Muse's server.
    Reply(Value),
    Gate {
        native: String,
        call: Value,
        person_only: bool,
        ask: Box<GateAsk>,
        /// The person gave a lasting yes to this, so only the guard looks at it.
        granted: bool,
    },
    Granted(Grant),
    /// Tells Muse something about its session. The session and an ID are added on the way.
    Tell {
        method: &'static str,
        params: Value,
    },
    Steer {
        text: String,
    },
    /// Stops the open turn.
    StopTurn,
    /// Stops a turn nobody asked for.
    StopNative {
        turn: String,
    },
    /// Closes Muse's server, because what it says can't be followed any more.
    Close,
}

/// Where a card stands. One that a helper opened after its turn has no store any more.
#[derive(Clone, Debug)]
enum Card {
    InTurn(ItemId),
    Loose(Box<Item>),
}

#[derive(Clone, Debug)]
enum Pending {
    Approval { native: String, card: Card },
    Question { asked: wire::UserInput, card: Card },
}

impl Pending {
    fn card(&self) -> &Card {
        match self {
            Self::Approval { card, .. } | Self::Question { card, .. } => card,
        }
    }

    fn card_mut(&mut self) -> &mut Card {
        match self {
            Self::Approval { card, .. } | Self::Question { card, .. } => card,
        }
    }
}

/// Something Muse waits for a yes or no on. A command can have several parts that each need one.
struct Asking {
    told: wire::Approval,
    wanted: Wanted,
    /// The part that has its answer, and what was allowed with it.
    answered: Option<Value>,
    allowed: Option<wire::Approval>,
    /// Why the guard holds it.
    wall: Option<String>,
}

struct Known {
    kind: String,
    /// The helper this is a step of.
    inside: Option<ItemId>,
}

struct Turn {
    record: TurnRecord,
    store: ItemStore,
    stop: Option<Stop>,
    /// `/compact`, which Muse runs without a prompt.
    compact: bool,
    /// Muse took the prompt, so there is a turn to stop.
    accepted: bool,
    prompt_pending: bool,
    /// Turns Muse began by itself while this one was open. They belong to it.
    joined: Vec<String>,
    known: HashMap<String, Known>,
    ids: HashMap<String, ItemId>,
    thoughts: HashMap<String, Vec<String>>,
    todo: Option<ItemId>,
    retry: Option<ItemId>,
    usage: Option<TokenUsage>,
    cost_before: Option<f64>,
}

impl Turn {
    fn has(&self, native: &str) -> bool {
        self.record.native.turn_id.as_deref() == Some(native)
            || self.joined.iter().any(|joined| joined == native)
    }
}

pub struct State {
    thread: ThreadId,
    session: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    turn: Option<Turn>,
    last: Option<(TurnId, Option<String>)>,
    more: u32,
    revisions: HashMap<String, u64>,
    /// A helper's own session, and the step that shows the helper.
    helpers: HashMap<String, String>,
    outlived: Outlived,
    told_background: u32,
    asking: HashMap<String, Asking>,
    pending: HashMap<RequestId, Pending>,
    grants: Grants,
    limits: Vec<LimitWindow>,
    cost: Option<f64>,
    context: (Option<u64>, Option<u64>),
    compacted: bool,
    warnings: Vec<String>,
    fault: Option<&'static str>,
}

/// The part of an approval that is asked now, as a name for it.
fn part(told: &wire::Approval) -> String {
    let index = told.current_requirement_id["sourceIndex"]
        .as_i64()
        .unwrap_or(0);
    format!("{}.{index}", told.approval_id)
}

fn upsert(item: &Item) -> EngineOutput {
    EngineOutput::upserted(item)
}

fn outs(outputs: Vec<EngineOutput>) -> Vec<Effect> {
    outputs.into_iter().map(Effect::Out).collect()
}

fn add_usage(sum: &mut Option<TokenUsage>, used: &Value) {
    let cached = token_count(used.get("cacheReadTokens").unwrap_or(&used["cachedTokens"]));
    let written = token_count(&used["cacheWriteTokens"]);
    // Muse counts what came from the cache as input too.
    let call = TokenUsage::from_buckets(
        token_count(&used["inputTokens"])
            .saturating_sub(cached)
            .saturating_sub(written),
        cached,
        written,
        token_count(&used["outputTokens"]),
        token_count(&used["reasoningTokens"]),
    );
    sum.get_or_insert_with(TokenUsage::default).add(&call);
}

impl State {
    pub fn new(thread: ThreadId, session: Option<String>) -> Self {
        Self {
            thread,
            session,
            model: None,
            effort: None,
            turn: None,
            last: None,
            more: 0,
            revisions: HashMap::new(),
            helpers: HashMap::new(),
            outlived: Outlived::default(),
            told_background: 0,
            asking: HashMap::new(),
            pending: HashMap::new(),
            grants: Grants::default(),
            limits: Vec::new(),
            cost: None,
            context: (None, None),
            compacted: false,
            warnings: Vec::new(),
            fault: None,
        }
    }

    pub fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    pub fn forget_session(&mut self) {
        self.session = None;
        self.model = None;
        self.cost = None;
        self.context = (None, None);
        self.last = None;
    }

    pub fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }

    pub fn set_model(&mut self, model: &str) -> EngineOutput {
        self.model = Some(model.to_owned());
        self.session_record()
    }

    pub fn set_effort(&mut self, effort: Option<String>) {
        self.effort = effort;
    }

    pub fn turn_open(&self) -> Option<&TurnId> {
        self.turn.as_ref().map(|turn| &turn.record.turn_id)
    }

    pub fn turn_sender(&self) -> Option<&str> {
        self.turn.as_ref()?.record.sender.as_deref()
    }

    pub fn last_sender(&self) -> Option<&str> {
        self.last.as_ref()?.1.as_deref()
    }

    /// Whether Muse has the open turn, so that it can be stopped.
    pub fn accepted(&self) -> bool {
        self.turn.as_ref().is_some_and(|turn| turn.accepted)
    }

    pub fn compacting(&self) -> bool {
        self.turn.as_ref().is_some_and(|turn| turn.compact)
    }

    /// The open turn as Muse knows it, with the ones that joined it first.
    pub fn native_turns(&self) -> Vec<String> {
        let Some(turn) = self.turn.as_ref() else {
            return Vec::new();
        };
        turn.joined
            .iter()
            .chain(turn.record.native.turn_id.as_ref())
            .cloned()
            .collect()
    }

    pub fn native_turn(&self) -> Option<&str> {
        self.turn.as_ref()?.record.native.turn_id.as_deref()
    }

    pub fn background_pending(&self) -> u32 {
        self.outlived.pending()
    }

    /// Whether Muse shortened the chat since this was last asked, and with it what Misty told it at the start.
    pub fn take_compacted(&mut self) -> bool {
        std::mem::take(&mut self.compacted)
    }

    pub fn set_stop(&mut self, stop: Stop) {
        if let Some(turn) = self.turn.as_mut() {
            if turn.stop != Some(Stop::Force) {
                turn.stop = Some(stop);
            }
        }
    }

    fn session_record(&self) -> EngineOutput {
        EngineOutput::SessionUpdated(SessionRecord {
            thread_id: self.thread.clone(),
            native_session_id: self.session.clone(),
            model: self.model.clone(),
            effort: self.effort.clone(),
            phase: StartupPhase::Ready,
            runtime: None,
            interaction: None,
            mcp: None,
        })
    }

    pub fn opened(&mut self, session: &str, model: Option<&str>, is_new: bool) -> EngineOutput {
        // An old session goes on counting from a sum Misty hasn't heard yet.
        if is_new {
            self.cost = Some(0.0);
        } else if self.session.as_deref() != Some(session) {
            self.cost = None;
        }
        self.session = Some(session.to_owned());
        if let Some(model) = model {
            self.model = Some(model.to_owned());
        }
        self.fault = None;
        self.session_record()
    }

    fn turn_record(&self) -> Option<EngineOutput> {
        self.turn
            .as_ref()
            .map(|turn| EngineOutput::TurnUpdated(turn.record.clone()))
    }

    fn open(&mut self, id: TurnId, sender: Option<String>, now: i64) -> EngineOutput {
        let mut record = TurnRecord::new(self.thread.clone(), id.clone(), sender);
        record.status = TurnStatus::Running;
        record.started_at_ms = Some(now);
        self.turn = Some(Turn {
            record: record.clone(),
            store: ItemStore::new(self.thread.clone(), id),
            stop: None,
            compact: false,
            accepted: false,
            prompt_pending: false,
            joined: Vec::new(),
            known: HashMap::new(),
            ids: HashMap::new(),
            thoughts: HashMap::new(),
            todo: None,
            retry: None,
            usage: None,
            cost_before: self.cost,
        });
        EngineOutput::TurnUpdated(record)
    }

    /// `native` is the ID Misty gives the turn in Muse. A `/compact` has none.
    pub fn begin_turn(
        &mut self,
        input: &TurnInput,
        native: Option<String>,
        now: i64,
    ) -> Vec<EngineOutput> {
        self.open(input.turn.clone(), Some(input.sender.clone()), now);
        let mut out = Vec::new();
        if let Some(turn) = self.turn.as_mut() {
            turn.compact = native.is_none();
            turn.prompt_pending = native.is_some();
            turn.record.native.turn_id = native;
            out.push(EngineOutput::TurnUpdated(turn.record.clone()));
            let (id, begun) = turn.store.begin(
                ItemBody::UserMessage {
                    text: input.text.clone(),
                    attachments: input.attachments.clone(),
                    intent: input.intent,
                    sender: Some(input.sender.clone()),
                },
                None,
                None,
                now,
            );
            out.extend(begun);
            out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
        }
        self.last = Some((input.turn.clone(), Some(input.sender.clone())));
        self.more = 0;
        for warning in std::mem::take(&mut self.warnings) {
            out.extend(self.notice(NoticeLevel::Warning, &warning, now));
        }
        out
    }

    pub fn turn_accepted(&mut self) {
        if let Some(turn) = self.turn.as_mut() {
            turn.accepted = true;
        }
    }

    /// Muse began a turn by itself, for example because a workflow finished. It is another part of the last one.
    fn wake(&mut self, native: &str, now: i64) -> Vec<Effect> {
        let Some((last, sender)) = self.last.clone() else {
            return vec![Effect::StopNative {
                turn: native.to_owned(),
            }];
        };
        self.more += 1;
        let id = TurnId(format!("{last}+{}", self.more));
        self.open(id, sender, now);
        if let Some(turn) = self.turn.as_mut() {
            turn.accepted = true;
            turn.record.native.turn_id = Some(native.to_owned());
        }
        self.turn_record().into_iter().map(Effect::Out).collect()
    }

    pub fn steered(
        &mut self,
        text: &str,
        attachments: &[crate::engine::items::Attachment],
        sender: &str,
        client_message_id: &str,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let (id, begun) = turn.store.begin(
            ItemBody::UserMessage {
                text: text.to_owned(),
                attachments: attachments.to_vec(),
                intent: InputIntent::Steer,
                sender: Some(sender.to_owned()),
            },
            (!client_message_id.is_empty())
                .then(|| NativeRef::Strong(client_message_id.to_owned())),
            None,
            now,
        );
        let mut out: Vec<EngineOutput> = begun.into_iter().collect();
        out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
        out.push(EngineOutput::SteerUpdated {
            message_item: id,
            status: SteerStatus::Completed,
        });
        out
    }

    pub fn interrupt_unanswered(&mut self, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let by_user = turn.record.sender.clone().unwrap_or_default();
        let (id, begun) = turn.store.begin(
            ItemBody::InterruptRequest {
                by_user,
                unresponsive_at_ms: Some(now),
            },
            None,
            None,
            now,
        );
        let mut out: Vec<EngineOutput> = begun.into_iter().collect();
        out.extend(
            turn.store
                .update(&id, now, |item| item.status = ItemStatus::Waiting),
        );
        out
    }

    pub fn notice(&mut self, level: NoticeLevel, message: &str, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let (id, begun) = turn.store.begin(
            ItemBody::Notice {
                level,
                message: message.to_owned(),
            },
            None,
            None,
            now,
        );
        let mut out: Vec<EngineOutput> = begun.into_iter().collect();
        out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
        out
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

    pub fn on_message(&mut self, value: &Value, now: i64) -> Vec<Effect> {
        let method = value["method"].as_str().unwrap_or("");
        let params = &value["params"];
        if let Some(id) = value.get("id").filter(|id| !id.is_null()) {
            // Muse tells the same thing again as a message, and takes the answer as a request of Misty's.
            let answer = if matches!(method, "approval/request" | "userInput/request") {
                json!({ "jsonrpc": "2.0", "id": id, "result": {} })
            } else {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {
                        "code": wire::UNKNOWN_REQUEST,
                        "message": format!("Misty doesn't answer {method}."),
                    },
                })
            };
            return vec![Effect::Reply(answer)];
        }
        if method == "usage/changed" {
            self.limits = limits::windows(params);
            return vec![Effect::Out(EngineOutput::LimitsUpdated(
                self.limits.clone(),
            ))];
        }
        if params["sessionId"].as_str() != self.session.as_deref() {
            return Vec::new();
        }
        match method {
            "turn/started" => match params["turnId"].as_str() {
                Some(native) => self.on_turn_started(native, now),
                None => Vec::new(),
            },
            "turn/completed" => self.on_turn_completed(params, now),
            "item/started" | "item/updated" | "item/completed" => {
                match wire::read::<wire::Item>(&params["item"]) {
                    Some(item) => self.on_item(&item, now),
                    None => Vec::new(),
                }
            }
            "item/delta" => outs(self.on_delta(params, now)),
            "session/tokenUsage" => outs(self.on_tokens(params, now)),
            "session/contextUsage" => outs(self.on_context(params)),
            "session/todoListChanged" => outs(self.on_todos(params, now)),
            "turn/retryScheduled" | "turn/modelRetryScheduled" => outs(self.on_retry(params, now)),
            "approval/requested" => match wire::read::<wire::Approval>(params) {
                Some(told) => self.on_approval(told, now),
                None => self.lost_track(),
            },
            "approval/updated" => self.on_approval_updated(params, now),
            "approval/resolved" => match params["approvalId"].as_str() {
                Some(id) => outs(self.approval_over(id, now)),
                None => Vec::new(),
            },
            "userInput/requested" => match wire::read::<wire::UserInput>(params) {
                Some(asked) => self.on_question(asked, now),
                None => self.lost_track(),
            },
            "userInput/settled" => match params["userInputId"].as_str() {
                Some(id) => outs(self.question_over(id, now)),
                None => Vec::new(),
            },
            "view/gap" => self.lost_track(),
            _ => Vec::new(),
        }
    }

    /// Muse waits for something Misty can't read, or left messages out. Going on would show the wrong things.
    fn lost_track(&mut self) -> Vec<Effect> {
        self.fault = Some(LOST_TRACK);
        vec![Effect::Close]
    }

    fn on_turn_started(&mut self, native: &str, now: i64) -> Vec<Effect> {
        if self.helpers.contains_key(native) {
            return Vec::new();
        }
        let Some(turn) = self.turn.as_mut() else {
            return self.wake(native, now);
        };
        if turn.compact {
            return Vec::new();
        }
        if turn.record.native.turn_id.as_deref() == Some(native) {
            turn.accepted = true;
        } else if !turn.has(native) {
            turn.joined.push(native.to_owned());
        }
        Vec::new()
    }

    fn on_turn_completed(&mut self, params: &Value, now: i64) -> Vec<Effect> {
        let native = params["turnId"].as_str().unwrap_or("");
        let Some(mut turn) = self.turn.take() else {
            return Vec::new();
        };
        if turn.compact || turn.record.native.turn_id.as_deref() != Some(native) {
            turn.joined.retain(|joined| joined != native);
            self.turn = Some(turn);
            return Vec::new();
        }
        if turn.usage.is_none() && params["usage"].is_object() {
            add_usage(&mut turn.usage, &params["usage"]);
        }
        let outcome = match (params["terminal"].as_str(), turn.stop) {
            (Some("completed"), _) => TerminalOutcome::Completed,
            (_, Some(Stop::Cancel)) => TerminalOutcome::Cancelled,
            (_, Some(_)) => TerminalOutcome::Interrupted,
            (Some("cancelled"), None) => TerminalOutcome::Cancelled,
            _ => TerminalOutcome::Failed {
                failure: limits::failure_of(
                    &params["error"],
                    params["reason"].as_str(),
                    &self.limits,
                    now,
                ),
            },
        };
        let completed = outcome == TerminalOutcome::Completed;
        let mut joined = std::mem::take(&mut turn.joined).into_iter();
        let mut out = outs(self.finish(turn, outcome, Disposition::Reusable, now));
        // What Muse still does by itself is shown as the next part.
        if let (true, Some(first)) = (completed, joined.next()) {
            out.extend(self.wake(&first, now));
            if let Some(turn) = self.turn.as_mut() {
                turn.joined.extend(joined);
            }
        }
        out
    }

    // Steps

    fn on_item(&mut self, item: &wire::Item, now: i64) -> Vec<Effect> {
        let native = item.item_id.as_str();
        if native.is_empty()
            || self
                .revisions
                .get(native)
                .is_some_and(|kept| item.revision <= *kept)
        {
            return Vec::new();
        }
        self.revisions.insert(native.to_owned(), item.revision);
        if let Some(child) = item.child_session_id.as_deref() {
            self.helpers.insert(child.to_owned(), native.to_owned());
        }
        if item.kind == "compaction" && self.compacting() {
            return outs(self.on_compacted(item, now));
        }
        let mut out = Vec::new();
        if let Some(id) = self.outlived_id(native) {
            out.extend(self.outlived_item(&id, item, now));
            out.extend(self.background());
            return outs(out);
        }
        let run = item.turn_id.as_deref().unwrap_or("");
        if self.turn.as_ref().is_some_and(|turn| turn.has(run)) {
            if let Some(turn) = self.turn.as_mut() {
                turn.prompt_pending = false;
            }
            if matches!(
                item.kind.as_str(),
                "agentMessage" | "reasoning" | "toolCall"
            ) {
                out.extend(self.end_retry(now));
            }
            out.extend(self.turn_item(item, None, now));
            return outs(out);
        }
        // A helper's own steps come with the helper's session as their turn.
        let Some(helper) = self.helpers.get(run).cloned() else {
            return Vec::new();
        };
        if let Some(parent) = self.outlived_id(&helper) {
            out.extend(self.outlived_child(&parent, item, now));
        } else if let Some(parent) = self
            .turn
            .as_ref()
            .and_then(|turn| turn.ids.get(&helper))
            .cloned()
        {
            out.extend(self.turn_item(item, Some(parent), now));
        }
        outs(out)
    }

    /// A step of the open turn, or of a helper in it.
    fn turn_item(
        &mut self,
        item: &wire::Item,
        inside: Option<ItemId>,
        now: i64,
    ) -> Vec<EngineOutput> {
        if steps::is_hidden(item) {
            return Vec::new();
        }
        if item.kind == "compaction" && !item.is_open() {
            self.compacted = true;
        }
        let native = item.item_id.as_str();
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        turn.known.insert(
            native.to_owned(),
            Known {
                kind: item.kind.clone(),
                inside: inside.clone(),
            },
        );
        let kept = turn.ids.get(native).cloned();
        let mut out = Vec::new();
        if let Some(body) = words_of(item) {
            let blank = match &body {
                ItemBody::AssistantMessage { text, .. } | ItemBody::Reasoning { text, .. } => {
                    text.trim().is_empty()
                }
                _ => false,
            };
            let status = steps::status_of(item);
            let id = match kept {
                Some(id) => {
                    // What was streamed stays when the end of it says nothing.
                    if !blank {
                        out.extend(turn.store.update(&id, now, |item| item.body = body));
                    }
                    id
                }
                None if blank => return out,
                None => {
                    let (id, begun) = turn.store.begin(
                        body,
                        Some(NativeRef::Strong(native.to_owned())),
                        inside,
                        now,
                    );
                    turn.ids.insert(native.to_owned(), id.clone());
                    out.extend(begun);
                    id
                }
            };
            if status.is_terminal() {
                out.extend(turn.store.complete(&id, status, now));
                out.extend(crate::engine::rich_items::emit_rich_items(
                    &mut turn.store,
                    &id,
                    now,
                ));
            }
            return out;
        }
        let shown = steps::shown(item);
        let id = match kept {
            Some(id) => {
                out.extend(
                    turn.store
                        .update(&id, now, |item| steps::put(item, shown, now)),
                );
                id
            }
            None => {
                let (id, _) = turn.store.begin(
                    shown.body.clone(),
                    Some(NativeRef::Strong(native.to_owned())),
                    inside,
                    now,
                );
                turn.ids.insert(native.to_owned(), id.clone());
                out.extend(
                    turn.store
                        .update(&id, now, |item| steps::put(item, shown, now)),
                );
                id
            }
        };
        for child in item.children.iter().flatten() {
            self.revisions.insert(child.child_id.clone(), 0);
            let shown = steps::child(child);
            let (child_id, _) = turn.store.begin(
                shown.body.clone(),
                Some(NativeRef::Strong(child.child_id.clone())),
                Some(id.clone()),
                now,
            );
            if turn
                .store
                .get(&child_id)
                .is_some_and(|kept| kept.status.is_terminal() && shown.status.is_terminal())
            {
                continue;
            }
            out.extend(
                turn.store
                    .update(&child_id, now, |item| steps::put(item, shown, now)),
            );
        }
        if steps::status_of(item).is_terminal() {
            out.extend(crate::engine::rich_items::emit_rich_items(
                &mut turn.store,
                &id,
                now,
            ));
            out.extend(self.helper_over(&id, now));
        }
        out
    }

    fn on_delta(&mut self, params: &Value, now: i64) -> Vec<EngineOutput> {
        let native = params["itemId"].as_str().unwrap_or("");
        let chunk = params["delta"].as_str().unwrap_or("");
        let field = params["field"].as_str().unwrap_or("text");
        if chunk.is_empty() {
            return Vec::new();
        }
        if let Some(id) = self.outlived_id(native) {
            return self.outlived_delta(&id, field, chunk);
        }
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let Some(known) = turn.known.get(native) else {
            return Vec::new();
        };
        let (delta, chunk, body) = match (known.kind.as_str(), field) {
            ("agentMessage", "text") => (
                DeltaField::Text,
                chunk.to_owned(),
                ItemBody::AssistantMessage {
                    text: String::new(),
                    streaming: true,
                },
            ),
            ("reasoning", field) => {
                let part = field
                    .strip_prefix("summary.")
                    .map_or(Some(0), |part| part.parse::<usize>().ok())
                    .filter(|part| *part < MOST_THOUGHTS);
                let Some(part) = part else {
                    return Vec::new();
                };
                let thoughts = turn.thoughts.entry(native.to_owned()).or_default();
                let starts = part >= thoughts.len();
                if starts {
                    thoughts.resize(part + 1, String::new());
                }
                thoughts[part].push_str(chunk);
                let chunk = if starts && part > 0 {
                    format!("\n\n{chunk}")
                } else {
                    chunk.to_owned()
                };
                (
                    DeltaField::Reasoning,
                    chunk,
                    ItemBody::Reasoning {
                        text: String::new(),
                        streaming: true,
                    },
                )
            }
            ("toolCall" | "userShell", "output" | "visibleOutput") => {
                let Some(id) = turn.ids.get(native).cloned() else {
                    return Vec::new();
                };
                let is_command = turn
                    .store
                    .get(&id)
                    .is_some_and(|item| matches!(item.body, ItemBody::Command { .. }));
                if !is_command {
                    return Vec::new();
                }
                return turn.store.delta(&id, DeltaField::Output, chunk, now);
            }
            _ => return Vec::new(),
        };
        let mut out = Vec::new();
        let id = match turn.ids.get(native).cloned() {
            Some(id) => id,
            None => {
                let (id, begun) = turn.store.begin(
                    body,
                    Some(NativeRef::Strong(native.to_owned())),
                    known.inside.clone(),
                    now,
                );
                turn.ids.insert(native.to_owned(), id.clone());
                out.extend(begun);
                id
            }
        };
        out.extend(turn.store.delta(&id, delta, &chunk, now));
        out
    }

    // Helpers and workflows that go on after their turn

    fn outlived_id(&self, native: &str) -> Option<ItemId> {
        [
            "subagent",
            "command",
            "assistant_message",
            "reasoning",
            "tool",
            "file_change",
            "search",
            "file_read",
        ]
        .iter()
        .find_map(|kind| self.outlived.named(kind, native))
        .map(|item| item.id.clone())
    }

    fn outlived_item(&mut self, id: &ItemId, item: &wire::Item, now: i64) -> Vec<EngineOutput> {
        if let Some(body) = words_of(item) {
            let status = steps::status_of(item);
            return self
                .outlived
                .update(id, |kept| {
                    kept.body = body;
                    if status.is_terminal() {
                        kept.finish(status, now);
                    }
                })
                .into_iter()
                .collect();
        }
        let mut out = Vec::new();
        for child in item.children.iter().flatten() {
            let shown = steps::child(child);
            let known = self
                .outlived
                .named("subagent", &child.child_id)
                .map(|kept| kept.id.clone());
            let child_id = match known {
                Some(id) => id,
                // One that is over is let go, and Muse goes on listing it.
                None if shown.status.is_terminal()
                    && self.revisions.contains_key(&child.child_id) =>
                {
                    continue
                }
                None => {
                    self.outlived.begin_inside(
                        id,
                        shown.body.clone(),
                        &child.child_id,
                        shown.title.clone(),
                        now,
                    );
                    match self.outlived.named("subagent", &child.child_id) {
                        Some(kept) => kept.id.clone(),
                        None => continue,
                    }
                }
            };
            self.revisions.insert(child.child_id.clone(), 0);
            out.extend(
                self.outlived
                    .update(&child_id, |kept| steps::put(kept, shown, now)),
            );
        }
        let shown = steps::shown(item);
        let status = shown.status;
        // What is still open inside ends with it, so the step itself is told as open once more first.
        out.extend(self.outlived.update(id, |kept| {
            steps::put(
                kept,
                steps::Shown {
                    status: ItemStatus::Running,
                    ..shown
                },
                now,
            );
        }));
        if status.is_terminal() {
            out.extend(self.outlived.complete(id, status, now));
            out.extend(self.helper_over(id, now));
        }
        out
    }

    fn outlived_child(
        &mut self,
        helper: &ItemId,
        item: &wire::Item,
        now: i64,
    ) -> Vec<EngineOutput> {
        if steps::is_hidden(item) {
            return Vec::new();
        }
        let (body, status, title) = match words_of(item) {
            Some(body) => (body, steps::status_of(item), None),
            None => {
                let shown = steps::shown(item);
                (shown.body, shown.status, shown.title)
            }
        };
        let kind = body.kind();
        let mut out: Vec<EngineOutput> = self
            .outlived
            .begin_inside(helper, body, &item.item_id, title, now)
            .into_iter()
            .collect();
        let id = self
            .outlived
            .named(kind, &item.item_id)
            .map(|kept| kept.id.clone());
        if let (true, Some(id)) = (status.is_terminal(), id) {
            out.extend(self.outlived.complete(&id, status, now));
        }
        out
    }

    fn outlived_delta(&mut self, id: &ItemId, field: &str, chunk: &str) -> Vec<EngineOutput> {
        let is_command = self
            .outlived
            .get(id)
            .is_some_and(|item| matches!(item.body, ItemBody::Command { .. }));
        match (field, is_command) {
            ("output" | "visibleOutput", true) => {
                self.outlived.output(id, chunk).into_iter().collect()
            }
            ("text", false) => self
                .outlived
                .update(id, |item| item.push_text(chunk))
                .into_iter()
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Closes what a helper still asked, once it is over.
    fn helper_over(&mut self, helper: &ItemId, now: i64) -> Vec<EngineOutput> {
        let asked: Vec<RequestId> = self
            .pending
            .iter()
            .filter(|(_, pending)| match pending.card() {
                Card::Loose(item) => item.parent_id.as_ref() == Some(helper),
                Card::InTurn(_) => false,
            })
            .map(|(id, _)| id.clone())
            .collect();
        asked
            .iter()
            .flat_map(|request| self.drop_card(request, now))
            .collect()
    }

    fn background(&mut self) -> Option<EngineOutput> {
        let pending = self.outlived.pending();
        (pending != self.told_background).then(|| {
            self.told_background = pending;
            EngineOutput::BackgroundWork { pending }
        })
    }

    pub fn end_background(&mut self, now: i64) -> Vec<EngineOutput> {
        self.helpers.clear();
        self.revisions.clear();
        self.asking.clear();
        let loose: Vec<RequestId> = self
            .pending
            .iter()
            .filter(|(_, pending)| matches!(pending.card(), Card::Loose(_)))
            .map(|(id, _)| id.clone())
            .collect();
        let mut out: Vec<EngineOutput> = loose
            .iter()
            .flat_map(|request| self.drop_card(request, now))
            .collect();
        out.extend(self.outlived.settle(ItemStatus::Interrupted, now));
        out.extend(self.background());
        out
    }

    // What is told about the turn as a whole

    /// `/compact` is over once Muse says how it went. It tells no turn of its own for it.
    fn on_compacted(&mut self, item: &wire::Item, now: i64) -> Vec<EngineOutput> {
        let shown = steps::shown(item);
        let status = match (item.status.as_str(), item.outcome.as_deref()) {
            ("completed", None | Some("compacted")) => ItemStatus::Completed,
            ("completed", Some(_)) => ItemStatus::Failed,
            _ => shown.status,
        };
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let (id, begun) = turn.store.begin(
            shown.body,
            Some(NativeRef::Strong(item.item_id.clone())),
            None,
            now,
        );
        let mut out: Vec<EngineOutput> = begun.into_iter().collect();
        if !status.is_terminal() {
            return out;
        }
        out.extend(turn.store.complete(&id, status, now));
        let stop = turn.stop;
        let outcome = match status {
            ItemStatus::Completed => {
                self.compacted = true;
                TerminalOutcome::Completed
            }
            _ if stop == Some(Stop::Cancel) => TerminalOutcome::Cancelled,
            _ if stop.is_some() => TerminalOutcome::Interrupted,
            ItemStatus::Cancelled | ItemStatus::Interrupted => TerminalOutcome::Cancelled,
            _ => TerminalOutcome::Failed {
                failure: Failure::new(
                    FailureClass::ProviderError,
                    item.why().unwrap_or("Muse couldn't shorten this chat."),
                ),
            },
        };
        out.extend(self.end_turn(outcome, now));
        out
    }

    /// Muse had nothing to shorten, or wouldn't.
    pub fn not_compacted(&mut self, why: &str, now: i64) -> Vec<EngineOutput> {
        if !self.compacting() {
            return Vec::new();
        }
        let failure = Failure::new(FailureClass::ProviderError, why);
        self.end_turn(TerminalOutcome::Failed { failure }, now)
    }

    fn end_turn(&mut self, outcome: TerminalOutcome, now: i64) -> Vec<EngineOutput> {
        match self.turn.take() {
            Some(turn) => self.finish(turn, outcome, Disposition::Reusable, now),
            None => Vec::new(),
        }
    }

    fn told_usage(&mut self) -> Option<EngineOutput> {
        let (used, window) = self.context;
        let cost = self.cost;
        let turn = self.turn.as_mut()?;
        let usage = turn.usage.as_mut()?;
        usage.context_used = used;
        usage.context_window = window;
        usage.cost_usd = cost
            .zip(turn.cost_before)
            .map(|(now, before)| (now - before).max(0.0));
        Some(EngineOutput::UsageUpdated(*usage))
    }

    /// Muse tells what each call to the model used, and what the session cost so far.
    fn on_tokens(&mut self, params: &Value, now: i64) -> Vec<EngineOutput> {
        let run = params["turnId"].as_str().unwrap_or("");
        let cost = params["cumulative"]["cost"]["usd"]
            .as_f64()
            .filter(|cost| cost.is_finite() && *cost >= 0.0);
        let mine = self.turn.as_ref().is_some_and(|turn| turn.has(run));
        if let Some(turn) = self.turn.as_mut() {
            // The first sum of an old session holds all it cost before, which isn't this turn's.
            if turn.cost_before.is_none() || turn.cost_before > cost.or(turn.cost_before) {
                turn.cost_before = cost;
            }
        }
        self.cost = cost.or(self.cost);
        if !mine {
            return Vec::new();
        }
        let mut out: Vec<EngineOutput> = self.end_retry(now).into_iter().collect();
        if let Some(turn) = self.turn.as_mut() {
            add_usage(&mut turn.usage, &params["usage"]);
        }
        out.extend(self.told_usage());
        out
    }

    fn on_context(&mut self, params: &Value) -> Vec<EngineOutput> {
        self.context = (
            params["usedTokens"].as_u64(),
            params["windowTokens"].as_u64().or(self.context.1),
        );
        self.told_usage().into_iter().collect()
    }

    fn on_todos(&mut self, params: &Value, now: i64) -> Vec<EngineOutput> {
        let steps = steps::todo_steps(params);
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let body = ItemBody::TodoList {
            steps,
            explanation: None,
        };
        if let Some(id) = turn.todo.clone() {
            return turn
                .store
                .update(&id, now, |item| item.body = body)
                .into_iter()
                .collect();
        }
        if matches!(&body, ItemBody::TodoList { steps, .. } if steps.is_empty()) {
            return Vec::new();
        }
        let (id, begun) =
            turn.store
                .begin(body, Some(NativeRef::Weak("todo".to_owned())), None, now);
        turn.todo = Some(id);
        begun.into_iter().collect()
    }

    /// One row for all tries in a row, open until Muse goes on.
    fn on_retry(&mut self, params: &Value, now: i64) -> Vec<EngineOutput> {
        let run = params["turnId"].as_str().unwrap_or("");
        let Some(turn) = self.turn.as_mut().filter(|turn| turn.has(run)) else {
            return Vec::new();
        };
        let number = |key: &str| {
            params[key]
                .as_u64()
                .and_then(|number| u32::try_from(number).ok())
        };
        let words = match params["reason"].as_str().filter(|words| !words.is_empty()) {
            Some(words) => words.to_owned(),
            None => match (params["httpStatus"].as_i64(), params["errorKind"].as_str()) {
                (Some(status), _) => format!("The request to the model failed (HTTP {status})."),
                (None, Some(kind)) => format!("The request to the model failed ({kind})."),
                (None, None) => "The request to the model failed.".to_owned(),
            },
        };
        let body = ItemBody::Error {
            failure: Failure {
                retryable: Some(true),
                ..Failure::new(FailureClass::ProviderError, &words)
            },
            retry: Some(Retry {
                attempt: number("attempt").unwrap_or(1),
                // Muse counts the first try too.
                max_attempts: number("maxAttempts").map(|most| most.saturating_sub(1)),
                at_ms: params["retryDelayMs"]
                    .as_f64()
                    .map(|wait| now.saturating_add(wait.max(0.0) as i64)),
            }),
        };
        if let Some(id) = turn.retry.clone() {
            return turn
                .store
                .update(&id, now, |item| item.body = body)
                .into_iter()
                .collect();
        }
        let (id, begun) = turn.store.begin(body, None, None, now);
        turn.retry = Some(id);
        begun.into_iter().collect()
    }

    fn end_retry(&mut self, now: i64) -> Option<EngineOutput> {
        let turn = self.turn.as_mut()?;
        let id = turn.retry.take()?;
        turn.store.complete(&id, ItemStatus::Completed, now)
    }

    fn waiting(&mut self, request: &RequestId) -> Option<EngineOutput> {
        let turn = self.turn.as_mut()?;
        turn.record.status = TurnStatus::Waiting;
        turn.record.waiting_on = Some(request.clone());
        self.turn_record()
    }

    fn resumed(&mut self) -> Option<EngineOutput> {
        let turn = self.turn.as_mut()?;
        if turn.record.status != TurnStatus::Waiting {
            return None;
        }
        let open = self
            .pending
            .iter()
            .find(|(_, pending)| matches!(pending.card(), Card::InTurn(_)))
            .map(|(id, _)| id.clone());
        if open.is_none() {
            turn.record.status = TurnStatus::Running;
        }
        turn.record.waiting_on = open;
        self.turn_record()
    }

    // Approvals and questions

    fn ask_context(&self, wanted: &Wanted) -> AskContext {
        AskContext {
            engine: EngineKind::MUSE,
            thread: self.thread.clone(),
            kind: wanted.kind,
            rule: wanted.rule.clone(),
        }
    }

    fn on_approval(&mut self, told: wire::Approval, now: i64) -> Vec<Effect> {
        if told.approval_id.is_empty() {
            return self.lost_track();
        }
        let wanted = asks::wanted(&told);
        let id = told.approval_id.clone();
        if self
            .asking
            .get(&id)
            .is_some_and(|kept| part(&kept.told) == part(&told))
        {
            return Vec::new();
        }
        self.asking.insert(
            id.clone(),
            Asking {
                told,
                wanted,
                answered: None,
                allowed: None,
                wall: None,
            },
        );
        self.ask_about(&id, now)
    }

    /// Muse tells how far an approval is, and which part of it needs an answer next.
    fn on_approval_updated(&mut self, params: &Value, now: i64) -> Vec<Effect> {
        let id = params["approvalId"].as_str().unwrap_or("").to_owned();
        let Some(asking) = self.asking.get_mut(&id) else {
            return Vec::new();
        };
        let mut told = asking.told.clone();
        if params["subject"].is_object() {
            told.subject = params["subject"].clone();
        }
        if let Some(choices) = wire::read::<Vec<wire::Choice>>(&params["availableChoices"]) {
            told.available_choices = choices;
        }
        if params["currentRequirementId"].is_object() {
            told.current_requirement_id = params["currentRequirementId"].clone();
        }
        for (field, value) in [
            (&mut told.protected_write, &params["protectedWrite"]),
            (&mut told.judge_escalated, &params["judgeEscalated"]),
        ] {
            *field = value.as_bool().unwrap_or(*field);
        }
        let before = part(&asking.told);
        let unchanged = asks::same_thing(&asking.told, &told);
        asking.wanted = asks::wanted(&told);
        asking.told = told;
        if asking.answered.as_ref() == Some(&asking.told.current_requirement_id) {
            return Vec::new();
        }
        if before == part(&asking.told) && unchanged {
            return Vec::new();
        }
        let mut out = outs(self.close_part(&before, now));
        out.extend(self.ask_about(&id, now));
        out
    }

    /// Finds out who decides: an answer already given, a rule, the mode, or the person.
    fn ask_about(&mut self, id: &str, now: i64) -> Vec<Effect> {
        let Some(asking) = self.asking.get(id) else {
            return Vec::new();
        };
        // The person or the gate saw the whole command. Its other parts are the same command.
        let covered = asking
            .allowed
            .as_ref()
            .is_some_and(|allowed| asks::same_thing(allowed, &asking.told));
        let granted = !asking.wanted.person_only
            && self
                .grants
                .find(&self.ask_context(&asking.wanted))
                .is_some();
        let wanted = &asking.wanted;
        let plain = crate::engine::guard::gate::may_skip(wanted.kind, &wanted.tool, &wanted.call);
        if covered || (granted && plain) {
            return self.decide(id, true, now);
        }
        let turn = self
            .helper_of(&asking.told)
            .and_then(|helper| self.outlived.get(&helper))
            .map(|helper| helper.turn_id.clone())
            .or_else(|| self.turn_open().cloned())
            .or_else(|| self.last.as_ref().map(|last| last.0.clone()));
        let Some(turn) = turn else {
            return self.decide(id, false, now);
        };
        let ask = GateAsk {
            engine: EngineKind::MUSE,
            thread: self.thread.clone(),
            turn,
            kind: asking.wanted.kind,
            tool: asking.wanted.tool.clone(),
            input: asking.wanted.call.clone(),
            rule: asking.wanted.rule.clone(),
            plan_approved: false,
        };
        vec![Effect::Gate {
            native: part(&asking.told),
            call: asking.wanted.call.clone(),
            person_only: asking.wanted.person_only,
            ask: Box::new(ask),
            granted,
        }]
    }

    /// Tells Muse yes, this once, or no.
    fn decide(&mut self, id: &str, allow: bool, now: i64) -> Vec<Effect> {
        let Some(asking) = self.asking.get_mut(id) else {
            return Vec::new();
        };
        asking.answered = Some(asking.told.current_requirement_id.clone());
        let choices = &asking.told.available_choices;
        let yes = if allow {
            asks::allow_choice(choices)
        } else {
            None
        };
        let refused_anyway = allow && yes.is_none();
        let Some(choice) = yes.or_else(|| asks::refuse_choice(choices)) else {
            return vec![Effect::StopTurn];
        };
        let params = json!({
            "approvalId": asking.told.approval_id,
            "requirementId": asking.told.current_requirement_id,
            "choiceId": choice,
        });
        asking.allowed = (allow && !refused_anyway).then(|| asking.told.clone());
        let mut out = vec![Effect::Tell {
            method: "approval/decide",
            params,
        }];
        if refused_anyway {
            out.extend(outs(self.warn(NOT_ONCE.to_owned(), now)));
        }
        out
    }

    fn id_of_part(&self, native: &str) -> Option<String> {
        self.asking
            .iter()
            .find(|(_, asking)| {
                part(&asking.told) == native
                    && asking.answered.as_ref() != Some(&asking.told.current_requirement_id)
            })
            .map(|(id, _)| id.clone())
    }

    pub fn gate_result(&mut self, native: &str, verdict: GateVerdict, now: i64) -> Vec<Effect> {
        let Some(id) = self.id_of_part(native) else {
            return Vec::new();
        };
        match verdict {
            GateVerdict::Allow => self.decide(&id, true, now),
            GateVerdict::Deny(why) => {
                let mut out = self.decide(&id, false, now);
                if !why.trim().is_empty() {
                    out.push(Effect::Steer { text: why });
                }
                out
            }
            GateVerdict::Ask => self.show_approval(&id, native, now),
            GateVerdict::Hold(why) => {
                // Nothing of this lasts: no saved yes answers it, and none is kept.
                if let Some(asking) = self.asking.get_mut(&id) {
                    asking.wanted.person_only = true;
                    asking.wall = Some(why);
                }
                self.show_approval(&id, native, now)
            }
        }
    }

    /// The step that shows the helper which asks, if one does.
    fn helper_of(&self, told: &wire::Approval) -> Option<ItemId> {
        let origin = told.subagent_origin.as_ref()?;
        let named = |native: &str| {
            self.outlived_id(native).or_else(|| {
                let turn = self.turn.as_ref()?;
                turn.ids
                    .get(native)
                    .or_else(|| turn.store.id_for_native("subagent", native))
                    .cloned()
            })
        };
        origin
            .child_session_id
            .as_deref()
            .into_iter()
            .chain(told.turn_id.as_deref())
            .find_map(|session| named(self.helpers.get(session)?))
            .or_else(|| {
                origin
                    .child_session_id
                    .as_deref()
                    .into_iter()
                    .chain([origin.subagent_id.as_str()])
                    .find_map(named)
            })
    }

    /// Puts up a card: in the open turn, or in the turn of the helper that asks when that one is over.
    fn card(
        &mut self,
        native: &str,
        helper: Option<ItemId>,
        now: i64,
        body: impl FnOnce(RequestId) -> ItemBody,
    ) -> Option<(RequestId, Card, Vec<EngineOutput>)> {
        let over = helper
            .as_ref()
            .and_then(|helper| self.outlived.get(helper))
            .map(|helper| helper.turn_id.clone());
        let name = NativeRef::Strong(native.to_owned());
        if let (None, Some(turn)) = (&over, self.turn.as_mut()) {
            let request = derive_request_id(&turn.record.turn_id, Some(native), 0);
            let (id, begun) = turn
                .store
                .begin(body(request.clone()), Some(name), helper, now);
            let out = begun.into_iter().collect();
            return Some((request, Card::InTurn(id), out));
        }
        let turn = over.or_else(|| self.last.as_ref().map(|last| last.0.clone()))?;
        let request = derive_request_id(&turn, Some(native), 0);
        let body = body(request.clone());
        let mut item = Item::new(
            derive_item_id(&turn, body.kind(), Some(native), 0),
            self.thread.clone(),
            turn,
            0,
            body,
        );
        item.parent_id = helper;
        item.native = Some(name);
        item.started_at_ms = Some(now);
        let out = vec![upsert(&item)];
        Some((request, Card::Loose(Box::new(item)), out))
    }

    fn show_approval(&mut self, id: &str, native: &str, now: i64) -> Vec<Effect> {
        let Some(asking) = self.asking.get(id) else {
            return Vec::new();
        };
        let wanted = asking.wanted.clone();
        let wall = asking.wall.clone();
        let helper = self.helper_of(&asking.told);
        let target = asking.told.item_id.as_deref().and_then(|item| {
            let turn = self.turn.as_ref()?;
            turn.ids.get(item).cloned()
        });
        let shown = self.card(native, helper, now, |request_id| {
            ItemBody::ApprovalRequest {
                request_id,
                kind: wanted.kind,
                prompt: wanted.prompt,
                options: match &wall {
                    Some(_) => once_only_options(),
                    None => Vec::new(),
                },
                reason: wall.or(wanted.reason),
                target_item: target,
                action: wanted.action,
                answer: None,
            }
        });
        let Some((request, card, mut out)) = shown else {
            return self.decide(id, false, now);
        };
        if matches!(card, Card::InTurn(_)) {
            out.extend(self.waiting(&request));
        }
        self.pending.insert(
            request,
            Pending::Approval {
                native: native.to_owned(),
                card,
            },
        );
        outs(out)
    }

    fn on_question(&mut self, asked: wire::UserInput, now: i64) -> Vec<Effect> {
        let known = self.pending.values().any(|pending| {
            matches!(pending, Pending::Question { asked: kept, .. } if kept.user_input_id == asked.user_input_id)
        });
        if known {
            return Vec::new();
        }
        if asked.user_input_id.is_empty() || asked.questions.is_empty() {
            return self.lost_track();
        }
        let questions = asks::questions(&asked);
        let shown = self.card(&asked.user_input_id, None, now, |request_id| {
            ItemBody::InputRequest {
                request_id,
                questions,
                answers: None,
                by_user: None,
            }
        });
        let Some((request, card, mut out)) = shown else {
            return self.lost_track();
        };
        if matches!(card, Card::InTurn(_)) {
            out.extend(self.waiting(&request));
        }
        self.pending
            .insert(request, Pending::Question { asked, card });
        outs(out)
    }

    fn change_card(
        &mut self,
        card: &Card,
        now: i64,
        change: impl FnOnce(&mut Item),
    ) -> Option<EngineOutput> {
        match card {
            Card::InTurn(id) => self.turn.as_mut()?.store.update(id, now, change),
            Card::Loose(item) => {
                let mut item = item.clone();
                change(&mut item);
                Some(upsert(&item))
            }
        }
    }

    /// Takes a card away that nobody needs to answer any more.
    fn drop_card(&mut self, request: &RequestId, now: i64) -> Vec<EngineOutput> {
        let Some(pending) = self.pending.remove(request) else {
            return Vec::new();
        };
        let mut out: Vec<EngineOutput> = self
            .change_card(pending.card(), now, |item| {
                item.finish(ItemStatus::Cancelled, now)
            })
            .into_iter()
            .collect();
        out.extend(self.resumed());
        out
    }

    fn close_part(&mut self, native: &str, now: i64) -> Vec<EngineOutput> {
        let open = self
            .pending
            .iter()
            .find(|(_, pending)| {
                matches!(pending, Pending::Approval { native: kept, .. } if kept == native)
            })
            .map(|(id, _)| id.clone());
        match open {
            Some(request) => self.drop_card(&request, now),
            None => Vec::new(),
        }
    }

    fn approval_over(&mut self, id: &str, now: i64) -> Vec<EngineOutput> {
        match self.asking.remove(id) {
            Some(asking) => self.close_part(&part(&asking.told), now),
            None => Vec::new(),
        }
    }

    fn question_over(&mut self, id: &str, now: i64) -> Vec<EngineOutput> {
        let open = self
            .pending
            .iter()
            .find(|(_, pending)| {
                matches!(pending, Pending::Question { asked, .. } if asked.user_input_id == id)
            })
            .map(|(id, _)| id.clone());
        match open {
            Some(request) => self.drop_card(&request, now),
            None => Vec::new(),
        }
    }

    pub fn answer(
        &mut self,
        request: &RequestId,
        answer: RequestAnswer,
        by: &str,
        now: i64,
    ) -> Result<Vec<Effect>, &'static str> {
        let pending = self.pending.get(request).cloned().ok_or("unknown")?;
        let mut out = Vec::new();
        match (&pending, answer) {
            (Pending::Approval { native, card }, RequestAnswer::Approval(decision)) => {
                let id = self.id_of_part(native).ok_or("unknown")?;
                let asking = &self.asking[&id];
                let decision = match &asking.wall {
                    Some(_) => only_once(decision),
                    None => decision,
                };
                let context = self.ask_context(&asking.wanted);
                let keeps = !asking.wanted.person_only;
                out.extend(self.decide(&id, decision.allows(), now));
                if let Some(grant) = keeps
                    .then(|| self.grants.record(&context, &decision, now))
                    .flatten()
                {
                    if decision == ApprovalDecision::AllowAlways {
                        out.push(Effect::Granted(grant));
                    }
                }
                if decision == ApprovalDecision::Cancel {
                    self.set_stop(Stop::Cancel);
                    out.push(Effect::StopTurn);
                }
                if let Some(note) = decision.note().filter(|note| !note.trim().is_empty()) {
                    out.push(Effect::Steer {
                        text: declined_message(Some(note)),
                    });
                }
                let given = ApprovalAnswer {
                    decision,
                    by_user: by.to_owned(),
                    at_ms: now,
                };
                out.extend(
                    self.change_card(card, now, |item| {
                        if let ItemBody::ApprovalRequest { answer, .. } = &mut item.body {
                            *answer = Some(given);
                        }
                        item.finish(ItemStatus::Completed, now);
                    })
                    .map(Effect::Out),
                );
            }
            (Pending::Question { asked, card }, RequestAnswer::Input(given)) => {
                out.push(Effect::Tell {
                    method: "userInput/answer",
                    params: json!({
                        "userInputId": asked.user_input_id,
                        "answers": asks::answers(asked, &given)?,
                    }),
                });
                out.extend(
                    self.change_card(card, now, |item| {
                        if let ItemBody::InputRequest {
                            answers, by_user, ..
                        } = &mut item.body
                        {
                            *answers = Some(given);
                            *by_user = Some(by.to_owned());
                        }
                        item.finish(ItemStatus::Completed, now);
                    })
                    .map(Effect::Out),
                );
            }
            // Muse takes no empty answer, so not answering ends the turn.
            (Pending::Question { card, .. }, RequestAnswer::Approval(decision))
                if !decision.allows() =>
            {
                self.set_stop(Stop::Cancel);
                out.push(Effect::StopTurn);
                out.extend(
                    self.change_card(card, now, |item| item.finish(ItemStatus::Cancelled, now))
                        .map(Effect::Out),
                );
            }
            _ => return Err("mismatch"),
        }
        self.pending.remove(request);
        out.extend(self.resumed().map(Effect::Out));
        Ok(out)
    }

    // The end of a turn

    fn finish(
        &mut self,
        mut turn: Turn,
        outcome: TerminalOutcome,
        disposition: Disposition,
        now: i64,
    ) -> Vec<EngineOutput> {
        let turn_id = turn.record.turn_id.clone();
        let mut out = Vec::new();
        if outcome == TerminalOutcome::Completed && disposition == Disposition::Reusable {
            self.outlived.take_from(&mut turn.store, |item| {
                matches!(item.body, ItemBody::Subagent { .. })
            });
        }
        // A helper that goes on may still wait for its answer.
        let mut dropped = Vec::new();
        let mut kept = HashSet::new();
        for (request, pending) in &mut self.pending {
            let Card::InTurn(id) = pending.card().clone() else {
                continue;
            };
            let item = turn.store.get(&id).filter(|item| {
                item.parent_id
                    .as_ref()
                    .is_some_and(|parent| self.outlived.get(parent).is_some())
            });
            match item {
                Some(item) => {
                    kept.insert(id);
                    *pending.card_mut() = Card::Loose(Box::new(item.clone()));
                }
                None => dropped.push(request.clone()),
            }
        }
        for request in dropped {
            self.pending.remove(&request);
        }
        let over: Vec<String> = self
            .asking
            .iter()
            .filter(|(_, asking)| {
                self.helper_of(&asking.told)
                    .is_none_or(|helper| self.outlived.get(&helper).is_none())
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in over {
            self.asking.remove(&id);
        }
        let open: Vec<ItemId> = turn
            .store
            .items()
            .iter()
            .filter(|item| {
                !item.status.is_terminal()
                    && !kept.contains(&item.id)
                    && self.outlived.get(&item.id).is_none()
            })
            .map(|item| item.id.clone())
            .collect();
        for id in open {
            out.extend(turn.store.update(&id, now, |item| {
                item.settle(outcome.item_status(), now);
            }));
        }
        let outlived = &self.outlived;
        self.revisions.retain(|native, _| {
            outlived.named("subagent", native).is_some()
                || turn.store.id_for_native("subagent", native).is_some()
        });
        self.helpers
            .retain(|_, helper| outlived.named("subagent", helper).is_some());
        out.extend(self.background());
        let prompt_dropped = turn.prompt_pending
            && matches!(
                outcome,
                TerminalOutcome::Interrupted | TerminalOutcome::Cancelled
            );
        turn.record.status = outcome.turn_status();
        turn.record.ended_at_ms = Some(now);
        turn.record.waiting_on = None;
        turn.record.usage = turn.usage;
        out.push(EngineOutput::TurnUpdated(turn.record.clone()));
        out.push(EngineOutput::Terminal(TurnTerminal {
            thread_id: self.thread.clone(),
            turn_id,
            outcome,
            disposition,
            prompt_dropped,
        }));
        out
    }

    pub fn process_ended(&mut self, now: i64) -> Vec<EngineOutput> {
        let mut out = self.end_background(now);
        let fault = self.fault.take();
        let Some(turn) = self.turn.take() else {
            return out;
        };
        let outcome = match turn.stop {
            Some(Stop::Cancel) => TerminalOutcome::Cancelled,
            Some(Stop::Interrupt | Stop::Force) => TerminalOutcome::Interrupted,
            None => TerminalOutcome::Failed {
                failure: Failure::new(
                    FailureClass::TransportError,
                    fault.unwrap_or(STOPPED_BEFORE_ANSWER),
                ),
            },
        };
        out.extend(self.finish(turn, outcome, Disposition::Broken, now));
        out
    }

    pub fn failed_to_start(&mut self, failure: Failure, now: i64) -> Vec<EngineOutput> {
        self.end_turn(TerminalOutcome::Failed { failure }, now)
    }
}

/// What an agent says or thinks, or `None` for every other step.
fn words_of(item: &wire::Item) -> Option<ItemBody> {
    let streaming = item.is_open();
    match item.kind.as_str() {
        "agentMessage" => Some(ItemBody::AssistantMessage {
            text: item.text.clone().unwrap_or_default(),
            streaming,
        }),
        "reasoning" => Some(ItemBody::Reasoning {
            text: match &item.summary {
                Some(parts) => parts
                    .iter()
                    .filter(|part| !part.trim().is_empty())
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n\n"),
                None => item.text.clone().unwrap_or_default(),
            },
            streaming,
        }),
        _ => None,
    }
}

#[cfg(test)]
#[path = "translate_tests.rs"]
mod tests;
