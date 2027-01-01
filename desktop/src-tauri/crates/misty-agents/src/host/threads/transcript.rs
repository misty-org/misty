//! Turns what an agent reports into the turn its thread keeps: the message, the reply as it was written, and the last
//! state of every step. The worker saves it, and every window and device shows it.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::{json, Value};

use super::ticket::{State, Ticket};
use crate::engine::items::{InputIntent, Item, ItemBody, ItemStatus, PlanReviewState};
use crate::engine::output::{DeltaField, EngineOutput, TerminalOutcome};

/// Runs that look at other apps on the screen. What they saw is never saved.
const ON_SCREEN: &str = "buddy-";

struct Event {
    kind: &'static str,
    at: String,
    payload: Value,
    /// A later report of the same step takes this one's place.
    step: Option<String>,
}

pub(crate) struct Transcript {
    run: Value,
    events: Vec<Event>,
    steps: HashMap<String, usize>,
    /// How much of each message and thought is written already.
    written: HashMap<String, usize>,
    /// The reply's newest message. The next one starts a new paragraph.
    message: Option<String>,
    /// The words of each message in the reply. An agent can take one back.
    drafts: HashMap<String, String>,
    /// Messages of agents inside this one, which aren't part of its reply.
    nested: HashSet<String>,
    waits_for: HashSet<String>,
    model: Option<String>,
    on_screen: bool,
    human: String,
    reply: String,
    ended: Option<State>,
    /// The agent's plans, and whether each still waits for an answer.
    plans: HashMap<String, bool>,
    said: Said,
}

/// Everything the agent said in this turn, for a window that opens in the middle of it. A step that changed many times
/// is only there as it is now.
#[derive(Default)]
struct Said {
    /// Each with its number. Misty's own steps have none.
    kept: Vec<Option<(u64, String)>>,
    /// Where each step is, and what was added to it since.
    steps: HashMap<String, (usize, Vec<usize>)>,
}

impl Said {
    fn add(&mut self, seq: u64, output: &EngineOutput, raw: String) {
        match output {
            EngineOutput::ItemUpserted(item) => {
                let next = self.kept.len();
                if let Some((at, added)) = self.steps.get_mut(item.id.as_str()) {
                    for later in added.drain(..) {
                        self.kept[later] = None;
                    }
                    self.kept[*at] = Some((seq, raw));
                    return;
                }
                self.steps
                    .insert(item.id.as_str().to_owned(), (next, Vec::new()));
            }
            EngineOutput::ItemDelta(delta) => {
                let next = self.kept.len();
                let Some((_, added)) = self.steps.get_mut(delta.item_id.as_str()) else {
                    return;
                };
                added.push(next);
            }
            _ => {}
        }
        self.kept.push(Some((seq, raw)));
    }
}

fn iso(at_ms: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(at_ms)
        .unwrap_or_else(Utc::now)
        .to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn known_kind(kind: &str) -> Option<&'static str> {
    [
        "accepted",
        "running",
        "text_delta",
        "reasoning_delta",
        "item",
        "usage",
        "approval_request",
        "approval_decision",
        "completed",
        "failed",
        "canceled",
    ]
    .into_iter()
    .find(|known| *known == kind)
}

/// Whether the item is kept whole, as one step that later reports replace.
fn is_step(body: &ItemBody) -> bool {
    match body {
        ItemBody::UserMessage { intent, .. } => matches!(
            intent,
            InputIntent::Steer | InputIntent::PromotedQueuedToSteer
        ),
        ItemBody::AssistantMessage { .. }
        | ItemBody::Reasoning { .. }
        | ItemBody::ApprovalRequest { .. }
        | ItemBody::InterruptRequest { .. }
        | ItemBody::SecretCard { .. } => false,
        _ => true,
    }
}

/// A saved turn with the end of a step that went on after it. None when the turn has no such step open, and no helper
/// the step belongs to.
pub(crate) fn with_ended_step(document: &str, item: &Item) -> Option<String> {
    let mut document: Value = serde_json::from_str(document).ok()?;
    let whole = serde_json::to_value(item).ok()?;
    let next = document["nextSeq"].clone();
    let events = document["events"].as_array_mut()?;
    let place = |id: &str| {
        events.iter().position(|event| {
            event["kind"] == "item" && event["payload"]["item"]["id"].as_str() == Some(id)
        })
    };
    match (
        place(item.id.as_str()),
        item.parent_id.as_ref().and_then(|id| place(id.as_str())),
    ) {
        (Some(at), _) => {
            let step = &mut events[at]["payload"]["item"];
            if !is_open(step) {
                return None;
            }
            *step = whole;
        }
        (None, Some(helper)) => {
            let mut event = events[helper].clone();
            event["seq"] = next.clone();
            event["timestamp"] = json!(now());
            event["payload"] = json!({ "item": whole });
            events.push(event);
            document["nextSeq"] = json!(next.as_u64()? + 1);
        }
        (None, None) => return None,
    }
    Some(document.to_string())
}

fn is_open(step: &Value) -> bool {
    matches!(
        step["status"].as_str(),
        Some("pending" | "running" | "waiting")
    )
}

/// Says of a step that nobody will hear its end.
fn cut_off(step: &mut Value) -> bool {
    let open = is_open(step);
    if open {
        step["status"] = json!("interrupted");
        step["completedAtMs"] = json!(Utc::now().timestamp_millis());
    }
    open
}

/// A saved turn whose agent's program is gone, with everything in it that was still going on. None when nothing was.
pub(crate) fn with_steps_cut_off(document: &str) -> Option<String> {
    let mut document: Value = serde_json::from_str(document).ok()?;
    let mut changed = false;
    for event in document["events"].as_array_mut()? {
        if event["kind"] == "item" {
            changed |= cut_off(&mut event["payload"]["item"]);
        }
    }
    changed.then(|| document.to_string())
}

impl Transcript {
    pub(crate) fn new(ticket: &Ticket) -> Self {
        let mut run = json!({
            "id": ticket.id,
            "owner_user_id": ticket.account,
            "session_id": ticket.thread,
            "device_id": ticket.device,
            "prompt": ticket.work.shown,
            "created_at": iso(ticket.started_at.unwrap_or(ticket.created_at)),
            "engine": ticket.engine,
            "started_by": ticket.started_by,
            "written_by": ticket.written_by,
        });
        if ticket.written_by.agent.is_some() {
            run["actor_kind"] = json!("bot");
        }
        if ticket.work.by_itself {
            run["by_itself"] = json!(true);
        }
        if !ticket.work.files.is_null() {
            run["files"] = ticket.work.files.clone();
        }
        let mut transcript = Self {
            run,
            events: Vec::new(),
            steps: HashMap::new(),
            written: HashMap::new(),
            message: None,
            drafts: HashMap::new(),
            nested: HashSet::new(),
            waits_for: HashSet::new(),
            model: Some(ticket.setup.run.model.clone()).filter(|model| !model.is_empty()),
            on_screen: ticket.id.starts_with(ON_SCREEN),
            human: ticket.account.clone(),
            reply: String::new(),
            ended: None,
            plans: HashMap::new(),
            said: Said::default(),
        };
        transcript.push("accepted", json!({}));
        transcript
    }

    /// The turn as it is saved.
    pub(crate) fn document(&self) -> String {
        let events: Vec<Value> = self
            .events
            .iter()
            .enumerate()
            .map(|(at, event)| {
                json!({
                    "run_id": self.run["id"],
                    "seq": at + 1,
                    "kind": event.kind,
                    "timestamp": event.at,
                    "payload": event.payload,
                })
            })
            .collect();
        json!({
            "run": self.run,
            "events": events,
            "nextSeq": self.events.len() + 1,
            "status": self.state().of_turn(),
        })
        .to_string()
    }

    pub(crate) fn state(&self) -> State {
        match self.ended {
            Some(state) => state,
            None if self.waits_for.is_empty() => State::Running,
            None => State::NeedsYou,
        }
    }

    /// The agent's whole reply.
    pub(crate) fn reply(&self) -> &str {
        &self.reply
    }

    /// The last message of the reply, without what the agent said on the way.
    pub(crate) fn last_message(&self) -> &str {
        self.message
            .as_ref()
            .and_then(|item| self.drafts.get(item))
            .map_or(self.reply.as_str(), String::as_str)
    }

    /// Why the turn failed.
    pub(crate) fn failure(&self) -> &str {
        self.events
            .iter()
            .rev()
            .find(|event| event.kind == "failed")
            .and_then(|event| event.payload["error"].as_str())
            .unwrap_or("its agent failed.")
    }

    fn push(&mut self, kind: &'static str, payload: Value) {
        self.events.push(Event {
            kind,
            at: now(),
            payload,
            step: None,
        });
    }

    fn put(&mut self, kind: &'static str, step: String, payload: Value) {
        if let Some(event) = self
            .steps
            .get(&step)
            .and_then(|at| self.events.get_mut(*at))
        {
            event.payload = payload;
            return;
        }
        self.steps.insert(step.clone(), self.events.len());
        self.events.push(Event {
            kind,
            at: now(),
            payload,
            step: Some(step),
        });
    }

    fn write(&mut self, kind: &'static str, item: Option<&str>, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(last) = self.events.last_mut() {
            if last.step.is_none() && last.kind == kind && last.payload["item_id"].as_str() == item
            {
                if let Some(Value::String(written)) = last.payload.get_mut("delta") {
                    written.push_str(text);
                    return;
                }
            }
        }
        let payload = match item {
            Some(item) => json!({ "item_id": item, "delta": text }),
            None => json!({ "delta": text }),
        };
        self.push(kind, payload);
    }

    fn say(&mut self, item: &str, text: &str) {
        if text.is_empty() || self.nested.contains(item) {
            return;
        }
        *self.written.entry(item.to_owned()).or_default() += text.len();
        let next = self.message.as_deref() != Some(item);
        let apart = next && !self.reply.is_empty() && !self.reply.ends_with("\n\n");
        self.message = Some(item.to_owned());
        self.drafts
            .entry(item.to_owned())
            .or_default()
            .push_str(text);
        let text = if apart {
            format!("\n\n{text}")
        } else {
            text.to_owned()
        };
        self.reply.push_str(&text);
        self.write("text_delta", None, &text);
    }

    /// The agent started this message over in another one.
    fn unsay(&mut self, item: &str) {
        let Some(draft) = self.drafts.remove(item) else {
            return;
        };
        let Some(from) = self.reply.rfind(&draft) else {
            return;
        };
        let to = from + draft.len();
        self.reply.replace_range(from..to, "");
        let mut at = 0;
        for event in &mut self.events {
            if event.kind != "text_delta" {
                continue;
            }
            let Some(Value::String(said)) = event.payload.get_mut("delta") else {
                continue;
            };
            let (start, end) = (at, at + said.len());
            at = end;
            if start < to && from < end {
                said.replace_range(from.max(start) - start..to.min(end) - start, "");
            }
        }
    }

    fn think(&mut self, item: &str, text: &str) {
        if self.nested.contains(item) {
            return;
        }
        *self.written.entry(item.to_owned()).or_default() += text.len();
        self.write("reasoning_delta", Some(item), text);
    }

    /// What a whole message adds to the parts of it that came before.
    fn rest<'t>(&self, item: &str, text: &'t str) -> &'t str {
        let written = self.written.get(item).copied().unwrap_or_default();
        text.get(written..).unwrap_or_default()
    }

    /// Keeps the words of an agent inside this one whole, with that agent and apart from the reply.
    fn hear_inside(&mut self, item: &Item) -> bool {
        self.nested.insert(item.id.as_str().to_owned());
        let whole = json!({ "item": item });
        self.put("item", item.id.as_str().to_owned(), whole);
        item.status.is_terminal()
    }

    /// Adds one report. True when it should be saved at once: the state changed, or a step ended.
    pub(crate) fn hear(&mut self, seq: u64, output: &EngineOutput, raw: String) -> bool {
        self.said.add(seq, output, raw);
        let before = self.state();
        let mut matters = false;
        match output {
            EngineOutput::ItemDelta(delta) => match delta.field {
                DeltaField::Text => self.say(delta.item_id.as_str(), &delta.chunk),
                DeltaField::Reasoning => self.think(delta.item_id.as_str(), &delta.chunk),
                _ => {}
            },
            EngineOutput::ItemUpserted(item) => matters = self.item(item),
            EngineOutput::SessionUpdated(record) => {
                if record.model.is_some() {
                    self.model.clone_from(&record.model);
                }
            }
            EngineOutput::UsageUpdated(usage) => {
                self.put("usage", "usage".to_owned(), json!({ "usage": usage }));
            }
            // A turn that already ended goes on, for example after work in the background.
            EngineOutput::TurnUpdated(record) if !record.status.is_terminal() => {
                let began = self.events.iter().any(|event| event.kind == "running");
                if self.ended.take().is_some() || !began {
                    self.push("running", json!({}));
                }
            }
            EngineOutput::Terminal(end) => {
                match &end.outcome {
                    TerminalOutcome::Completed => self.end(State::Done, ""),
                    TerminalOutcome::Failed { failure } => {
                        self.end(State::Failed, &failure.message);
                    }
                    TerminalOutcome::Interrupted | TerminalOutcome::Cancelled => {
                        self.end(State::Stopped, "");
                    }
                }
                matters = true;
            }
            _ => {}
        }
        matters || self.state() != before
    }

    fn item(&mut self, item: &Item) -> bool {
        let id = item.id.as_str();
        match &item.body {
            ItemBody::AssistantMessage { text, .. } => {
                if item.parent_id.is_some() {
                    return self.hear_inside(item);
                }
                if text.is_empty() && item.status == ItemStatus::Cancelled {
                    self.unsay(id);
                    return true;
                }
                let rest = self.rest(id, text).to_owned();
                self.say(id, &rest);
                false
            }
            ItemBody::Reasoning { text, .. } => {
                if item.parent_id.is_some() {
                    return self.hear_inside(item);
                }
                let rest = self.rest(id, text).to_owned();
                self.think(id, &rest);
                false
            }
            ItemBody::ApprovalRequest {
                request_id,
                kind,
                prompt,
                answer,
                ..
            } => {
                let request = request_id.to_string();
                match answer {
                    None if !item.status.is_terminal() => {
                        self.waits_for.insert(request.clone());
                        self.put(
                            "approval_request",
                            format!("ask {request}"),
                            json!({
                                "approval_id": request,
                                "tool": kind,
                                "summary": prompt,
                                "owner_user_id": self.human,
                            }),
                        );
                    }
                    None => {
                        self.waits_for.remove(&request);
                    }
                    Some(answer) => {
                        self.waits_for.remove(&request);
                        self.put(
                            "approval_decision",
                            format!("answer {request}"),
                            json!({
                                "approval_id": request,
                                "decision": answer.decision,
                                "actor_user_id": if answer.by_user.is_empty() { &self.human } else { &answer.by_user },
                            }),
                        );
                    }
                }
                true
            }
            body if is_step(body) => {
                match body {
                    ItemBody::InputRequest { request_id, .. } => {
                        let request = request_id.to_string();
                        // The agent goes on without an answer to some questions.
                        if item.status == ItemStatus::Waiting {
                            self.waits_for.insert(request);
                        } else {
                            self.waits_for.remove(&request);
                        }
                    }
                    ItemBody::ProposedPlan { review, .. } => {
                        let plan = format!("plan {id}");
                        let waits = matches!(review, PlanReviewState::Waiting { .. });
                        self.plans.insert(id.to_owned(), waits);
                        if waits {
                            self.waits_for.insert(plan);
                        } else {
                            self.waits_for.remove(&plan);
                        }
                    }
                    _ => {}
                }
                let mut whole = serde_json::to_value(item).unwrap_or_default();
                if self.on_screen && whole["type"] == "tool" {
                    whole["output"] = Value::Null;
                    whole["pictures"] = json!([]);
                }
                self.put("item", id.to_owned(), json!({ "item": whole }));
                item.status.is_terminal()
            }
            _ => false,
        }
    }

    /// The agent's program closed, so what still went on after the turn is over too. True when there was something.
    pub(crate) fn cut_off_steps(&mut self) -> bool {
        let mut changed = false;
        for event in &mut self.events {
            if event.kind == "item" {
                changed |= cut_off(&mut event.payload["item"]);
            }
        }
        changed
    }

    /// Whether the agent ended its turn with a plan nobody has answered.
    pub(crate) fn has_waiting_plan(&self) -> bool {
        self.plans.values().any(|waits| *waits)
    }

    /// Puts back a reply that is known only from the agent's own session.
    pub(crate) fn restore(&mut self, reply: &str) {
        self.say("restored", reply);
    }

    /// Goes on from a saved turn, to add its end.
    pub(crate) fn read(ticket: &Ticket, document: &str) -> Option<Self> {
        let document: Value = serde_json::from_str(document).ok()?;
        let mut transcript = Self::new(ticket);
        transcript.run = document["run"].clone();
        transcript.events = document["events"]
            .as_array()?
            .iter()
            .filter_map(|event| {
                Some(Event {
                    kind: known_kind(event["kind"].as_str()?)?,
                    at: event["timestamp"].as_str().unwrap_or_default().to_owned(),
                    payload: event["payload"].clone(),
                    step: Some(String::new()),
                })
            })
            .collect();
        Some(transcript)
    }

    /// Adds a step of Misty's own, such as a switch from one agent to another.
    pub(crate) fn note(&mut self, item: &Item) {
        self.item(item);
        let output = EngineOutput::ItemUpserted(Box::new(item.clone()));
        if let Ok(raw) = serde_json::to_string(&output) {
            self.said.add(0, &output, raw);
        }
    }

    /// What was said so far, as the agent's program reported it.
    pub(crate) fn said(&self) -> Vec<(u64, String)> {
        self.said.kept.iter().flatten().cloned().collect()
    }

    pub(crate) fn began(&mut self) {
        if !self.events.iter().any(|event| event.kind == "running") {
            self.push("running", json!({}));
        }
    }

    pub(crate) fn end(&mut self, state: State, why: &str) {
        if self.ended.is_some() {
            return;
        }
        self.waits_for.clear();
        self.ended = Some(state);
        match state {
            State::Done => self.push("completed", json!({ "model": self.model })),
            State::Stopped if why.is_empty() => self.push("canceled", json!({})),
            State::Stopped => self.push("canceled", json!({ "reason": why })),
            _ => self.push("failed", json!({ "error": why })),
        }
    }
}
