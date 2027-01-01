use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};

use crate::engine::approvals::{
    once_only_options, only_once, ApprovalAnswer, ApprovalDecision, AskContext, Grant, Grants,
    RequestKind,
};
use crate::engine::engine::EngineKind;
use crate::engine::gate::{GateAsk, GateVerdict};
use crate::engine::harness::{PlanDecision, RequestAnswer, TurnInput};
use crate::engine::hosted::classify_claude_task_kind;
use crate::engine::ids::{derive_request_id, ItemId, NativeRef, RequestId, ThreadId, TurnId};
use crate::engine::item_store::ItemStore;
use crate::engine::items::{
    Attachment, InputIntent, Item, ItemBody, ItemStatus, NoticeLevel, PlanReviewState, Question,
    QuestionOption,
};
use crate::engine::outlived::{can_outlive, Outlived};
use crate::engine::output::{
    DeltaField, Disposition, EngineOutput, Failure, FailureClass, McpReport, McpServerStatus,
    Retry, SessionRecord, StartupPhase, SteerStatus, TerminalOutcome, TurnRecord, TurnStatus,
    TurnTerminal,
};
use crate::engine::pictures;
use crate::engine::redact::{clip, plain};
use crate::engine::usage::{LimitWindow, TokenUsage};

use super::answers;
use super::limits::{failed_because, Limits};
use super::members::Wanted;
use super::results::{self, noted};
use super::steps::{self, text_of, Steps};
use super::tail::Followed;

#[path = "workflow.rs"]
mod workflow;

use workflow::Workflow;

pub const STOPPED_BEFORE_ANSWER: &str = "The engine stopped before it answered.";

/// Words and steps of helpers nobody has announced yet. The oldest go first.
const MOST_HELD: usize = 500;
const REASON_CAP: usize = 1_000;
const QUOTE_CAP: usize = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Interrupt,
    Cancel,
    Force,
}

#[derive(Debug)]
pub enum Effect {
    Out(EngineOutput),
    Write(String),
    Gate {
        native: String,
        ask: GateAsk,
        /// The person gave a lasting yes to this, so only the guard looks at it.
        granted: bool,
    },
    /// Claude Code is about to take this step, and the guard looks at it first.
    Wall {
        native: String,
        ask: GateAsk,
    },
    Response {
        request_id: String,
        response: Value,
    },
    Granted(Grant),
    /// Read along with what a command prints.
    Tail(Followed),
    /// Read along with what a helper of a workflow says.
    Read(Wanted),
    /// End the program. It waits for something Misty can't give it.
    Kill,
}

#[derive(Clone, Debug)]
enum Pending {
    Approval {
        native: String,
        input: Value,
        suggestions: Value,
        item: ItemId,
        kind: RequestKind,
        rule: Option<String>,
        elicitation: bool,
        once_only: bool,
    },
    Question {
        native: String,
        input: Value,
        item: ItemId,
    },
    Plan {
        native: String,
        input: Value,
        item: ItemId,
    },
}

impl Pending {
    fn native(&self) -> &str {
        match self {
            Self::Approval { native, .. }
            | Self::Question { native, .. }
            | Self::Plan { native, .. } => native,
        }
    }

    fn item(&self) -> &ItemId {
        match self {
            Self::Approval { item, .. } | Self::Question { item, .. } | Self::Plan { item, .. } => {
                item
            }
        }
    }
}

#[derive(Clone, Debug)]
struct Asking {
    tool: String,
    input: Value,
    suggestions: Value,
    kind: RequestKind,
    rule: Option<String>,
    elicitation: bool,
    /// Claude lets nobody allow this for longer than the one time.
    once_only: bool,
    tool_use: Option<String>,
    reason: Option<String>,
    /// Why the guard holds it, when it saw the step before Claude Code asked.
    wall: Option<String>,
}

/// What the guard has seen of Claude Code's steps.
#[derive(Default)]
struct Watched {
    /// Claude Code was told to show every step first.
    on: bool,
    told: bool,
    /// Steps that were shown, until they have a result.
    seen: HashSet<String>,
    /// The step each open question of Claude Code is about.
    looking: HashMap<String, String>,
    /// Steps the guard holds, with the reason.
    walls: HashMap<String, String>,
}

enum Block {
    Text(ItemId),
    Thinking(ItemId),
    Tool {
        name: String,
        id: Option<String>,
        json: String,
    },
}

struct Thought {
    message: String,
    text: String,
    /// Whether other thinking came right before it in the same message.
    second: bool,
}

/// A command whose output is read along.
struct Tail {
    item: ItemId,
    stop: Arc<AtomicBool>,
    /// How it ended, once Claude said so. Its last output can still be on its way.
    ending: Option<(ItemStatus, Option<i32>)>,
}

struct Turn {
    record: TurnRecord,
    store: ItemStore,
    blocks: HashMap<(String, u64), Block>,
    streamed: HashSet<String>,
    current: HashMap<String, String>,
    stop: Option<Stop>,
    plan_approved: bool,
    wrote: bool,
    calls: Vec<(String, [u64; 4])>,
    last_compaction_item: Option<ItemId>,
    compacting: Option<ItemId>,
    retrying: Option<ItemId>,
    /// How much of the context the last call of Claude itself filled, without its helpers.
    context: Option<u64>,
    last_error: Option<String>,
    thought: Option<Thought>,
}

impl Turn {
    fn new(record: TurnRecord, store: ItemStore) -> Self {
        Self {
            record,
            store,
            blocks: HashMap::new(),
            streamed: HashSet::new(),
            current: HashMap::new(),
            stop: None,
            plan_approved: false,
            wrote: false,
            calls: Vec::new(),
            last_compaction_item: None,
            compacting: None,
            retrying: None,
            context: None,
            last_error: None,
            thought: None,
        }
    }

    fn compaction(&self) -> Option<&Item> {
        self.store
            .items()
            .iter()
            .rev()
            .find(|item| matches!(item.body, ItemBody::Compaction { .. }))
    }

    /// Whether the person asked only for the chat to be made shorter.
    fn asks_to_compact(&self) -> bool {
        self.store.items().first().is_some_and(|item| {
            matches!(&item.body, ItemBody::UserMessage { text, .. }
                if text.split_whitespace().next() == Some("/compact"))
        })
    }

    fn was_told(&self, words: &str) -> bool {
        self.store.items().iter().any(|item| {
            matches!(&item.body, ItemBody::Notice { message, .. }
                if message.split_whitespace().eq(words.split_whitespace()))
        })
    }
}

pub struct State {
    thread: ThreadId,
    native_session: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    turn: Option<Turn>,
    last: Option<(TurnId, Option<String>)>,
    more: u32,
    tools: HashMap<String, ItemId>,
    tool_names: HashMap<String, String>,
    tool_inputs: HashMap<String, Value>,
    steps: Steps,
    /// Calls that change the steps and have no result yet, by their name and input.
    step_calls: HashMap<String, (String, Value)>,
    subagents: HashMap<String, ItemId>,
    tasks: HashMap<String, String>,
    pending: HashMap<RequestId, Pending>,
    natives: HashMap<String, RequestId>,
    asking: HashMap<String, Asking>,
    steers: HashMap<String, ItemId>,
    grants: Grants,
    background: u32,
    /// Whether Claude lists what goes on in the background. Until it does, `behind` is put together from the rest.
    roster: bool,
    /// The calls and tasks that go on in the background.
    behind: HashSet<String>,
    /// The calls whose task ended in this turn.
    over: HashSet<String>,
    /// The commands that said they go on in the background.
    left: HashSet<String>,
    /// How much background work was told last.
    told: u32,
    outlived: Outlived,
    /// The ended turns that background work goes on in.
    old: Vec<Turn>,
    tails: HashMap<String, Tail>,
    /// By the call that started each.
    workflows: HashMap<String, Workflow>,
    held: VecDeque<Value>,
    effects: Vec<Effect>,
    limits: Limits,
    /// Whether this version of Claude Code tells what becomes of a message.
    tells_messages: bool,
    request_ordinal: u32,
    spent: f64,
    /// Where pictures of steps go. Without it none are kept.
    pictures: Option<PathBuf>,
    watched: Watched,
}

pub fn claude_kind(tool: &str) -> RequestKind {
    let name: String = tool
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
        .flat_map(char::to_lowercase)
        .collect();
    match name.as_str() {
        "edit" | "multiedit" | "notebookedit" | "write" => RequestKind::FileChange,
        "glob" | "grep" | "ls" | "read" => RequestKind::FileRead,
        _ => RequestKind::Command,
    }
}

pub fn rule_of(tool: &str, input: &Value, suggestions: &Value) -> Option<String> {
    let suggested = suggestions
        .as_array()
        .into_iter()
        .flatten()
        .filter(|suggestion| suggestion["type"].as_str() == Some("addRules"))
        .flat_map(|suggestion| suggestion["rules"].as_array().cloned().unwrap_or_default())
        .find_map(|rule| {
            let name = rule["toolName"].as_str()?;
            Some(match rule["ruleContent"].as_str() {
                Some(content) if !content.is_empty() => format!("{name}({content})"),
                _ => name.to_owned(),
            })
        });
    suggested.or_else(|| {
        let subject = ["file_path", "notebook_path", "path", "command"]
            .iter()
            .find_map(|key| input.get(*key)?.as_str())
            .filter(|subject| !subject.trim().is_empty())?;
        Some(format!("{tool}({subject})"))
    })
}

fn summary(tool: &str, input: &Value) -> String {
    let field = [
        "command",
        "file_path",
        "notebook_path",
        "path",
        "url",
        "pattern",
        "query",
    ]
    .iter()
    .find_map(|key| input.get(*key)?.as_str());
    match field {
        Some(field) => {
            let mut text: String = field.chars().take(600).collect();
            if field.chars().count() > 600 {
                text.push('…');
            }
            format!("{tool}: {text}")
        }
        None => tool.to_owned(),
    }
}

fn questions_of(input: &Value) -> Vec<Question> {
    input["questions"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(at, question)| {
            let text = text_of(question, "question")?;
            Some(Question {
                id: text.clone(),
                header: text_of(question, "header"),
                question: text,
                options: question["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|option| {
                        Some(QuestionOption {
                            id: None,
                            label: text_of(option, "label")?,
                            description: text_of(option, "description"),
                            // Keep Markdown indentation separate from the answer label.
                            preview: option["preview"].as_str().map(str::to_owned),
                        })
                    })
                    .collect(),
                multiple: question["multiSelect"].as_bool().unwrap_or(false),
                free_text: true,
            })
            .filter(|_| at < 16)
        })
        .collect()
}

#[cfg(test)]
#[path = "translate_tests.rs"]
mod tests;

#[cfg(test)]
#[test]
fn claude_question_option_previews_keep_markdown_and_original_labels() {
    let rows = questions_of(&json!({"questions": [{
        "question": "Which?",
        "options": [
            {"label": "A", "preview": "    example\n"},
            {"label": "B", "preview": false},
            {"label": "C"}
        ]
    }]}));
    let options = &rows[0].options;
    let wire = serde_json::to_value(options).unwrap();
    assert_eq!(wire[0]["label"], "A");
    assert_eq!(wire[0]["preview"], "    example\n");
    assert!(wire[1].get("preview").is_none());
    assert!(wire[2].get("preview").is_none());
    let decoded: Vec<QuestionOption> = serde_json::from_value(wire).unwrap();
    assert_eq!(&decoded, options);
}

fn words_of(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        _ => content
            .as_array()
            .into_iter()
            .flatten()
            .filter(|part| part["type"].as_str() == Some("text"))
            .filter_map(|part| part["text"].as_str())
            .collect(),
    }
}

fn quoted(text: &str) -> String {
    let text = text.trim();
    let mut short = clip(text, QUOTE_CAP);
    if short.len() < text.len() {
        short.push('…');
    }
    short
}

fn mcp_server(name: &str) -> Option<String> {
    let rest = name.strip_prefix("mcp__")?;
    rest.split("__").next().map(str::to_owned)
}

pub fn limit_window(rate: &Value) -> Option<LimitWindow> {
    let kind = rate["rateLimitType"].as_str()?;
    let used = rate["utilization"].as_f64().unwrap_or(0.0) * 100.0;
    Some(LimitWindow {
        id: kind.to_owned(),
        kind: kind.to_owned(),
        label: None,
        used_percent: used.clamp(0.0, 100.0),
        window_seconds: None,
        resets_at: rate["resetsAt"].as_i64(),
        status: rate["status"].as_str().map(str::to_owned),
    })
}

pub fn usage_of(result: &Value) -> Option<TokenUsage> {
    let usage = result.get("usage").filter(|usage| usage.is_object())?;
    let number = |key: &str| usage[key].as_u64().unwrap_or(0);
    let mut tokens = TokenUsage::from_buckets(
        number("input_tokens"),
        number("cache_read_input_tokens"),
        number("cache_creation_input_tokens"),
        number("output_tokens"),
        0,
    );
    tokens.context_used = Some(
        tokens
            .input_uncached
            .saturating_add(tokens.input_cached)
            .saturating_add(tokens.cache_write),
    );
    tokens.context_window = result["modelUsage"].as_object().and_then(|models| {
        models
            .values()
            .find_map(|model| model["contextWindow"].as_u64())
    });
    tokens.cost_usd = result["total_cost_usd"]
        .as_f64()
        .filter(|cost| cost.is_finite() && *cost >= 0.0);
    Some(tokens)
}

/// How much fits in the context of the model that answers, not in that of a helper's.
fn window_of(result: &Value, model: Option<&str>) -> Option<u64> {
    let (models, model) = (result["modelUsage"].as_object()?, model?);
    let plain = |name: &str| name.split('[').next().unwrap_or("").to_owned();
    models.get(model).or_else(|| {
        models
            .iter()
            .find(|(name, _)| plain(name) == plain(model))
            .map(|(_, used)| used)
    })?["contextWindow"]
        .as_u64()
}

fn parent_name(value: &Value) -> Option<&str> {
    value["parent_tool_use_id"]
        .as_str()
        .filter(|id| !id.is_empty())
}

/// Whether Claude lists this call, or the task it started, as going on in the background.
fn goes_on(behind: &HashSet<String>, tasks: &HashMap<String, String>, native: &str) -> bool {
    behind.contains(native)
        || tasks
            .iter()
            .any(|(task, call)| call == native && behind.contains(task))
}

/// Whether this model writes what it tells the person before a tool call as a second thought.
fn thinks_aloud(model: &str) -> bool {
    let Some((_, rest)) = model.split_once("claude-") else {
        return false;
    };
    let mut parts = rest.split(|c: char| !c.is_ascii_alphanumeric());
    let named = parts
        .next()
        .is_some_and(|name| !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase()));
    let number = |part: Option<&str>| {
        part.filter(|part| (1..=2).contains(&part.len()))
            .and_then(|part| part.parse::<u32>().ok())
    };
    let major = number(parts.next());
    let minor = number(parts.next()).unwrap_or(0);
    named && major.is_some_and(|major| (major, minor) >= (5, 1))
}

/// Why Claude asks and what for, where it says more than the request itself.
fn reason_of(request: &Value, prompt: &str) -> Option<String> {
    let said = |names: [&str; 2]| {
        names
            .into_iter()
            .find_map(|name| request[name].as_str())
            .map(|text| clip(plain(text).trim(), REASON_CAP))
            .filter(|text| !text.is_empty() && text != prompt)
    };
    let mut lines: Vec<String> = Vec::new();
    for names in [
        ["description", "description"],
        ["decision_reason", "decisionReason"],
    ] {
        if let Some(line) = said(names).filter(|line| !lines.contains(line)) {
            lines.push(line);
        }
    }
    if lines.is_empty() {
        lines.extend(said(["title", "title"]));
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// `main` when Claude itself made the call, not a helper.
fn note_call(turn: &mut Turn, message: &str, usage: &Value, main: bool) {
    if !usage.is_object() {
        return;
    }
    let at = match turn.calls.iter().position(|(id, _)| id == message) {
        Some(at) => at,
        None => {
            turn.calls.push((message.to_owned(), [0; 4]));
            turn.calls.len() - 1
        }
    };
    let buckets = &mut turn.calls[at].1;
    for (slot, key) in [
        "input_tokens",
        "cache_read_input_tokens",
        "cache_creation_input_tokens",
        "output_tokens",
    ]
    .iter()
    .enumerate()
    {
        if let Some(count) = usage[*key].as_u64() {
            buckets[slot] = buckets[slot].max(count);
        }
    }
    let used = buckets[0]
        .saturating_add(buckets[1])
        .saturating_add(buckets[2]);
    if main && used > 0 {
        turn.context = Some(used);
    }
}

fn turn_usage(turn: &Turn) -> Option<TokenUsage> {
    let mut sum = [0u64; 4];
    for (_, buckets) in &turn.calls {
        for (total, count) in sum.iter_mut().zip(buckets) {
            *total = total.saturating_add(*count);
        }
    }
    let mut usage = TokenUsage::from_buckets(sum[0], sum[1], sum[2], sum[3], 0);
    if usage.total == 0 {
        return None;
    }
    usage.context_used = turn.context;
    Some(usage)
}

impl State {
    pub fn new(thread: ThreadId, native_session: Option<String>) -> Self {
        Self {
            thread,
            native_session,
            model: None,
            effort: None,
            turn: None,
            last: None,
            more: 0,
            tools: HashMap::new(),
            tool_names: HashMap::new(),
            tool_inputs: HashMap::new(),
            steps: Steps::default(),
            step_calls: HashMap::new(),
            subagents: HashMap::new(),
            tasks: HashMap::new(),
            pending: HashMap::new(),
            natives: HashMap::new(),
            asking: HashMap::new(),
            steers: HashMap::new(),
            grants: Grants::default(),
            background: 0,
            roster: false,
            behind: HashSet::new(),
            over: HashSet::new(),
            left: HashSet::new(),
            told: 0,
            outlived: Outlived::default(),
            old: Vec::new(),
            tails: HashMap::new(),
            workflows: HashMap::new(),
            held: VecDeque::new(),
            effects: Vec::new(),
            limits: Limits::default(),
            tells_messages: false,
            spent: 0.0,
            request_ordinal: 0,
            pictures: None,
            watched: Watched::default(),
        }
    }

    pub fn set_pictures(&mut self, folder: Option<PathBuf>) {
        self.pictures = folder;
    }

    /// The steps a session that goes on already had.
    pub fn keep_steps(&mut self, steps: Steps) {
        self.steps = steps;
    }

    pub fn native_session(&self) -> Option<&str> {
        self.native_session.as_deref()
    }

    /// How much goes on in the background.
    pub fn background(&self) -> u32 {
        if self.roster {
            self.background
        } else {
            self.outlived.pending()
        }
    }

    fn tell_background(&mut self) -> Option<EngineOutput> {
        let pending = self.background();
        if pending == self.told {
            return None;
        }
        self.told = pending;
        Some(EngineOutput::BackgroundWork { pending })
    }

    pub fn turn_open(&self) -> Option<&TurnId> {
        self.turn.as_ref().map(|turn| &turn.record.turn_id)
    }

    pub fn turn_sender(&self) -> Option<&str> {
        self.turn.as_ref()?.record.sender.as_deref()
    }

    pub fn set_stop(&mut self, stop: Stop) {
        if let Some(turn) = self.turn.as_mut() {
            if turn.stop != Some(Stop::Force) {
                turn.stop = Some(stop);
            }
        }
    }

    pub fn reset_process(&mut self) {
        self.spent = 0.0;
        if let Some(turn) = self.turn.as_mut() {
            turn.blocks.clear();
            turn.current.clear();
        }
        self.asking.clear();
        self.step_calls.clear();
        self.watched = Watched::default();
    }

    /// Claude Code is told to show every step to the guard before it takes it.
    pub fn watch_steps(&mut self) {
        self.watched.on = true;
    }

    /// The guard isn't asked. The person hears it once.
    pub fn unguarded(&mut self, now: i64) -> Vec<EngineOutput> {
        // Without a turn there is nowhere to say it yet. The first command nobody saw says it then.
        if self.turn.is_none() || std::mem::replace(&mut self.watched.told, true) {
            return Vec::new();
        }
        self.tell(
            NoticeLevel::Warning,
            crate::engine::guard::NOT_ASKED,
            None,
            now,
        )
    }

    /// Claude Code shows a step before it takes it. Whatever goes wrong here refuses the step: an error would let it run.
    fn on_step(&mut self, native: &str, request: &Value) -> Vec<Effect> {
        let input = &request["input"];
        let step = request["tool_use_id"]
            .as_str()
            .or_else(|| input["tool_use_id"].as_str())
            .unwrap_or_default();
        let Some(tool) = input["tool_name"].as_str() else {
            return vec![Effect::Write(answers::control_response(
                native,
                answers::hook("deny", "Misty couldn't read this step."),
            ))];
        };
        self.watched.seen.insert(step.to_owned());
        let mut wanted = input["tool_input"].clone();
        if let (Some(cwd), Some(wanted)) = (input["cwd"].as_str(), wanted.as_object_mut()) {
            wanted.entry("cwd").or_insert_with(|| cwd.into());
        }
        let kind = claude_kind(tool);
        if crate::engine::guard::gate::may_skip(kind, tool, &wanted) {
            return vec![Effect::Write(answers::control_response(
                native,
                serde_json::json!({}),
            ))];
        }
        let turn = self
            .turn
            .as_ref()
            .map(|turn| turn.record.turn_id.clone())
            .or_else(|| self.last.as_ref().map(|last| last.0.clone()))
            .unwrap_or_else(|| TurnId::new(""));
        self.watched
            .looking
            .insert(native.to_owned(), step.to_owned());
        vec![Effect::Wall {
            native: native.to_owned(),
            ask: GateAsk {
                engine: EngineKind::Claude,
                thread: self.thread.clone(),
                turn,
                kind,
                tool: tool.to_owned(),
                input: wanted,
                rule: None,
                plan_approved: false,
            },
        }]
    }

    /// What the guard says of a step. For a wall Claude Code asks the person, in every mode.
    pub fn wall_result(&mut self, native: &str, wall: Option<String>) -> Vec<Effect> {
        let step = self.watched.looking.remove(native).unwrap_or_default();
        let answer = match wall {
            None => serde_json::json!({}),
            Some(why) => {
                let answer = answers::hook("ask", &why);
                self.watched.walls.insert(step, why);
                answer
            }
        };
        vec![Effect::Write(answers::control_response(native, answer))]
    }

    fn session_record(&self, phase: StartupPhase, mcp: Option<McpReport>) -> EngineOutput {
        EngineOutput::SessionUpdated(SessionRecord {
            thread_id: self.thread.clone(),
            native_session_id: self.native_session.clone(),
            model: self.model.clone(),
            effort: self.effort.clone(),
            phase,
            runtime: None,
            interaction: None,
            mcp,
        })
    }

    fn turn_record(&self) -> Option<EngineOutput> {
        self.turn
            .as_ref()
            .map(|turn| EngineOutput::TurnUpdated(turn.record.clone()))
    }

    pub fn begin_turn(&mut self, input: &TurnInput, now: i64) -> Vec<EngineOutput> {
        let mut record = TurnRecord::new(
            self.thread.clone(),
            input.turn.clone(),
            Some(input.sender.clone()),
        );
        record.status = TurnStatus::Running;
        record.started_at_ms = Some(now);
        let mut store = ItemStore::new(self.thread.clone(), input.turn.clone());
        let mut out = vec![EngineOutput::TurnUpdated(record.clone())];
        let (id, upsert) = store.begin(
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
        out.extend(upsert);
        out.extend(store.complete(&id, ItemStatus::Completed, now));
        self.turn = Some(Turn::new(record, store));
        self.last = Some((input.turn.clone(), Some(input.sender.clone())));
        self.more = 0;
        out
    }

    pub fn steered(
        &mut self,
        text: &str,
        attachments: &[Attachment],
        sender: &str,
        uuid: &str,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let (id, upsert) = turn.store.begin(
            ItemBody::UserMessage {
                text: text.to_owned(),
                attachments: attachments.to_vec(),
                intent: InputIntent::Steer,
                sender: Some(sender.to_owned()),
            },
            Some(NativeRef::Strong(uuid.to_owned())),
            None,
            now,
        );
        let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
        out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
        out.push(EngineOutput::SteerUpdated {
            message_item: id.clone(),
            status: SteerStatus::Pending,
        });
        self.steers.insert(uuid.to_owned(), id);
        out
    }

    pub fn interrupt_unanswered(&mut self, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let by = turn.record.sender.clone().unwrap_or_default();
        let (id, upsert) = turn.store.begin(
            ItemBody::InterruptRequest {
                by_user: by,
                unresponsive_at_ms: Some(now),
            },
            None,
            None,
            now,
        );
        let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
        out.extend(
            turn.store
                .update(&id, now, |item| item.status = ItemStatus::Waiting),
        );
        out
    }

    fn ensure_turn(&mut self, now: i64) -> Vec<EngineOutput> {
        if self.turn.is_some() {
            return Vec::new();
        }
        let Some((last, sender)) = self.last.clone() else {
            return Vec::new();
        };
        self.more += 1;
        let id = TurnId(format!("{last}+{}", self.more));
        let mut record = TurnRecord::new(self.thread.clone(), id.clone(), sender);
        record.status = TurnStatus::Running;
        record.started_at_ms = Some(now);
        let store = ItemStore::new(self.thread.clone(), id);
        self.turn = Some(Turn::new(record.clone(), store));
        vec![EngineOutput::TurnUpdated(record)]
    }

    pub fn on_frame(&mut self, value: &Value, now: i64) -> Vec<Effect> {
        let mut effects = self.frame(value, now);
        while let Some(at) = self
            .held
            .iter()
            .position(|frame| self.parent_of(frame).is_some())
        {
            let Some(frame) = self.held.remove(at) else {
                break;
            };
            effects.extend(self.frame(&frame, now));
        }
        effects.append(&mut self.effects);
        effects
    }

    /// Words and steps go to the turn they belong to. A helper's can have ended before the helper.
    fn said(&mut self, value: &Value, now: i64) -> Vec<EngineOutput> {
        if parent_name(value).is_none() {
            return self.heard(value, now);
        }
        let Some(parent) = self.parent_of(value) else {
            if self.held.len() >= MOST_HELD {
                self.held.pop_front();
            }
            self.held.push_back(value.clone());
            return Vec::new();
        };
        let here = |turn: &Turn| turn.store.get(&parent).is_some();
        if self.turn.as_ref().is_some_and(here) {
            return self.heard(value, now);
        }
        let Some(at) = self.old.iter().position(here) else {
            return Vec::new();
        };
        let old = self.old.remove(at);
        let open = self.turn.replace(old);
        let mut out = self.heard(value, now);
        if let Some(old) = std::mem::replace(&mut self.turn, open) {
            self.old.insert(at, old);
        }
        // The turn that is open now has a count of its own.
        out.retain(|output| !matches!(output, EngineOutput::UsageUpdated(_)));
        out
    }

    fn heard(&mut self, value: &Value, now: i64) -> Vec<EngineOutput> {
        match value["type"].as_str() {
            Some("stream_event") => {
                let mut out = Vec::new();
                if value["event"]["type"].as_str() == Some("message_start") {
                    out.extend(self.ensure_turn(now));
                }
                out.extend(self.on_stream(value, now));
                out
            }
            Some("assistant") => {
                let mut out = self.ensure_turn(now);
                out.extend(self.on_assistant(value, now));
                out
            }
            _ => self.on_user(value, now),
        }
    }

    fn frame(&mut self, value: &Value, now: i64) -> Vec<Effect> {
        let kind = value["type"].as_str().unwrap_or("");
        let out = match kind {
            "system" => self.on_system(value, now),
            "stream_event" | "assistant" | "user" => self.said(value, now),
            "result" => self.on_result(value, now),
            // The chat was cleared, so nothing fills the context anymore.
            "conversation_reset" => match self.turn.as_mut() {
                Some(turn) => {
                    turn.context = Some(0);
                    let mut usage = turn_usage(turn).unwrap_or_default();
                    usage.context_used = Some(0);
                    vec![EngineOutput::UsageUpdated(usage)]
                }
                None => Vec::new(),
            },
            "rate_limit_event" => {
                let rate = &value["rate_limit_info"];
                let mut out: Vec<EngineOutput> = limit_window(rate)
                    .map(|window| EngineOutput::LimitsUpdated(vec![window]))
                    .into_iter()
                    .collect();
                if let Some(words) = self.limits.note(rate, now) {
                    out.extend(self.tell(NoticeLevel::Warning, &words, None, now));
                }
                out
            }
            "command_lifecycle" => {
                self.tells_messages = true;
                let status = match value["state"].as_str() {
                    Some("started" | "completed") => Some(SteerStatus::Completed),
                    Some("cancelled" | "discarded" | "refused") => Some(SteerStatus::Cancelled),
                    _ => None,
                };
                let uuid = value["command_uuid"].as_str().unwrap_or("");
                status
                    .and_then(|status| Some((status, self.steers.remove(uuid)?)))
                    .map(|(status, message_item)| EngineOutput::SteerUpdated {
                        message_item,
                        status,
                    })
                    .into_iter()
                    .collect()
            }
            "control_request" => return self.on_control_request(value, now),
            "control_cancel_request" => {
                let native = value["request_id"].as_str().unwrap_or("");
                self.asking.remove(native);
                self.cancel_native(native, now)
            }
            "control_response" => {
                let response = &value["response"];
                let Some(id) = response["request_id"].as_str() else {
                    return Vec::new();
                };
                return vec![Effect::Response {
                    request_id: id.to_owned(),
                    response: response.clone(),
                }];
            }
            _ => Vec::new(),
        };
        out.into_iter().map(Effect::Out).collect()
    }

    fn on_system(&mut self, value: &Value, now: i64) -> Vec<EngineOutput> {
        let mut out = Vec::new();
        if let Some(session) = text_of(value, "session_id") {
            if self.native_session.as_deref() != Some(session.as_str()) {
                self.native_session = Some(session);
                if value["subtype"].as_str() != Some("init") {
                    out.push(self.session_record(StartupPhase::Ready, None));
                }
            }
        }
        match value["subtype"].as_str().unwrap_or("") {
            "init" => {
                if let Some(model) = text_of(value, "model") {
                    self.model = Some(model);
                }
                let servers: Vec<McpServerStatus> = value["mcp_servers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|server| {
                        Some(McpServerStatus {
                            name: text_of(server, "name")?,
                            status: text_of(server, "status"),
                        })
                    })
                    .collect();
                let tools = value["tools"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
                let mcp = (!servers.is_empty()).then_some(McpReport { servers, tools });
                out.push(self.session_record(StartupPhase::Ready, mcp));
            }
            "api_retry" => {
                if let Some(turn) = self.turn.as_mut() {
                    let attempt = value["attempt"].as_u64().unwrap_or(0) as u32;
                    let max = value["max_retries"].as_u64().map(|max| max as u32);
                    let status = value["error_status"].as_u64();
                    let detail = text_of(value, "error").filter(|error| error != "unknown");
                    let message = match (status, detail) {
                        (Some(code), _) => format!("API error (HTTP {code})"),
                        (None, Some(detail)) => format!("API error: {detail}"),
                        (None, None) => "API error".to_owned(),
                    };
                    let delay = value["retry_delay_ms"].as_i64().unwrap_or(0);
                    let failure = Failure::new(FailureClass::ProviderError, &message);
                    let retry = Some(Retry {
                        attempt,
                        max_attempts: max,
                        at_ms: Some(now + delay),
                    });
                    match turn.retrying.clone() {
                        Some(id) => out.extend(turn.store.update(&id, now, |item| {
                            item.body = ItemBody::Error { failure, retry };
                        })),
                        None => {
                            let (id, upsert) = turn.store.begin(
                                ItemBody::Error { failure, retry },
                                None,
                                None,
                                now,
                            );
                            out.extend(upsert);
                            turn.retrying = Some(id);
                        }
                    }
                }
            }
            "status" => out.extend(self.on_status(value, now)),
            "compact_boundary" => {
                out.extend(self.ensure_turn(now));
                out.extend(self.compacted(value, now));
            }
            "informational" | "model_refusal_fallback" => out.extend(self.informed(value, now)),
            "ui_panes" => out.extend(self.on_panes(value, now)),
            "background_tasks_changed" => {
                let tasks = value["tasks"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                self.background = tasks.len() as u32;
                self.roster = true;
                self.behind = tasks
                    .iter()
                    .flat_map(|task| {
                        ["task_id", "id", "tool_use_id", "toolUseId"]
                            .into_iter()
                            .filter_map(move |key| text_of(task, key))
                    })
                    .collect();
                self.told = self.background;
                out.push(EngineOutput::BackgroundWork {
                    pending: self.background,
                });
            }
            "task_started" | "task_progress" | "task_notification" | "task_updated" => {
                out.extend(self.on_task(value, now));
            }
            _ => {}
        }
        out
    }

    /// What a compaction freed comes later, on its own.
    fn on_status(&mut self, value: &Value, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        if parent_name(value).is_some() {
            return Vec::new();
        }
        let running = turn.compacting.clone().filter(|id| {
            turn.store
                .get(id)
                .is_some_and(|item| !item.status.is_terminal())
        });
        if value["status"].as_str() == Some("compacting") {
            if running.is_some() {
                return Vec::new();
            }
            let (id, upsert) = turn.store.begin(
                ItemBody::Compaction {
                    before_tokens: None,
                    after_tokens: None,
                    summary: None,
                },
                text_of(value, "uuid").map(NativeRef::Strong),
                None,
                now,
            );
            turn.compacting = Some(id);
            return upsert.into_iter().collect();
        }
        let Some(id) = running else {
            return Vec::new();
        };
        let Some(result) = value["compact_result"].as_str() else {
            // It stopped without a word. A boundary that still comes says it went well after all.
            let stopped = value.get("status").is_some_and(Value::is_null)
                && value.get("permissionMode").is_none();
            return stopped
                .then(|| turn.store.complete(&id, ItemStatus::Interrupted, now))
                .flatten()
                .into_iter()
                .collect();
        };
        if result == "success" {
            return turn
                .store
                .complete(&id, ItemStatus::Completed, now)
                .into_iter()
                .collect();
        }
        turn.compacting = None;
        // Claude calls one that the person stopped failed too.
        let stopped = turn.stop.is_some();
        let why = text_of(value, "compact_error").filter(|_| !stopped);
        turn.store
            .update(&id, now, |item| {
                if let ItemBody::Compaction { summary, .. } = &mut item.body {
                    *summary = why;
                }
                item.finish(
                    if stopped {
                        ItemStatus::Interrupted
                    } else {
                        ItemStatus::Failed
                    },
                    now,
                );
            })
            .into_iter()
            .collect()
    }

    fn compacted(&mut self, value: &Value, now: i64) -> Vec<EngineOutput> {
        let meta = value
            .get("compact_metadata")
            .or_else(|| value.get("compactMetadata"))
            .unwrap_or(&Value::Null);
        let number = |a: &str, b: &str| meta.get(a).or_else(|| meta.get(b)).and_then(Value::as_u64);
        let before = number("pre_tokens", "preTokens");
        let after = number("post_tokens", "postTokens");
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let id = match turn.compacting.take() {
            Some(id) => id,
            None => {
                let (id, upsert) = turn.store.begin(
                    ItemBody::Compaction {
                        before_tokens: before,
                        after_tokens: after,
                        summary: None,
                    },
                    None,
                    None,
                    now,
                );
                out.extend(upsert);
                id
            }
        };
        out.extend(turn.store.update(&id, now, |item| {
            if let ItemBody::Compaction {
                before_tokens,
                after_tokens,
                ..
            } = &mut item.body
            {
                *before_tokens = before;
                *after_tokens = after;
            }
            item.finish(ItemStatus::Completed, now);
        }));
        turn.last_compaction_item = Some(id);
        if let Some(after) = after.filter(|after| *after > 0) {
            turn.context = Some(after);
            out.extend(turn_usage(turn).map(EngineOutput::UsageUpdated));
        }
        out
    }

    fn informed(&mut self, value: &Value, now: i64) -> Vec<EngineOutput> {
        let Some(words) = text_of(value, "content") else {
            return Vec::new();
        };
        let level = if value["subtype"].as_str() == Some("model_refusal_fallback") {
            "warning"
        } else {
            value["level"].as_str().unwrap_or("notice")
        };
        // A Stop hook can say something after every turn. It matters only where it ends one.
        let chatter = level == "notice"
            && words.starts_with("Stop says: ")
            && value["prevent_continuation"].as_bool() != Some(true);
        if level == "info" || chatter {
            return Vec::new();
        }
        let level = match level {
            "warning" => NoticeLevel::Warning,
            "error" => NoticeLevel::Error,
            _ => NoticeLevel::Info,
        };
        let native = text_of(value, "uuid").map(NativeRef::Strong);
        self.tell(level, &words, native, now)
    }

    /// A plugin that waits for the person in a pane of the terminal would hold the turn forever.
    fn on_panes(&mut self, value: &Value, now: i64) -> Vec<EngineOutput> {
        let Some(asks) = text_of(value, "focus_requested_id") else {
            return Vec::new();
        };
        let plugin = value["panes"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|pane| pane["id"].as_str() == Some(asks.as_str()))
            .and_then(|pane| text_of(pane, "plugin"))
            .unwrap_or(asks);
        let Some(turn) = self.turn.take() else {
            return Vec::new();
        };
        let failure = Failure::new(
            FailureClass::ProviderError,
            &format!(
                "The Claude Code plugin \"{plugin}\" waits for an answer in the terminal, which \
                 Misty can't show. Turn the plugin off in Claude Code, then try again."
            ),
        );
        self.effects.push(Effect::Kill);
        self.finish(
            turn,
            TerminalOutcome::Failed { failure },
            Disposition::Broken,
            None,
            now,
        )
    }

    fn subagent_of(&mut self, value: &Value) -> Option<String> {
        let task = text_of(value, "task_id");
        if let Some(tool) = text_of(value, "tool_use_id") {
            if let Some(task) = task {
                self.tasks.insert(task, tool.clone());
            }
            return Some(tool);
        }
        let task = task?;
        // A skill that runs as a helper names no call. What it says comes under this name.
        let skill = text_of(value, "description").filter(|name| {
            value["subtype"].as_str() == Some("task_started")
                && value["task_type"].as_str() == Some("local_agent")
                && value["spawn_depth"].as_u64().unwrap_or(1) <= 1
                && name.len() > 1
                && name.starts_with('/')
        });
        if let Some(skill) = skill {
            let key = format!("forked-command-{}", &skill[1..]);
            if self.tasks.insert(task, key.clone()).is_none() {
                self.subagents.remove(&key);
            }
            return Some(key);
        }
        Some(self.tasks.get(&task).cloned().unwrap_or(task))
    }

    /// A step wherever it stands: in the open turn, or in one that ended before it.
    fn step(&self, id: &ItemId) -> Option<&Item> {
        self.outlived.get(id).or_else(|| {
            self.turn
                .iter()
                .chain(&self.old)
                .find_map(|turn| turn.store.get(id))
        })
    }

    fn store_of(&mut self, id: &ItemId) -> Option<&mut ItemStore> {
        self.turn
            .iter_mut()
            .chain(&mut self.old)
            .map(|turn| &mut turn.store)
            .find(|store| store.get(id).is_some())
    }

    /// Puts steps that are over now back in the turn they came from.
    fn put_back(&mut self, out: &[EngineOutput], now: i64) {
        for item in out.iter().filter_map(EngineOutput::item) {
            if item.status.is_terminal() {
                if let Some(store) = self.store_of(&item.id) {
                    let _ = store.update(&item.id, now, |kept| *kept = item.clone());
                }
            }
        }
    }

    fn change(
        &mut self,
        id: &ItemId,
        now: i64,
        change: impl FnOnce(&mut Item),
    ) -> Vec<EngineOutput> {
        if self.outlived.get(id).is_some() {
            let out: Vec<EngineOutput> = self.outlived.update(id, change).into_iter().collect();
            self.put_back(&out, now);
            return out;
        }
        self.store_of(id)
            .and_then(|store| store.update(id, now, change))
            .into_iter()
            .collect()
    }

    /// The steps inside this one that aren't over, however deep.
    fn open_inside(&mut self, id: &ItemId) -> Vec<ItemId> {
        self.store_of(id)
            .map(|store| {
                let inside = |item: &Item| {
                    let mut above = item.parent_id.as_ref();
                    while let Some(parent) = above {
                        if parent == id {
                            return true;
                        }
                        above = store.get(parent).and_then(|item| item.parent_id.as_ref());
                    }
                    false
                };
                store
                    .items()
                    .iter()
                    .filter(|item| !item.status.is_terminal() && inside(item))
                    .map(|item| item.id.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn end(&mut self, id: &ItemId, status: ItemStatus, now: i64) -> Vec<EngineOutput> {
        if self.outlived.get(id).is_none() {
            return self.change(id, now, |item| item.finish(status, now));
        }
        let mut out = self.outlived.complete(id, status, now);
        self.put_back(&out, now);
        // What a helper began after its turn ended is over with it too.
        for id in self.open_inside(id) {
            out.extend(self.change(&id, now, |item| item.finish(status, now)));
        }
        out
    }

    fn add(&mut self, id: &ItemId, field: DeltaField, chunk: &str, now: i64) -> Vec<EngineOutput> {
        if self.outlived.get(id).is_none() {
            return self
                .store_of(id)
                .map(|store| store.delta(id, field, chunk, now))
                .unwrap_or_default();
        }
        if field == DeltaField::Output {
            self.outlived.output(id, chunk).into_iter().collect()
        } else {
            self.change(id, now, |item| item.push_text(chunk))
        }
    }

    fn rich(&mut self, id: &ItemId, now: i64) -> Vec<EngineOutput> {
        self.store_of(id)
            .map(|store| crate::engine::rich_items::emit_rich_items(store, id, now))
            .unwrap_or_default()
    }

    fn follow(&mut self, value: &Value, native: &str) {
        let (Some(session), Some(task)) = (self.native_session.clone(), text_of(value, "task_id"))
        else {
            return;
        };
        let Some(item) = self.tools.get(native).cloned() else {
            return;
        };
        let running = self.step(&item).is_some_and(|item| {
            matches!(item.body, ItemBody::Command { .. }) && !item.status.is_terminal()
        });
        if !running
            || value["task_type"].as_str() != Some("local_bash")
            || self.tails.contains_key(native)
        {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.tails.insert(
            native.to_owned(),
            Tail {
                item,
                stop: Arc::clone(&stop),
                ending: None,
            },
        );
        self.effects.push(Effect::Tail(Followed {
            native: native.to_owned(),
            session,
            task,
            stop,
        }));
    }

    fn stop_reading(&mut self, native: &str) {
        if let Some(tail) = self.tails.remove(native) {
            tail.stop.store(true, Ordering::SeqCst);
        }
    }

    /// More of what a command printed.
    pub fn command_output(&mut self, native: &str, chunk: &str, now: i64) -> Vec<EngineOutput> {
        match self.tails.get(native).map(|tail| tail.item.clone()) {
            Some(item) => self.add(&item, DeltaField::Output, chunk, now),
            None => Vec::new(),
        }
    }

    /// Nothing more comes of a command's output.
    pub fn command_output_ended(&mut self, native: &str, now: i64) -> Vec<EngineOutput> {
        match self.tails.remove(native) {
            Some(Tail {
                item,
                ending: Some((status, code)),
                ..
            }) => self.command_ended(&item, status, code, now),
            _ => Vec::new(),
        }
    }

    fn command_ended(
        &mut self,
        id: &ItemId,
        status: ItemStatus,
        code: Option<i32>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let mut out = self.change(id, now, |item| {
            if let ItemBody::Command {
                exit_code,
                failed_output,
                ..
            } = &mut item.body
            {
                *exit_code = code;
                *failed_output = status == ItemStatus::Failed;
            }
        });
        out.extend(self.end(id, status, now));
        out.extend(self.tell_background());
        out
    }

    /// The program is gone, and everything it left running with it.
    pub fn work_lost(&mut self, now: i64) -> Vec<EngineOutput> {
        let mut out = self.outlived.settle(ItemStatus::Interrupted, now);
        self.put_back(&out, now);
        for turn in &mut self.old {
            let open: Vec<ItemId> = turn
                .store
                .items()
                .iter()
                .filter(|item| !item.status.is_terminal())
                .map(|item| item.id.clone())
                .collect();
            for id in open {
                out.extend(turn.store.complete(&id, ItemStatus::Interrupted, now));
            }
        }
        self.old.clear();
        for (_, tail) in self.tails.drain() {
            tail.stop.store(true, Ordering::SeqCst);
        }
        self.drop_workflows(true);
        self.behind.clear();
        self.left.clear();
        self.over.clear();
        self.held.clear();
        self.roster = false;
        self.background = 0;
        out.extend(self.tell_background());
        out
    }

    fn on_task(&mut self, value: &Value, now: i64) -> Vec<EngineOutput> {
        let Some(native) = self.subagent_of(value) else {
            return Vec::new();
        };
        let subtype = value["subtype"].as_str().unwrap_or("");
        let started = subtype == "task_started";
        let title = text_of(value, "description").or_else(|| text_of(value, "prompt"));
        let ended = match subtype {
            "task_notification" => Some(value["status"].as_str().unwrap_or("completed")),
            "task_updated" => value
                .pointer("/patch/status")
                .and_then(Value::as_str)
                .filter(|status| {
                    matches!(
                        *status,
                        "completed" | "failed" | "killed" | "stopped" | "cancelled"
                    )
                }),
            _ => None,
        }
        .map(|status| match status {
            "failed" | "error" => ItemStatus::Failed,
            "stopped" | "killed" | "cancelled" => ItemStatus::Cancelled,
            _ => ItemStatus::Completed,
        });
        let in_background = value["is_backgrounded"].as_bool() == Some(true)
            || value
                .pointer("/patch/is_backgrounded")
                .and_then(Value::as_bool)
                == Some(true);
        if started {
            self.over.remove(&native);
        }
        if ended.is_some() {
            self.no_longer_behind(&native);
            self.over.insert(native.clone());
        } else if in_background && !self.roster {
            self.behind.insert(native.clone());
        }
        // Claude tells about a long command the same way as about a helper. Its own row shows it already.
        let kind = classify_claude_task_kind(
            value["task_type"].as_str().unwrap_or(""),
            self.tool_names.get(&native).map(String::as_str),
        );
        if matches!(kind, "command" | "monitor") {
            if started {
                self.follow(value, &native);
            }
            return match ended {
                Some(status) => self.background_command_over(&native, status, value, now),
                None => Vec::new(),
            };
        }
        let known = self.subagents.get(&native).cloned();
        let standing = known.filter(|id| {
            let here = self
                .turn
                .as_ref()
                .is_some_and(|turn| turn.store.get(id).is_some());
            here || self
                .step(id)
                .is_some_and(|item| !started || !item.status.is_terminal())
        });
        // One that is over is told about only once more, and that starts nothing.
        if standing.is_none() && !started && self.turn.is_none() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let id = match standing {
            Some(id) => id,
            None if !started && self.subagents.contains_key(&native) => return Vec::new(),
            None => {
                out.extend(self.ensure_turn(now));
                let Some(turn) = self.turn.as_mut() else {
                    return out;
                };
                let name = text_of(value, "task_id")
                    .filter(|_| native.starts_with("forked-command-"))
                    .unwrap_or_else(|| native.clone());
                let (id, upsert) = turn.store.begin(
                    ItemBody::Subagent {
                        subagent_id: name.clone(),
                        prompt: title.clone().unwrap_or_default(),
                        progress: None,
                        result: None,
                    },
                    Some(NativeRef::Strong(name)),
                    None,
                    now,
                );
                out.extend(upsert);
                self.subagents.insert(native.clone(), id.clone());
                id
            }
        };
        let summary = text_of(value, "summary").map(|summary| results::report_of(&summary));
        let workflow = workflow::name_of(value);
        out.extend(self.change(&id, now, |item| {
            if item.title.is_none() {
                item.title = workflow.or_else(|| title.clone());
            }
            // A stopped helper and a skill only say their name again.
            let summary = summary.filter(|summary| {
                !summary.is_empty() && item.title.as_deref() != Some(summary.as_str())
            });
            if let ItemBody::Subagent {
                progress, result, ..
            } = &mut item.body
            {
                if subtype == "task_progress" {
                    *progress = summary.or_else(|| title.clone());
                } else if result.is_none() {
                    // The helper's whole answer, from its tool result, is worth more than this summary.
                    *result = summary;
                }
            }
        }));
        out.extend(self.on_workflow(&native, value, ended, now));
        if let Some(status) = ended {
            out.extend(self.end(&id, status, now));
            out.extend(self.tell_background());
        }
        out
    }

    fn no_longer_behind(&mut self, native: &str) {
        self.behind.remove(native);
        for (task, call) in &self.tasks {
            if call == native {
                self.behind.remove(task);
            }
        }
    }

    /// Only for a command that went on in the background. The result of any other one says how it ended.
    fn background_command_over(
        &mut self,
        native: &str,
        status: ItemStatus,
        value: &Value,
        now: i64,
    ) -> Vec<EngineOutput> {
        if !self.left.remove(native) {
            return Vec::new();
        }
        let code = value["summary"].as_str().and_then(results::exit_code_in);
        if let Some(tail) = self.tails.get_mut(native) {
            tail.ending = Some((status, code));
            tail.stop.store(true, Ordering::SeqCst);
            return Vec::new();
        }
        match self.tools.get(native).cloned() {
            Some(id) => self.command_ended(&id, status, code, now),
            None => Vec::new(),
        }
    }

    fn parent_of(&self, value: &Value) -> Option<ItemId> {
        let parent = parent_name(value)?;
        self.subagents
            .get(parent)
            .or_else(|| self.tools.get(parent))
            .cloned()
    }

    /// Claude answers again, so it no longer waits to try once more.
    fn answers_again(&mut self, now: i64) -> Option<EngineOutput> {
        let turn = self.turn.as_mut()?;
        let id = turn.retrying.take()?;
        turn.store.complete(&id, ItemStatus::Completed, now)
    }

    fn thought(&mut self, message: &str, text: &str) {
        if let Some(turn) = self.turn.as_mut() {
            turn.thought = Some(Thought {
                second: turn
                    .thought
                    .as_ref()
                    .is_some_and(|before| before.message == message),
                message: message.to_owned(),
                text: text.to_owned(),
            });
        }
    }

    /// The newest models write what they tell the person before a tool call as a second thought. It is shown as said.
    fn said_as_thought(&mut self, message: &str, tool: bool, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let Some(thought) = turn.thought.take() else {
            return Vec::new();
        };
        if !tool
            || !thought.second
            || thought.message != message
            || thought.text.trim().is_empty()
            || !self.model.as_deref().is_some_and(thinks_aloud)
        {
            return Vec::new();
        }
        let (id, upsert) = turn.store.begin(
            ItemBody::AssistantMessage {
                text: thought.text,
                streaming: false,
            },
            None,
            None,
            now,
        );
        let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
        out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
        out
    }

    fn on_stream(&mut self, value: &Value, now: i64) -> Vec<EngineOutput> {
        let event = &value["event"];
        let scope = value["parent_tool_use_id"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let parent = self.parent_of(value);
        let index = event["index"].as_u64();
        let main = scope.is_empty();
        let mut out = Vec::new();
        match event["type"].as_str() {
            Some("message_start") => {
                if main {
                    out.extend(self.answers_again(now));
                }
                if let (Some(turn), Some(id)) =
                    (self.turn.as_mut(), event["message"]["id"].as_str())
                {
                    note_call(turn, id, &event["message"]["usage"], main);
                    turn.current.insert(scope, id.to_owned());
                }
            }
            Some("message_delta") => {
                if let Some(turn) = self.turn.as_mut() {
                    if let Some(id) = turn.current.get(&scope).cloned() {
                        note_call(turn, &id, &event["usage"], main);
                        out.extend(turn_usage(turn).map(EngineOutput::UsageUpdated));
                    }
                }
            }
            Some("content_block_start") => {
                let (Some(index), Some(block)) = (index, event.get("content_block")) else {
                    return out;
                };
                if main && block["type"].as_str() != Some("thinking") {
                    let message = self
                        .turn
                        .as_ref()
                        .and_then(|turn| turn.current.get(&scope).cloned())
                        .unwrap_or_default();
                    let tool = results::is_call(block["type"].as_str());
                    out.extend(self.said_as_thought(&message, tool, now));
                }
                match block["type"].as_str() {
                    Some("text") | Some("thinking") => {
                        let Some(turn) = self.turn.as_mut() else {
                            return out;
                        };
                        let thinking = block["type"].as_str() == Some("thinking");
                        let body = if thinking {
                            ItemBody::Reasoning {
                                text: String::new(),
                                streaming: true,
                            }
                        } else {
                            ItemBody::AssistantMessage {
                                text: String::new(),
                                streaming: true,
                            }
                        };
                        let (id, upsert) = turn.store.begin(body, None, parent, now);
                        out.extend(upsert);
                        if let Some(message) = turn.current.get(&scope) {
                            turn.streamed.insert(message.clone());
                        }
                        turn.blocks.insert(
                            (scope, index),
                            if thinking {
                                Block::Thinking(id)
                            } else {
                                Block::Text(id)
                            },
                        );
                    }
                    kind if results::is_call(kind) => {
                        let name = results::called(block);
                        let id = block["id"].as_str().map(str::to_owned);
                        let input = block.get("input").cloned().unwrap_or(Value::Null);
                        if let Some(native) = id.as_deref() {
                            out.extend(self.begin_tool(native, &name, &input, parent, now));
                        }
                        if let Some(turn) = self.turn.as_mut() {
                            turn.blocks.insert(
                                (scope, index),
                                Block::Tool {
                                    name,
                                    id,
                                    json: String::new(),
                                },
                            );
                        }
                    }
                    _ => {}
                }
            }
            Some("content_block_delta") => {
                let Some(index) = index else {
                    return out;
                };
                let delta = &event["delta"];
                let Some(turn) = self.turn.as_mut() else {
                    return out;
                };
                let (id, field, chunk) =
                    match (turn.blocks.get_mut(&(scope, index)), delta["type"].as_str()) {
                        (Some(Block::Text(id)), Some("text_delta")) => {
                            (id.clone(), DeltaField::Text, &delta["text"])
                        }
                        (Some(Block::Thinking(id)), Some("thinking_delta")) => {
                            (id.clone(), DeltaField::Reasoning, &delta["thinking"])
                        }
                        (Some(Block::Tool { json, .. }), Some("input_json_delta")) => {
                            json.push_str(delta["partial_json"].as_str().unwrap_or(""));
                            return out;
                        }
                        _ => return out,
                    };
                out.extend(self.add(&id, field, chunk.as_str().unwrap_or(""), now));
            }
            Some("content_block_stop") => {
                let Some(index) = index else {
                    return out;
                };
                let message = self
                    .turn
                    .as_ref()
                    .and_then(|turn| turn.current.get(&scope).cloned())
                    .filter(|_| main);
                let block = self
                    .turn
                    .as_mut()
                    .and_then(|turn| turn.blocks.remove(&(scope, index)));
                match block {
                    Some(Block::Text(id)) => {
                        out.extend(self.end(&id, ItemStatus::Completed, now));
                        out.extend(self.rich(&id, now));
                    }
                    Some(Block::Thinking(id)) => {
                        out.extend(self.end(&id, ItemStatus::Completed, now));
                        let text = match self.step(&id).map(|item| &item.body) {
                            Some(ItemBody::Reasoning { text, .. }) => text.clone(),
                            _ => String::new(),
                        };
                        if let Some(message) = message {
                            self.thought(&message, &text);
                        }
                    }
                    Some(Block::Tool {
                        name,
                        id: Some(native),
                        json,
                    }) => {
                        if let Ok(input) = serde_json::from_str::<Value>(json.trim()) {
                            out.extend(self.update_tool_input(&native, &name, input, now));
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        out
    }

    fn begin_tool(
        &mut self,
        native: &str,
        name: &str,
        input: &Value,
        parent: Option<ItemId>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let mut out = Vec::new();
        if steps::changes_steps(name) {
            self.step_calls
                .insert(native.to_owned(), (name.to_owned(), input.clone()));
            return out;
        }
        if self.tools.contains_key(native)
            && self
                .turn
                .as_ref()
                .is_some_and(|turn| turn.store.get(&self.tools[native]).is_some())
        {
            return out;
        }
        let Some(turn) = self.turn.as_mut() else {
            return out;
        };
        self.tool_names.insert(native.to_owned(), name.to_owned());
        self.tool_inputs.insert(native.to_owned(), input.clone());
        let body = match name {
            "Bash" | "PowerShell" => ItemBody::Command {
                command: input["command"].as_str().unwrap_or("").to_owned(),
                cwd: None,
                output: None,
                output_truncated: false,
                exit_code: None,
                failed_output: false,
            },
            // A helper's own list is only a step of the helper.
            "TodoWrite" if parent.is_none() => ItemBody::TodoList {
                steps: steps::whole_list(input),
                explanation: None,
            },
            _ => ItemBody::Tool {
                name: name.to_owned(),
                server: mcp_server(name),
                input: input.clone(),
                output: None,
                pictures: Vec::new(),
            },
        };
        let (id, upsert) = turn.store.begin(
            body,
            Some(NativeRef::Strong(native.to_owned())),
            parent.clone(),
            now,
        );
        out.extend(upsert);
        out.extend(turn.store.update(&id, now, |item| {
            item.title = text_of(input, "description");
        }));
        self.tools.insert(native.to_owned(), id);
        if matches!(name, "Agent" | "Task") {
            let (sub, upsert) = turn.store.begin(
                ItemBody::Subagent {
                    subagent_id: native.to_owned(),
                    prompt: input["prompt"].as_str().unwrap_or("").to_owned(),
                    progress: None,
                    result: None,
                },
                Some(NativeRef::Strong(native.to_owned())),
                parent,
                now,
            );
            out.extend(upsert);
            out.extend(turn.store.update(&sub, now, |item| {
                item.title = text_of(input, "description");
            }));
            self.subagents.insert(native.to_owned(), sub);
        }
        out
    }

    fn update_tool_input(
        &mut self,
        native: &str,
        name: &str,
        input: Value,
        now: i64,
    ) -> Vec<EngineOutput> {
        let mut out = Vec::new();
        if steps::changes_steps(name) {
            self.step_calls
                .insert(native.to_owned(), (name.to_owned(), input));
            return out;
        }
        self.tool_inputs.insert(native.to_owned(), input.clone());
        if let Some(id) = self.tools.get(native).cloned() {
            let title = text_of(&input, "description");
            out.extend(self.change(&id, now, |item| {
                if title.is_some() {
                    item.title = title.clone();
                }
                match &mut item.body {
                    ItemBody::Command { command, .. } => {
                        *command = input["command"].as_str().unwrap_or("").to_owned();
                    }
                    ItemBody::TodoList { steps, .. } => *steps = steps::whole_list(&input),
                    ItemBody::Tool { input: kept, .. } => *kept = input.clone(),
                    _ => {}
                }
            }));
        }
        if matches!(name, "Agent" | "Task") {
            if let Some(sub) = self.subagents.get(native).cloned() {
                let title = text_of(&input, "description");
                out.extend(self.change(&sub, now, |item| {
                    if title.is_some() {
                        item.title = title.clone();
                    }
                    if let ItemBody::Subagent { prompt, .. } = &mut item.body {
                        *prompt = input["prompt"].as_str().unwrap_or("").to_owned();
                    }
                }));
            }
        }
        out
    }

    fn on_assistant(&mut self, value: &Value, now: i64) -> Vec<EngineOutput> {
        let mut out = Vec::new();
        let message = &value["message"];
        let main = parent_name(value).is_none();
        let model = message["model"]
            .as_str()
            .or_else(|| value["model"].as_str())
            .map(str::trim)
            .filter(|model| !model.is_empty() && !model.starts_with('<'))
            .map(str::to_owned);
        let effort = message
            .get("thinking_effort")
            .or_else(|| message.get("effort"))
            .or_else(|| value.get("thinking_effort"))
            .or_else(|| value.get("effort"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|effort| !effort.is_empty())
            .map(str::to_owned);
        // A helper can run on another model.
        if main
            && ((model.is_some() && model != self.model)
                || (effort.is_some() && effort != self.effort))
        {
            if model.is_some() {
                self.model = model;
            }
            if effort.is_some() {
                self.effort = effort;
            }
            out.push(self.session_record(StartupPhase::Ready, None));
        }
        if main {
            out.extend(self.answers_again(now));
            let rate = &value["api_error_params"]["rate_limit_info"];
            if rate.is_object() {
                // The turn's own end tells about it.
                let _ = self.limits.note(rate, now);
            }
            if let Some(turn) = self.turn.as_mut() {
                turn.last_error = text_of(value, "error");
            }
            if value.get("local_command_source").is_some() {
                if let Some(said) = self.compact_said(&message["content"], now) {
                    out.extend(said);
                    return out;
                }
            }
        }
        let parent = self.parent_of(value);
        if let (Some(turn), Some(uuid)) = (self.turn.as_mut(), value["uuid"].as_str()) {
            if parent.is_none() && !turn.record.native.message_ids.iter().any(|id| id == uuid) {
                turn.record.native.message_ids.push(uuid.to_owned());
            }
        }
        let streamed = message["id"].as_str().is_some_and(|id| {
            self.turn
                .as_ref()
                .is_some_and(|turn| turn.streamed.contains(id))
        });
        let message_id = message["id"].as_str().unwrap_or("");
        for block in message["content"].as_array().into_iter().flatten() {
            let kind = block["type"].as_str();
            if main && !streamed && kind != Some("thinking") {
                out.extend(self.said_as_thought(message_id, results::is_call(kind), now));
            }
            match kind {
                Some("thinking") if !streamed => {
                    let text = block["thinking"].as_str().unwrap_or("");
                    if main {
                        self.thought(message_id, text);
                    }
                    if text.trim().is_empty() {
                        continue;
                    }
                    if let Some(turn) = self.turn.as_mut() {
                        let (id, upsert) = turn.store.begin(
                            ItemBody::Reasoning {
                                text: text.to_owned(),
                                streaming: false,
                            },
                            None,
                            parent.clone(),
                            now,
                        );
                        out.extend(upsert);
                        out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
                    }
                }
                kind if results::is_call(kind) => {
                    if let Some(native) = block["id"].as_str() {
                        let name = &results::called(block);
                        let input = block.get("input").cloned().unwrap_or(Value::Null);
                        if self.tools.contains_key(native) {
                            out.extend(self.update_tool_input(native, name, input, now));
                        } else {
                            out.extend(self.begin_tool(native, name, &input, parent.clone(), now));
                        }
                    }
                }
                Some("text") if !streamed => {
                    let text = block["text"].as_str().unwrap_or("");
                    if text.trim().is_empty() {
                        continue;
                    }
                    if let Some(turn) = self.turn.as_mut() {
                        let (id, upsert) = turn.store.begin(
                            ItemBody::AssistantMessage {
                                text: text.to_owned(),
                                streaming: false,
                            },
                            None,
                            parent.clone(),
                            now,
                        );
                        out.extend(upsert);
                        out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
                        out.extend(crate::engine::rich_items::emit_rich_items(
                            &mut turn.store,
                            &id,
                            now,
                        ));
                    }
                }
                _ => {
                    let Some((block, beside)) = results::result_in(block) else {
                        continue;
                    };
                    let native = block["tool_use_id"].as_str().unwrap_or("").to_owned();
                    let runs = self
                        .tool_names
                        .get(&native)
                        .is_some_and(|name| name == "Bash");
                    if !self.watched.seen.remove(&native) && self.watched.on && runs {
                        out.extend(self.unguarded(now));
                    }
                    if let Some(id) = self.tools.get(&native).cloned() {
                        let said = beside.as_ref();
                        out.extend(self.on_tool_result(&native, &id, value, &block, said, now));
                    }
                }
            }
        }
        for meta in value["tool_use_meta"].as_array().into_iter().flatten() {
            out.extend(self.name_tool(meta, now));
        }
        out
    }

    /// A connector's own words for its tool.
    fn name_tool(&mut self, meta: &Value, now: i64) -> Vec<EngineOutput> {
        let id = meta["id"]
            .as_str()
            .and_then(|native| self.tools.get(native));
        let (Some(id), Some(name)) = (id.cloned(), text_of(meta, "display_name")) else {
            return Vec::new();
        };
        let nameless = self.step(&id).is_some_and(|item| {
            item.title.is_none()
                && matches!(
                    item.body,
                    ItemBody::Tool {
                        server: Some(_),
                        ..
                    }
                )
        });
        if !nameless {
            return Vec::new();
        }
        self.change(&id, now, |item| item.title = Some(name))
    }

    /// What /compact printed is about the chat, not an answer. Its own row says the same when there is one.
    fn compact_said(&mut self, content: &Value, now: i64) -> Option<Vec<EngineOutput>> {
        let turn = self.turn.as_ref().filter(|turn| turn.asks_to_compact())?;
        if turn.compaction().is_some() {
            return Some(Vec::new());
        }
        let words = words_of(content);
        Some(self.tell(NoticeLevel::Info, words.trim(), None, now))
    }

    fn on_user(&mut self, value: &Value, now: i64) -> Vec<EngineOutput> {
        let mut out = Vec::new();
        if value["isSynthetic"].as_bool() == Some(true) && parent_name(value).is_none() {
            let words = words_of(&value["message"]["content"]);
            if let Some(asked) = words.strip_prefix("Stop hook feedback:\n") {
                let words = format!("A Stop hook asked Claude to go on: {}", quoted(asked));
                return self.tell(NoticeLevel::Info, &words, None, now);
            }
            if let Some(summary_text) = value["message"]["content"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if let Some(turn) = self.turn.as_mut() {
                    if let Some(compaction_id) = turn.last_compaction_item.take() {
                        out.extend(turn.store.update(&compaction_id, now, |item| {
                            if let ItemBody::Compaction { summary, .. } = &mut item.body {
                                *summary = Some(summary_text.to_owned());
                            }
                        }));
                        return out;
                    }
                }
            }
        }
        let blocks: Vec<(Value, Option<Value>)> = value["message"]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(results::result_in)
            .collect();
        if blocks.is_empty() {
            return out;
        }
        out.extend(self.ensure_turn(now));
        let single = blocks.len() == 1;
        for (block, beside) in blocks {
            let Some(native) = block["tool_use_id"].as_str() else {
                continue;
            };
            // The words of a helper can open with an empty result for the call that started it.
            if parent_name(value) == Some(native) {
                continue;
            }
            if let Some((name, input)) = self.step_calls.remove(native) {
                let noted = noted(value).filter(|noted| single && noted.is_object());
                let parent = self.parent_of(value);
                out.extend(self.steps_changed(native, name, input, &block, noted, parent, now));
                continue;
            }
            let Some(id) = self.tools.get(native).cloned() else {
                continue;
            };
            let said = beside.as_ref().or(noted(value).filter(|_| single));
            out.extend(self.on_tool_result(native, &id, value, &block, said, now));
        }
        out
    }

    fn on_tool_result(
        &mut self,
        native: &str,
        id: &ItemId,
        value: &Value,
        block: &Value,
        said: Option<&Value>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let failed = block["is_error"].as_bool().unwrap_or(false);
        let text = results::text_of(block);
        let name = self.tool_names.get(native).cloned().unwrap_or_default();
        let input = self.tool_inputs.get(native).cloned().unwrap_or(Value::Null);
        let command = self
            .step(id)
            .is_some_and(|item| matches!(item.body, ItemBody::Command { .. }));
        if command && !failed {
            if let Some(task) = results::left_running(said, &text) {
                if let Some(task) = task {
                    self.tasks.insert(task, native.to_owned());
                }
                if !self.over.contains(native) {
                    self.left.insert(native.to_owned());
                    if !self.roster {
                        self.behind.insert(native.to_owned());
                    }
                    return Vec::new();
                }
            }
        }
        self.stop_reading(native);
        let stopping = self.turn.as_ref().is_some_and(|turn| turn.stop.is_some());
        let cut = results::cut_short(value, native, stopping);
        let status = cut.unwrap_or(if failed {
            ItemStatus::Failed
        } else {
            ItemStatus::Completed
        });
        let done = status == ItemStatus::Completed;
        let richer = said
            .filter(|_| done)
            .and_then(|said| results::richer(&name, &input, said));
        let answer = if failed {
            json!({ "isError": true, "content": text })
        } else {
            said.filter(|_| text.is_empty() && mcp_server(&name).is_some())
                .map(|said| said.get("structuredContent").unwrap_or(said).clone())
                .unwrap_or_else(|| Value::from(text.as_str()))
        };
        let shown = pictures::answered(
            self.pictures.as_deref(),
            &format!("claude:{}:{native}", self.thread),
            block["content"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default(),
        );
        let mut out = self.change(id, now, |item| {
            let mut fresh = false;
            match &mut item.body {
                ItemBody::Command {
                    output,
                    output_truncated,
                    failed_output,
                    ..
                } => {
                    *failed_output = failed;
                    // One that was cut short keeps what it had printed.
                    if cut.is_none() || output.is_none() {
                        *output = None;
                        *output_truncated = false;
                        fresh = true;
                    }
                }
                ItemBody::Tool {
                    output, pictures, ..
                } => {
                    *output = Some(answer);
                    *pictures = shown;
                }
                _ => {}
            }
            if fresh {
                item.push_output(&text);
            }
            if let Some(body) = richer {
                item.body = body;
            }
        });
        out.extend(self.end(id, status, now));
        if done {
            out.extend(self.rich(id, now));
        }
        if matches!(name.as_str(), "Agent" | "Task") {
            if let Some(sub) = self.subagents.get(native).cloned() {
                let launched = !failed
                    && (input["run_in_background"].as_bool() == Some(true)
                        || results::only_launched(said, &text));
                if !launched {
                    self.no_longer_behind(native);
                    out.extend(self.helper_answered(&sub, &text, status, now));
                } else if !self.roster && !self.over.contains(native) {
                    self.behind.insert(native.to_owned());
                }
            }
        }
        if self.workflows.contains_key(native) || workflow::launched(said) {
            if !failed && (said.is_none() || workflow::launched(said)) {
                out.extend(self.workflow_launched(native, said, now));
                if !self.roster && !self.over.contains(native) {
                    self.behind.insert(native.to_owned());
                }
            } else if let Some(run) = self.subagents.get(native).cloned() {
                self.no_longer_behind(native);
                out.extend(self.show_workflow(native, Some(status), now));
                out.extend(self.helper_answered(&run, &text, status, now));
            }
        }
        // A skill that ran as a helper gives that helper's answer.
        let skill = said.filter(|said| {
            said["status"].as_str() == Some("forked") && said["background"].as_bool() != Some(true)
        });
        if let Some(skill) = skill {
            let sub = skill["agentId"]
                .as_str()
                .and_then(|agent| self.tasks.get(agent))
                .and_then(|call| self.subagents.get(call))
                .cloned();
            if let (Some(sub), Some(answer)) = (sub, skill["result"].as_str()) {
                let status = self
                    .step(&sub)
                    .map(|item| item.status)
                    .filter(|status| status.is_terminal())
                    .unwrap_or(status);
                out.extend(self.helper_answered(&sub, answer, status, now));
            }
        }
        out
    }

    fn helper_answered(
        &mut self,
        sub: &ItemId,
        text: &str,
        status: ItemStatus,
        now: i64,
    ) -> Vec<EngineOutput> {
        let report = results::report_of(text);
        let mut out = self.change(sub, now, |item| {
            if let ItemBody::Subagent { result, .. } = &mut item.body {
                *result = Some(report);
            }
        });
        out.extend(self.end(sub, status, now));
        out.extend(self.tell_background());
        out
    }

    /// A call about the steps shows as the list itself. One that failed changed nothing and shows as what it was.
    #[allow(clippy::too_many_arguments)]
    fn steps_changed(
        &mut self,
        native: &str,
        name: String,
        input: Value,
        block: &Value,
        noted: Option<&Value>,
        parent: Option<ItemId>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let text = results::text_of(block);
        if block["is_error"].as_bool() == Some(true) {
            let (id, upsert) = turn.store.begin(
                ItemBody::Tool {
                    server: mcp_server(&name),
                    name,
                    input,
                    output: Some(json!({ "isError": true, "content": text })),
                    pictures: Vec::new(),
                },
                Some(NativeRef::Strong(native.to_owned())),
                parent,
                now,
            );
            out.extend(upsert);
            out.extend(turn.store.complete(&id, ItemStatus::Failed, now));
            return out;
        }
        let said = Value::from(text);
        if !self.steps.apply(&name, &input, noted.unwrap_or(&said)) {
            return out;
        }
        let list = self.steps.list().to_vec();
        let head = self.steps.head().map(str::to_owned);
        let (id, upsert) = turn.store.begin(
            ItemBody::TodoList {
                steps: list.clone(),
                explanation: head.clone(),
            },
            Some(NativeRef::Strong("claude-steps".to_owned())),
            None,
            now,
        );
        if upsert.is_some() {
            out.extend(upsert);
        } else {
            out.extend(turn.store.update(&id, now, |item| {
                if let ItemBody::TodoList { steps, explanation } = &mut item.body {
                    *steps = list;
                    *explanation = head;
                }
            }));
        }
        out
    }

    fn on_result(&mut self, value: &Value, now: i64) -> Vec<EngineOutput> {
        let mut out = Vec::new();
        if let Some(session) = text_of(value, "session_id") {
            if self.native_session.as_deref() != Some(session.as_str()) {
                self.native_session = Some(session);
                out.push(self.session_record(StartupPhase::Ready, None));
            }
        }
        // Claude Code also tells that some background work is over this way. It answers after that.
        let only_tells = value["origin"]["kind"].as_str() == Some("task-notification")
            && value["num_turns"].as_u64() == Some(0)
            && value["is_error"].as_bool() != Some(true);
        let reason = value["terminal_reason"].as_str().unwrap_or("");
        let aborted = matches!(reason, "aborted_tools" | "aborted_streaming");
        let goes_on = self.turn.as_ref().is_some_and(|turn| {
            // Claude stopped only to read a message that came in between.
            (only_tells && !turn.record.turn_id.as_str().contains('+'))
                || (aborted
                    && turn.stop.is_none()
                    && self
                        .steers
                        .values()
                        .any(|item| turn.store.get(item).is_some()))
        });
        if goes_on {
            return out;
        }
        let Some(mut turn) = self.turn.take() else {
            return out;
        };
        for denial in value["permission_denials"].as_array().into_iter().flatten() {
            if let Some(id) = denial["tool_use_id"]
                .as_str()
                .and_then(|native| self.tools.get(native))
            {
                if turn
                    .store
                    .get(id)
                    .is_some_and(|item| !item.status.is_terminal())
                {
                    out.extend(turn.store.complete(id, ItemStatus::Failed, now));
                }
            }
        }
        let compact = value["local_command"].as_str() == Some("compact");
        let compact_failed = compact
            && turn
                .compaction()
                .is_some_and(|item| item.status == ItemStatus::Failed);
        let failed = value["is_error"].as_bool().unwrap_or(false)
            || value["subtype"].as_str().unwrap_or("").starts_with("error")
            || matches!(value["api_error_status"].as_u64(), Some(429 | 529))
            || failed_because(reason).is_some()
            || (compact_failed && self.limits.blocked(now).is_some());
        let answered = turn.store.items().iter().any(|item| {
            item.parent_id.is_none() && matches!(item.body, ItemBody::AssistantMessage { .. })
        });
        if !failed && !aborted && !answered {
            let text = text_of(value, "result")
                .filter(|text| !turn.was_told(text) && !(compact && turn.compaction().is_some()));
            if let Some(text) = text {
                let body = if compact {
                    ItemBody::Notice {
                        level: NoticeLevel::Info,
                        message: text,
                    }
                } else {
                    ItemBody::AssistantMessage {
                        text,
                        streaming: false,
                    }
                };
                let (id, upsert) = turn.store.begin(body, None, None, now);
                out.extend(upsert);
                out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
                out.extend(crate::engine::rich_items::emit_rich_items(
                    &mut turn.store,
                    &id,
                    now,
                ));
            }
        }
        let usage = usage_of(value).map(|mut usage| {
            // The result adds up every call, and the last one alone says how full the context is.
            if turn.context.is_some() {
                usage.context_used = turn.context;
            }
            if let Some(window) = window_of(value, self.model.as_deref()) {
                usage.context_window = Some(window);
            }
            if let Some(total) = usage.cost_usd {
                usage.cost_usd = Some(if total >= self.spent {
                    total - self.spent
                } else {
                    total
                });
                self.spent = total;
            }
            usage
        });
        if let Some(usage) = usage {
            out.push(EngineOutput::UsageUpdated(usage));
        }
        let stopped = match turn.stop {
            Some(Stop::Cancel) => Some(TerminalOutcome::Cancelled),
            Some(Stop::Interrupt | Stop::Force) => Some(TerminalOutcome::Interrupted),
            None => None,
        };
        let outcome = if aborted {
            stopped.unwrap_or(TerminalOutcome::Interrupted)
        } else if !failed {
            TerminalOutcome::Completed
        } else {
            stopped.unwrap_or_else(|| TerminalOutcome::Failed {
                failure: self.failure_of(&turn, value, now),
            })
        };
        out.extend(self.finish(turn, outcome, Disposition::Reusable, usage, now));
        out
    }

    fn failure_of(&self, turn: &Turn, value: &Value, now: i64) -> Failure {
        let status = value["api_error_status"].as_u64();
        let reason = value["terminal_reason"].as_str().unwrap_or("");
        let last = turn.last_error.as_deref();
        // The same error with a 403 means that signing in again doesn't help.
        if last == Some("authentication_failed") && status != Some(403) {
            return Failure::new(
                FailureClass::SignInNeeded,
                "Claude Code isn't signed in on this computer. Sign in to it, then try again.",
            )
            .with_code("authentication_failed");
        }
        let listed = value["errors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|line| !line.starts_with("[ede_diagnostic]"))
            .collect::<Vec<_>>()
            .join("\n");
        let listed = Some(listed).filter(|text| !text.trim().is_empty());
        let known = failed_because(reason).map(str::to_owned);
        let said = text_of(value, "result").or(listed);
        // Where Claude says all went well, its words are an answer and not the reason.
        let message = if value["is_error"].as_bool() == Some(true) {
            said.or(known)
        } else {
            known.or(said)
        }
        .unwrap_or_else(|| "The turn failed.".to_owned());
        let blocked = self.limits.blocked(now);
        let limited = (blocked.is_some() || last == Some("rate_limit"))
            && matches!(status, None | Some(429))
            && matches!(reason, "" | "completed" | "api_error" | "blocking_limit");
        let failure = if limited || status == Some(429) {
            Failure::usage_limit(&message, blocked.flatten())
        } else if status == Some(529) {
            Failure {
                retryable: Some(true),
                ..Failure::new(
                    FailureClass::ProviderError,
                    "Claude is overloaded right now. Try again in a moment.",
                )
            }
        } else {
            Failure::new(FailureClass::ProviderError, &message)
        };
        match status {
            Some(status) => failure.with_code(format!("api_error_{status}")),
            None if !matches!(reason, "" | "completed") => failure.with_code(reason),
            None => failure,
        }
    }

    /// Says which messages Claude never read before the turn stopped.
    fn unread(&mut self, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_ref() else {
            return Vec::new();
        };
        let mut left: Vec<(u32, String, ItemId, String)> = self
            .steers
            .iter()
            .filter_map(|(uuid, id)| {
                let item = turn.store.get(id)?;
                let text = match &item.body {
                    ItemBody::UserMessage { text, .. } => quoted(text),
                    _ => String::new(),
                };
                Some((item.ordinal, uuid.clone(), id.clone(), text))
            })
            .collect();
        left.sort();
        let mut out = Vec::new();
        for (_, uuid, message_item, text) in left {
            self.steers.remove(&uuid);
            out.push(EngineOutput::SteerUpdated {
                message_item,
                status: SteerStatus::Cancelled,
            });
            // Older versions never say what they read.
            if self.tells_messages {
                let words = format!("Claude stopped before it read this message: {text}");
                out.extend(self.tell(NoticeLevel::Warning, &words, None, now));
            }
        }
        out
    }

    /// Ends background work that is over but was never said to be, or whose last output is still on its way.
    fn catch_up(&mut self, now: i64) -> Vec<EngineOutput> {
        let mut out = Vec::new();
        let ending: Vec<(ItemId, ItemStatus, Option<i32>)> = self
            .tails
            .values()
            .filter_map(|tail| {
                let (status, code) = tail.ending?;
                Some((tail.item.clone(), status, code))
            })
            .collect();
        for (id, status, code) in ending {
            out.extend(self.command_ended(&id, status, code, now));
        }
        let unlisted: Vec<ItemId> = self
            .old
            .iter()
            .flat_map(|turn| turn.store.items())
            .filter(|item| {
                let native = item.native.as_ref().map_or("", NativeRef::id);
                let inside = item
                    .parent_id
                    .as_ref()
                    .is_some_and(|parent| self.outlived.get(parent).is_some());
                can_outlive(&item.body)
                    && !inside
                    && self.outlived.get(&item.id).is_some()
                    && !goes_on(&self.behind, &self.tasks, native)
            })
            .map(|item| item.id.clone())
            .collect();
        for id in unlisted {
            out.extend(self.end(&id, ItemStatus::Completed, now));
        }
        out
    }

    fn finish(
        &mut self,
        turn: Turn,
        outcome: TerminalOutcome,
        disposition: Disposition,
        usage: Option<TokenUsage>,
        now: i64,
    ) -> Vec<EngineOutput> {
        self.turn = Some(turn);
        let mut out = Vec::new();
        if outcome != TerminalOutcome::Completed {
            out.extend(self.unread(now));
        }
        out.extend(self.catch_up(now));
        if disposition == Disposition::Broken {
            out.extend(self.work_lost(now));
        }
        let Some(mut turn) = self.turn.take() else {
            return out;
        };
        if let Some(id) = turn.compacting.take() {
            let running = turn
                .store
                .get(&id)
                .is_some_and(|item| !item.status.is_terminal());
            if running {
                out.extend(turn.store.complete(&id, ItemStatus::Interrupted, now));
            }
        }
        let (behind, tasks) = (&self.behind, &self.tasks);
        self.outlived.take_from(&mut turn.store, |item| {
            item.native
                .as_ref()
                .is_some_and(|native| goes_on(behind, tasks, native.id()))
        });
        // Told before the end of the turn, so that nothing calls this work done.
        out.extend(self.tell_background());
        out.extend(turn.store.settle(outcome.item_status(), now));
        let turn_items: HashSet<ItemId> = turn
            .store
            .items()
            .iter()
            .map(|item| item.id.clone())
            .collect();
        let dropped: Vec<RequestId> = self
            .pending
            .iter()
            .filter(|(_, pending)| turn_items.contains(pending.item()))
            .map(|(id, _)| id.clone())
            .collect();
        for id in dropped {
            if let Some(pending) = self.pending.remove(&id) {
                self.natives.remove(pending.native());
            }
        }
        turn.record.status = outcome.turn_status();
        turn.record.ended_at_ms = Some(now);
        turn.record.waiting_on = None;
        if usage.is_some() {
            turn.record.usage = usage;
        }
        out.push(EngineOutput::TurnUpdated(turn.record.clone()));
        out.push(EngineOutput::Terminal(TurnTerminal {
            thread_id: self.thread.clone(),
            turn_id: turn.record.turn_id.clone(),
            outcome,
            disposition,
            prompt_dropped: false,
        }));
        let outlived = &self.outlived;
        let keeps = |turn: &Turn| {
            turn.store
                .items()
                .iter()
                .any(|item| outlived.get(&item.id).is_some())
        };
        self.tails.retain(|_, tail| {
            let kept = outlived.get(&tail.item).is_some();
            if !kept {
                tail.stop.store(true, Ordering::SeqCst);
            }
            kept
        });
        if keeps(&turn) {
            self.old.retain(keeps);
            self.old.push(turn);
        }
        self.drop_workflows(false);
        self.held.clear();
        self.over.clear();
        out
    }

    pub fn process_ended(&mut self, now: i64) -> Vec<EngineOutput> {
        self.asking.clear();
        let Some(turn) = self.turn.take() else {
            return self.work_lost(now);
        };
        let outcome = match turn.stop {
            Some(Stop::Cancel) => TerminalOutcome::Cancelled,
            Some(Stop::Interrupt | Stop::Force) => TerminalOutcome::Interrupted,
            None => TerminalOutcome::Failed {
                failure: Failure::new(FailureClass::TransportError, STOPPED_BEFORE_ANSWER),
            },
        };
        self.finish(turn, outcome, Disposition::Broken, None, now)
    }

    pub fn failed_to_send(&mut self, message: &str, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.take() else {
            return Vec::new();
        };
        let outcome = TerminalOutcome::Failed {
            failure: Failure::new(FailureClass::TransportError, message),
        };
        self.finish(turn, outcome, Disposition::Broken, None, now)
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
        let open = self.pending.keys().next().cloned();
        turn.record.waiting_on = open.clone();
        if open.is_none() {
            turn.record.status = TurnStatus::Running;
        }
        self.turn_record()
    }

    fn next_request(&mut self, native: &str) -> Option<RequestId> {
        let turn = self.turn.as_ref()?;
        self.request_ordinal += 1;
        Some(derive_request_id(
            &turn.record.turn_id,
            Some(native),
            self.request_ordinal,
        ))
    }

    fn on_control_request(&mut self, value: &Value, now: i64) -> Vec<Effect> {
        let request = &value["request"];
        let Some(native) = value["request_id"].as_str().filter(|id| !id.is_empty()) else {
            return Vec::new();
        };
        if request["subtype"] == "hook_callback" {
            return self.on_step(native, request);
        }
        let mut effects: Vec<Effect> = self.ensure_turn(now).into_iter().map(Effect::Out).collect();
        match request["subtype"].as_str().unwrap_or("") {
            "can_use_tool" => {
                let tool = request["tool_name"].as_str().unwrap_or("").to_owned();
                let input = request.get("input").cloned().unwrap_or(Value::Null);
                if tool == "AskUserQuestion" {
                    effects.extend(self.ask_question(native, input, now));
                } else if tool == "ExitPlanMode"
                    && input["plan"]
                        .as_str()
                        .is_some_and(|plan| !plan.trim().is_empty())
                {
                    effects.extend(self.propose_plan(native, input, now));
                } else {
                    let suggestions = request
                        .get("permission_suggestions")
                        .cloned()
                        .unwrap_or(Value::Null);
                    let kind = claude_kind(&tool);
                    let rule = rule_of(&tool, &input, &suggestions);
                    let context = self.ask_context(kind, rule.clone());
                    let wall = request["tool_use_id"]
                        .as_str()
                        .and_then(|step| self.watched.walls.remove(step));
                    let once_only = wall.is_some()
                        || request["suppress_always_allow_rule"].as_bool() == Some(true);
                    let granted = !once_only && self.grants.find(&context).is_some();
                    if granted && crate::engine::guard::gate::may_skip(kind, &tool, &input) {
                        effects.push(Effect::Write(answers::control_response(
                            native,
                            answers::allow(&input),
                        )));
                        return effects;
                    }
                    let Some(turn) = self.turn.as_ref() else {
                        effects.push(Effect::Write(answers::control_response(
                            native,
                            answers::deny(answers::DENIED),
                        )));
                        return effects;
                    };
                    let ask = GateAsk {
                        engine: EngineKind::Claude,
                        thread: self.thread.clone(),
                        turn: turn.record.turn_id.clone(),
                        kind,
                        tool: tool.clone(),
                        input: input.clone(),
                        rule: rule.clone().filter(|_| !once_only),
                        plan_approved: turn.plan_approved,
                    };
                    let reason = reason_of(request, &summary(&tool, &input));
                    self.asking.insert(
                        native.to_owned(),
                        Asking {
                            tool,
                            input,
                            suggestions,
                            kind,
                            rule,
                            elicitation: false,
                            once_only,
                            tool_use: request["tool_use_id"].as_str().map(str::to_owned),
                            reason,
                            wall,
                        },
                    );
                    effects.push(Effect::Gate {
                        native: native.to_owned(),
                        ask,
                        granted,
                    });
                }
            }
            "elicitation" => {
                let server = request["mcp_server_name"].as_str().unwrap_or("").to_owned();
                let message = request["message"].as_str().unwrap_or("").to_owned();
                let consent_only =
                    consent_only(request.get("requested_schema"), request["mode"].as_str());
                let input = json!({ "message": message, "consentOnly": consent_only });
                let Some(turn) = self.turn.as_ref() else {
                    effects.push(Effect::Write(answers::control_response(
                        native,
                        answers::elicitation(false),
                    )));
                    return effects;
                };
                let ask = GateAsk {
                    engine: EngineKind::Claude,
                    thread: self.thread.clone(),
                    turn: turn.record.turn_id.clone(),
                    kind: RequestKind::McpElicitation,
                    tool: server.clone(),
                    input: input.clone(),
                    rule: None,
                    plan_approved: turn.plan_approved,
                };
                self.asking.insert(
                    native.to_owned(),
                    Asking {
                        reason: Some(server.clone()),
                        tool: server,
                        input,
                        suggestions: Value::Null,
                        kind: RequestKind::McpElicitation,
                        rule: None,
                        elicitation: true,
                        once_only: false,
                        tool_use: None,
                        wall: None,
                    },
                );
                effects.push(Effect::Gate {
                    native: native.to_owned(),
                    ask,
                    granted: false,
                });
            }
            other => effects.push(Effect::Write(answers::control_error(
                native,
                &format!("unsupported control request subtype: {other}"),
            ))),
        }
        effects
    }

    fn ask_context(&self, kind: RequestKind, rule: Option<String>) -> AskContext {
        AskContext {
            engine: EngineKind::Claude,
            thread: self.thread.clone(),
            kind,
            rule,
        }
    }

    fn ask_question(&mut self, native: &str, input: Value, now: i64) -> Vec<Effect> {
        let Some(request) = self.next_request(native) else {
            return vec![Effect::Write(answers::control_response(
                native,
                answers::deny(answers::DENIED),
            ))];
        };
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let (item, upsert) = turn.store.begin(
            ItemBody::InputRequest {
                request_id: request.clone(),
                questions: questions_of(&input),
                answers: None,
                by_user: None,
            },
            Some(NativeRef::Strong(native.to_owned())),
            None,
            now,
        );
        let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
        self.pending.insert(
            request.clone(),
            Pending::Question {
                native: native.to_owned(),
                input,
                item,
            },
        );
        self.natives.insert(native.to_owned(), request.clone());
        out.extend(self.waiting(&request));
        out.into_iter().map(Effect::Out).collect()
    }

    fn propose_plan(&mut self, native: &str, input: Value, now: i64) -> Vec<Effect> {
        let Some(request) = self.next_request(native) else {
            return Vec::new();
        };
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let (item, upsert) = turn.store.begin(
            ItemBody::ProposedPlan {
                plan_id: format!("claude/{native}"),
                markdown: input["plan"].as_str().unwrap_or("").to_owned(),
                streaming: false,
                review: PlanReviewState::Waiting {
                    request_id: request.clone(),
                },
            },
            Some(NativeRef::Strong(native.to_owned())),
            None,
            now,
        );
        let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
        out.extend(
            turn.store
                .update(&item, now, |item| item.status = ItemStatus::Waiting),
        );
        self.pending.insert(
            request.clone(),
            Pending::Plan {
                native: native.to_owned(),
                input,
                item,
            },
        );
        self.natives.insert(native.to_owned(), request.clone());
        out.extend(self.waiting(&request));
        out.into_iter().map(Effect::Out).collect()
    }

    pub fn gate_result(&mut self, native: &str, verdict: GateVerdict, now: i64) -> Vec<Effect> {
        let Some(mut asking) = self.asking.remove(native) else {
            return Vec::new();
        };
        let answer =
            |response: Value| vec![Effect::Write(answers::control_response(native, response))];
        // What the guard held before stays held, whatever a mode says now.
        let verdict = match (verdict, asking.wall.take()) {
            (refused @ GateVerdict::Deny(_), _) => refused,
            (GateVerdict::Hold(why), _) | (_, Some(why)) => {
                asking.once_only = true;
                asking.reason = Some(why);
                GateVerdict::Ask
            }
            (verdict, None) => verdict,
        };
        match verdict {
            GateVerdict::Allow if asking.elicitation => answer(answers::elicitation(true)),
            GateVerdict::Allow => answer(answers::allow(&asking.input)),
            GateVerdict::Deny(_) if asking.elicitation => answer(answers::elicitation(false)),
            GateVerdict::Deny(message) => answer(answers::deny(&message)),
            GateVerdict::Ask | GateVerdict::Hold(_) => {
                let Some(request) = self.next_request(native) else {
                    return answer(if asking.elicitation {
                        answers::elicitation(false)
                    } else {
                        answers::deny(answers::DENIED)
                    });
                };
                let target = asking
                    .tool_use
                    .as_deref()
                    .and_then(|tool_use| self.tools.get(tool_use))
                    .cloned();
                let Some(turn) = self.turn.as_mut() else {
                    return Vec::new();
                };
                let (item, upsert) = turn.store.begin(
                    ItemBody::ApprovalRequest {
                        request_id: request.clone(),
                        kind: asking.kind,
                        prompt: if asking.elicitation {
                            asking.input["message"].as_str().unwrap_or("").to_owned()
                        } else {
                            summary(&asking.tool, &asking.input)
                        },
                        reason: asking.reason,
                        options: if asking.once_only {
                            once_only_options()
                        } else {
                            Vec::new()
                        },
                        target_item: target,
                        action: Some(crate::engine::approval_action::ApprovalAction::claude(
                            &asking.tool,
                            &asking.input,
                            asking.kind,
                        )),
                        answer: None,
                    },
                    Some(NativeRef::Strong(native.to_owned())),
                    None,
                    now,
                );
                let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
                self.pending.insert(
                    request.clone(),
                    Pending::Approval {
                        native: native.to_owned(),
                        input: asking.input,
                        suggestions: asking.suggestions,
                        item,
                        kind: asking.kind,
                        rule: asking.rule,
                        elicitation: asking.elicitation,
                        once_only: asking.once_only,
                    },
                );
                self.natives.insert(native.to_owned(), request.clone());
                out.extend(self.waiting(&request));
                out.into_iter().map(Effect::Out).collect()
            }
        }
    }

    fn cancel_native(&mut self, native: &str, now: i64) -> Vec<EngineOutput> {
        let Some(request) = self.natives.remove(native) else {
            return Vec::new();
        };
        let Some(pending) = self.pending.remove(&request) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(turn) = self.turn.as_mut() {
            out.extend(
                turn.store
                    .complete(pending.item(), ItemStatus::Cancelled, now),
            );
        }
        out.extend(self.resumed());
        out
    }

    pub fn request_for_native(&self, native: &str) -> Option<RequestId> {
        self.natives.get(native).cloned()
    }

    pub fn answer(
        &mut self,
        request: &RequestId,
        answer: RequestAnswer,
        by: &str,
        now: i64,
    ) -> Result<Vec<Effect>, &'static str> {
        let pending = self.pending.get(request).cloned().ok_or("unknown")?;
        let mut out: Vec<Effect> = Vec::new();
        let write = |native: &str, response: Value| {
            Effect::Write(answers::control_response(native, response))
        };
        match (&pending, answer) {
            (
                Pending::Approval {
                    native,
                    input,
                    suggestions,
                    item,
                    kind,
                    rule,
                    elicitation,
                    once_only,
                },
                RequestAnswer::Approval(decision),
            ) => {
                let decision = if *once_only {
                    only_once(decision)
                } else {
                    decision
                };
                let response = if *elicitation {
                    answers::elicitation(decision.allows())
                } else {
                    answers::approval(&decision, input, suggestions)
                };
                out.push(write(native, response));
                if let Some(grant) =
                    self.grants
                        .record(&self.ask_context(*kind, rule.clone()), &decision, now)
                {
                    if decision == ApprovalDecision::AllowAlways {
                        out.push(Effect::Granted(grant));
                    }
                }
                if decision == ApprovalDecision::Cancel {
                    self.set_stop(Stop::Cancel);
                }
                let recorded = ApprovalAnswer {
                    decision: decision.clone(),
                    by_user: by.to_owned(),
                    at_ms: now,
                };
                if let Some(turn) = self.turn.as_mut() {
                    out.extend(
                        turn.store
                            .update(item, now, |item| {
                                if let ItemBody::ApprovalRequest { answer, .. } = &mut item.body {
                                    *answer = Some(recorded.clone());
                                }
                                item.finish(ItemStatus::Completed, now);
                            })
                            .map(Effect::Out),
                    );
                }
            }
            (
                Pending::Question {
                    native,
                    input,
                    item,
                },
                RequestAnswer::Input(answers_value),
            ) => {
                out.push(write(
                    native,
                    answers::question(input, answers_value.clone()),
                ));
                let by = by.to_owned();
                if let Some(turn) = self.turn.as_mut() {
                    out.extend(
                        turn.store
                            .update(item, now, |item| {
                                if let ItemBody::InputRequest {
                                    answers, by_user, ..
                                } = &mut item.body
                                {
                                    *answers = Some(answers_value.clone());
                                    *by_user = Some(by.clone());
                                }
                                item.finish(ItemStatus::Completed, now);
                            })
                            .map(Effect::Out),
                    );
                }
            }
            (Pending::Question { native, item, .. }, RequestAnswer::Approval(decision))
                if !decision.allows() =>
            {
                out.push(write(
                    native,
                    answers::deny(&crate::engine::approvals::declined_message(decision.note())),
                ));
                if decision == ApprovalDecision::Cancel {
                    self.set_stop(Stop::Cancel);
                }
                if let Some(turn) = self.turn.as_mut() {
                    out.extend(
                        turn.store
                            .complete(item, ItemStatus::Cancelled, now)
                            .map(Effect::Out),
                    );
                }
            }
            (
                Pending::Plan {
                    native,
                    input,
                    item,
                },
                RequestAnswer::Plan(decision),
            ) => {
                let by = by.to_owned();
                let (response, review) = match &decision {
                    PlanDecision::Approve => (
                        answers::allow(input),
                        PlanReviewState::Approved {
                            by_user: Some(by.clone()),
                        },
                    ),
                    PlanDecision::KeepPlanning { note } => (
                        answers::keep_planning(note.as_deref()),
                        PlanReviewState::KeepPlanning {
                            note: note.clone(),
                            by_user: Some(by.clone()),
                        },
                    ),
                };
                out.push(write(native, response));
                if let Some(turn) = self.turn.as_mut() {
                    if decision == PlanDecision::Approve {
                        turn.plan_approved = true;
                    }
                    out.extend(
                        turn.store
                            .update(item, now, |item| {
                                if let ItemBody::ProposedPlan { review: kept, .. } = &mut item.body
                                {
                                    *kept = review.clone();
                                }
                                item.finish(ItemStatus::Completed, now);
                            })
                            .map(Effect::Out),
                    );
                }
            }
            _ => return Err("mismatch"),
        }
        self.pending.remove(request);
        self.natives.remove(pending.native());
        out.extend(self.resumed().map(Effect::Out));
        Ok(out)
    }

    pub fn notice(&mut self, message: &str, now: i64) -> Vec<EngineOutput> {
        self.tell(NoticeLevel::Info, message, None, now)
    }

    fn tell(
        &mut self,
        level: NoticeLevel,
        message: &str,
        native: Option<NativeRef>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut().filter(|_| !message.is_empty()) else {
            return Vec::new();
        };
        let (id, Some(upsert)) = turn.store.begin(
            ItemBody::Notice {
                level,
                message: message.to_owned(),
            },
            native,
            None,
            now,
        ) else {
            return Vec::new();
        };
        let mut out = vec![upsert];
        out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
        out
    }

    pub fn mark_wrote(&mut self) {
        if let Some(turn) = self.turn.as_mut() {
            turn.wrote = true;
        }
    }
}

pub fn consent_only(schema: Option<&Value>, mode: Option<&str>) -> bool {
    if mode.is_some_and(|mode| mode != "form") {
        return false;
    }
    let Some(schema) = schema.filter(|schema| !schema.is_null()) else {
        return true;
    };
    match schema.get("properties") {
        None | Some(Value::Null) => true,
        Some(Value::Object(properties)) => properties.is_empty(),
        Some(_) => false,
    }
}
