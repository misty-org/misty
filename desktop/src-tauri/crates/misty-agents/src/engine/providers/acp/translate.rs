use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use crate::engine::approvals::{
    declined_message, once_only_options, only_once, pick_option, ApprovalDecision, ApprovalOption,
    AskContext, Grant, Grants, OptionKind, RequestKind, DECLINED,
};
use crate::engine::engine::EngineKind;
use crate::engine::gate::{GateAsk, GateVerdict};
use crate::engine::harness::{PlanDecision, RequestAnswer, TurnInput};
use crate::engine::ids::{ItemId, NativeRef, RequestId, ThreadId, TurnId};
use crate::engine::items::{
    Attachment, InputIntent, Item, ItemBody, ItemStatus, NoticeLevel, PlanReviewState, Question,
    TodoStep, COMMAND_OUTPUT_CAP,
};
use crate::engine::outlived::Outlived;
use crate::engine::output::{
    DeltaField, Disposition, EngineOutput, Failure, FailureClass, McpReport, Retry, SessionRecord,
    StartupPhase, SteerStatus, TerminalOutcome,
};
use crate::engine::turn_book::{OpenTurn, Stop, TurnBook};
use crate::engine::usage::{token_count, TokenUsage};

use super::agent::{Extension, Flavor};
use super::calls::{self, Call, CallState};
use super::dialect::{self, Dialect, Helper, Told};
use super::{client_policy, failures, rpc};

#[path = "afterwards.rs"]
mod afterwards;
#[path = "helpers.rs"]
mod helpers;

pub const STOPPED_BEFORE_ANSWER: &str = "The engine stopped before it answered.";
pub const REFUSED: &str = "The engine refused to answer.";
const CUT_OFF: &str = "The answer was cut off, because it reached the model\u{2019}s limit.";
const TOO_MANY_STEPS: &str =
    "The agent stopped, because it reached its limit of steps for one turn. Send a message to let it go on.";
pub const WRITE_REFUSED: i64 = -32000;

fn write_options() -> Vec<ApprovalOption> {
    vec![
        ApprovalOption {
            id: "allow".to_owned(),
            label: "Allow".to_owned(),
            warning: None,
            kind: OptionKind::AllowOnce,
        },
        ApprovalOption {
            id: "deny".to_owned(),
            label: "Deny".to_owned(),
            warning: None,
            kind: OptionKind::RejectOnce,
        },
    ]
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
    Granted(Grant),
    CancelPrompt,
    /// The turn is over although its prompt has no answer yet.
    LetPromptGo,
    FsWrite {
        id: Value,
        params: Value,
    },
}

#[derive(Clone, Debug)]
enum Pending {
    Approval {
        id: Value,
        item: ItemId,
        kind: RequestKind,
        rule: Option<String>,
        options: Vec<ApprovalOption>,
        touched: Vec<String>,
        write: Option<Value>,
        /// The guard holds it, so a yes counts for this one time.
        held: bool,
    },
    Question {
        id: Value,
        item: ItemId,
        context: Value,
    },
    Plan {
        id: Value,
        item: ItemId,
    },
}

impl Pending {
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
    id: Value,
    call: Value,
    kind: RequestKind,
    card: dialect::Card,
    rule: Option<String>,
    options: Vec<ApprovalOption>,
    tool: Option<String>,
    touched: Vec<String>,
    write: Option<Value>,
    /// Why the guard holds it. It may be allowed this once.
    wall: Option<String>,
}

/// The message being written, and the agent's ID for it.
#[derive(Clone, Debug)]
struct Writing {
    item: ItemId,
    message: Option<String>,
}

#[derive(Default)]
pub struct Own {
    text: Option<Writing>,
    thought: Option<Writing>,
    /// Messages by the agent's own ID, each with the items it is spread over.
    messages: HashMap<(bool, String), Vec<ItemId>>,
    /// Plans by the agent's own ID. Most agents keep one and give it none.
    plans: HashMap<String, ItemId>,
    /// Kinds of update Misty can't show, each told once.
    unknown: HashSet<String>,
    asked_to_act: bool,
    usage: Option<TokenUsage>,
    plan_approved: bool,
    written: Vec<String>,
    /// Why the turn failed, when the agent said so before its answer.
    failure: Option<Failure>,
    /// Why it fails, if it does.
    hint: Option<Failure>,
    /// The agent began this turn by itself.
    woken: bool,
    /// When the agent last did something, and whether that reply is still going.
    heard: i64,
    replying: bool,
    /// For an agent that says when it works and when it is done.
    worked: bool,
    idle_at: Option<i64>,
    /// What the session had cost before this turn.
    cost_before: Option<f64>,
}

type Turn = OpenTurn<Own>;

enum PlanTold {
    Steps(Vec<TodoStep>),
    Words(String),
    Removed,
}

/// What a running command printed since its row was last drawn, when nothing else about it changed.
fn grown_output(shown: Option<&ItemBody>, now: &ItemBody) -> Option<String> {
    let (
        Some(ItemBody::Command {
            command: before,
            output: old,
            output_truncated: false,
            ..
        }),
        ItemBody::Command {
            command,
            output: Some(new),
            output_truncated: false,
            ..
        },
    ) = (shown, now)
    else {
        return None;
    };
    let more = new.strip_prefix(old.as_deref().unwrap_or(""))?;
    (before == command && !more.is_empty() && new.len() <= COMMAND_OUTPUT_CAP)
        .then(|| more.to_owned())
}

/// Whether the guard sees the agent's steps.
#[derive(Default)]
struct Shown {
    on: bool,
    seen: bool,
    told: bool,
    /// The person has to hear that it doesn't, once a turn is open.
    owed: bool,
}

pub struct State {
    shown: Shown,
    engine: EngineKind,
    flavor: Flavor,
    pub book: TurnBook<Own>,
    session: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    mcp: Option<McpReport>,
    tools: HashMap<String, ItemId>,
    calls: HashMap<String, Call>,
    helpers: HashMap<String, ItemId>,
    /// What each helper last said, by the call that started it.
    helper_words: HashMap<String, String>,
    waiting_helpers: Vec<String>,
    children: HashMap<String, String>,
    pending: HashMap<RequestId, Pending>,
    asking: HashMap<String, Asking>,
    grants: Grants,
    /// Commands allowed in this turn that the agent will ask about once more.
    asked_again: Vec<String>,
    context: Option<(u64, Option<u64>)>,
    loading: bool,
    folder: Option<std::path::PathBuf>,
    /// Where pictures of steps go. Without it none are kept.
    pictures: Option<std::path::PathBuf>,
    dialect: Box<dyn Dialect>,
    /// Calls that started a helper which goes on after them.
    background: HashSet<String>,
    outlived: Outlived,
    outlived_heard: i64,
    /// Calls that wait for a time to come.
    timers: HashSet<String>,
    /// Misty ended the last turn before its prompt was answered.
    held: bool,
    told_background: u32,
    /// The agent can add to the last turn by itself.
    may_wake: bool,
    /// Someone looks at `due` from time to time.
    watched: bool,
    /// What the session cost so far. An old session may have cost something before.
    cost: Option<f64>,
    resumed: bool,
}

fn tool_call_id(update: &Value) -> Option<String> {
    update
        .get("toolCallId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
}

fn tool_title(update: &Value) -> Option<String> {
    update
        .get("title")
        .and_then(Value::as_str)
        .or_else(|| update.get("kind").and_then(Value::as_str))
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_owned)
}

// Keep a bounded plain-text warning, never the provider's metadata object.
fn option_warning(option: &Value) -> Option<String> {
    // Each agent puts its own name in front of it.
    let warning = option["_meta"]
        .as_object()?
        .iter()
        .find_map(|(key, value)| key.ends_with(".security.warning").then_some(value))?;
    let text = ["message", "title"].iter().find_map(|key| {
        warning[*key]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    })?;
    let mut plain = String::new();
    let mut units = 0;
    for ch in text.chars() {
        let ch = match ch {
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => continue,
            c if c.is_control() => ' ',
            c => c,
        };
        units += ch.len_utf16();
        if units > 512 {
            while units - ch.len_utf16() > 509 {
                units -= plain.pop()?.len_utf16();
            }
            plain.push_str("...");
            break;
        }
        plain.push(ch);
    }
    (!plain.trim().is_empty()).then_some(plain)
}

pub fn options_of(params: &Value) -> Vec<ApprovalOption> {
    params["options"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|option| {
            let id = option["optionId"].as_str()?.to_owned();
            if id.trim().is_empty() {
                return None;
            }
            let kind = option["kind"].as_str().unwrap_or("");
            let name = option["name"].as_str().filter(|name| *name != id);
            // Some agents name an option only by its ID.
            let label = name.unwrap_or(match kind {
                "allow_once" => "Allow",
                "allow_always" => "Always allow",
                "reject_once" => "Deny",
                "reject_always" => "Always deny",
                _ => &id,
            });
            Some(ApprovalOption {
                warning: option_warning(option),
                label: label.to_owned(),
                kind: OptionKind::from_acp(kind),
                id,
            })
        })
        .collect()
}

/// What a session cost so far, in dollars.
fn cost_of(update: &Value) -> Option<f64> {
    update["cost"]["amount"]
        .as_f64()
        .filter(|_| update["cost"]["currency"] == "USD")
}

/// `apart` when the agent leaves the cached part out of its input. The total tells it for the others that do.
fn usage_of(result: &Value, apart: bool) -> Option<TokenUsage> {
    let usage = [
        &result["usage"],
        &result["_meta"]["usage"],
        &result["_meta"],
    ]
    .into_iter()
    .find(|usage| usage.is_object() && !usage["inputTokens"].is_null())?;
    let input = token_count(&usage["inputTokens"]);
    let cached = token_count(&usage["cachedReadTokens"]);
    let write =
        token_count(&usage["cachedWriteTokens"]).max(token_count(&usage["cacheCreationTokens"]));
    let output = token_count(&usage["outputTokens"]);
    let reasoning =
        token_count(&usage["thoughtTokens"]).max(token_count(&usage["reasoningTokens"]));
    let total = token_count(&usage["totalTokens"]);
    let whole = input.saturating_add(output);
    let kept = cached.saturating_add(write);
    let sums = |sum: u64| kept > 0 && (total == sum || total == sum.saturating_add(reasoning));
    let apart = apart || (sums(whole.saturating_add(kept)) && !sums(whole));
    let counted = if apart {
        whole.saturating_add(kept)
    } else {
        whole
    };
    // Some agents leave the thoughts out of the output.
    let thoughts = if total == counted.saturating_add(reasoning) {
        reasoning
    } else {
        0
    };
    Some(TokenUsage::from_buckets(
        if apart {
            input
        } else {
            input.saturating_sub(kept)
        },
        cached,
        write,
        output.saturating_add(thoughts),
        reasoning,
    ))
}

impl State {
    pub fn new(
        engine: EngineKind,
        flavor: Flavor,
        thread: ThreadId,
        session: Option<String>,
    ) -> Self {
        Self {
            shown: Shown::default(),
            engine,
            flavor,
            book: TurnBook::new(thread),
            session,
            model: None,
            effort: None,
            mcp: None,
            tools: HashMap::new(),
            calls: HashMap::new(),
            helpers: HashMap::new(),
            helper_words: HashMap::new(),
            waiting_helpers: Vec::new(),
            children: HashMap::new(),
            pending: HashMap::new(),
            asking: HashMap::new(),
            grants: Grants::default(),
            asked_again: Vec::new(),
            context: None,
            loading: false,
            folder: None,
            pictures: None,
            dialect: flavor.dialect(),
            background: HashSet::new(),
            outlived: Outlived::default(),
            outlived_heard: 0,
            timers: HashSet::new(),
            held: false,
            told_background: 0,
            may_wake: false,
            watched: false,
            cost: None,
            resumed: false,
        }
    }

    pub fn set_folder(&mut self, folder: std::path::PathBuf) {
        self.folder = Some(folder);
    }

    pub fn set_pictures(&mut self, folder: Option<std::path::PathBuf>) {
        self.pictures = folder;
    }

    fn path_key(&self, path: &str) -> String {
        let candidate = std::path::Path::new(path);
        let joined = match (&self.folder, candidate.is_absolute()) {
            (Some(folder), false) => folder.join(candidate),
            _ => candidate.to_path_buf(),
        };
        client_policy::real_path(&joined)
            .map(|real| real.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_owned())
    }

    fn touched(&self, call: &Value, kind: RequestKind) -> Vec<String> {
        if kind != RequestKind::FileChange {
            return Vec::new();
        }
        match client_policy::touches(call) {
            client_policy::Touches::Paths(paths) => {
                paths.iter().map(|path| self.path_key(path)).collect()
            }
            client_policy::Touches::Unknown => Vec::new(),
        }
    }

    fn allow_writes(&mut self, paths: &[String]) {
        if let Some(turn) = self.book.turn.as_mut() {
            for path in paths {
                if !turn.own.written.contains(path) {
                    turn.own.written.push(path.clone());
                }
            }
        }
    }

    pub fn on_fs_write(&mut self, id: &Value, params: &Value, passes: bool) -> Vec<Effect> {
        let Some(path) = params["path"]
            .as_str()
            .filter(|path| !path.trim().is_empty())
        else {
            return vec![Effect::Write(rpc::error(
                id,
                rpc::INVALID_PARAMS,
                "fs/write_text_file missing path",
            ))];
        };
        if passes {
            return vec![Effect::FsWrite {
                id: id.clone(),
                params: params.clone(),
            }];
        }
        let key = self.path_key(path);
        let Some(turn) = self.book.turn.as_mut() else {
            return vec![Effect::Write(rpc::error(
                id,
                rpc::INVALID_REQUEST,
                "No turn is running.",
            ))];
        };
        if let Some(at) = turn.own.written.iter().position(|kept| *kept == key) {
            turn.own.written.remove(at);
            return vec![Effect::FsWrite {
                id: id.clone(),
                params: params.clone(),
            }];
        }
        let plan_approved = turn.own.plan_approved;
        let turn_id = turn.record.turn_id.clone();
        let native = rpc::id_key(id);
        let call = json!({
            "toolCallId": format!("fs-write:{native}"),
            "kind": "edit",
            "title": format!("Write {path}"),
            "locations": [{ "path": path }],
            "rawInput": { "path": path, "content": params["content"] },
        });
        let kind = RequestKind::FileChange;
        let rule = client_policy::rule_of(&call);
        if self
            .grants
            .find(&self.ask_context(kind, rule.clone()))
            .is_some()
        {
            return vec![Effect::FsWrite {
                id: id.clone(),
                params: params.clone(),
            }];
        }
        let ask = GateAsk {
            engine: self.engine,
            thread: self.book.thread.clone(),
            turn: turn_id,
            kind,
            tool: "Write".to_owned(),
            input: call.clone(),
            rule: rule.clone(),
            plan_approved,
        };
        self.asking.insert(
            native.clone(),
            Asking {
                id: id.clone(),
                call,
                kind,
                card: dialect::Card::default(),
                rule,
                options: write_options(),
                tool: None,
                touched: Vec::new(),
                write: Some(params.clone()),
                wall: None,
            },
        );
        vec![Effect::Gate {
            native,
            ask,
            granted: false,
        }]
    }

    pub fn native_session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    /// The agent took a message for the running turn, which it reads later.
    pub fn steer_taken(&mut self, message: &str) {
        self.dialect.took(message);
    }

    /// Whether the agent has begun with the prompt.
    pub fn prompt_began(&self) -> bool {
        self.dialect.began()
    }

    /// Shows that the agent makes the chat shorter, and how that ended.
    pub fn compacting(&mut self, status: &str, now: i64) -> Vec<EngineOutput> {
        self.compaction(&json!({ "compactionId": "asked", "status": status }), now)
    }

    pub fn stop(&self) -> Option<Stop> {
        self.book.turn.as_ref()?.stop
    }

    pub fn set_stop(&mut self, stop: Stop) {
        // The first stop counts, and a person's own one before a steer.
        if stop == Stop::Force || matches!(self.stop(), None | Some(Stop::Steer)) {
            self.book.set_stop(stop);
        }
    }

    pub fn clear_steer_stop(&mut self) {
        if let Some(turn) = self.book.turn.as_mut() {
            if turn.stop == Some(Stop::Steer) {
                turn.stop = None;
            }
        }
    }

    pub fn has_request(&self, request: &RequestId) -> bool {
        self.pending.contains_key(request)
    }

    pub fn grants(&self) -> &Grants {
        &self.grants
    }

    fn session_record(&self, phase: StartupPhase) -> EngineOutput {
        EngineOutput::SessionUpdated(SessionRecord {
            thread_id: self.book.thread.clone(),
            native_session_id: self.session.clone(),
            model: self.model.clone(),
            effort: self.effort.clone(),
            phase,
            runtime: None,
            interaction: None,
            mcp: self.mcp.clone(),
        })
    }

    pub fn opened(
        &mut self,
        session: &str,
        model: Option<String>,
        effort: Option<String>,
        mcp: Option<McpReport>,
    ) -> Vec<EngineOutput> {
        if self.session.as_deref() != Some(session) {
            self.resumed = false;
            self.cost = None;
        }
        self.session = Some(session.to_owned());
        if model.is_some() {
            self.model = model;
        }
        if effort.is_some() {
            self.effort = effort;
        }
        if mcp.is_some() {
            self.mcp = mcp;
        }
        vec![self.session_record(StartupPhase::Ready)]
    }

    pub fn begin_turn(&mut self, input: &TurnInput, now: i64) -> Vec<EngineOutput> {
        self.may_wake = false;
        self.dialect.begin_turn();
        let own = self.own();
        self.book.begin(input, None, own, now)
    }

    fn own(&self) -> Own {
        Own {
            cost_before: self.cost.or((!self.resumed).then_some(0.0)),
            ..Own::default()
        }
    }

    pub fn pause_for_steer(
        &mut self,
        result: &Result<Value, rpc::RpcError>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let usage = result.as_ref().ok().and_then(|value| self.usage(value));
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        let mut out = Self::close_text(turn, now);
        if let Some(usage) = usage {
            turn.own.usage = Some(usage);
            out.push(EngineOutput::UsageUpdated(usage));
        }
        if turn.stop == Some(Stop::Steer) {
            turn.stop = None;
        }
        out
    }

    /// What the open turn cost so far.
    fn spent(&self) -> Option<f64> {
        let (cost, before) = (self.cost?, self.book.turn.as_ref()?.own.cost_before?);
        Some(if cost < before { cost } else { cost - before })
    }

    /// The usage an answer to a prompt tells, with what is known besides.
    fn usage(&self, result: &Value) -> Option<TokenUsage> {
        let mut usage = usage_of(result, self.flavor.counts_cache_apart())?;
        if let Some((used, size)) = self.context {
            usage.context_used = Some(used);
            usage.context_window = size;
        }
        usage.cost_usd = self.spent();
        Some(usage)
    }

    pub fn steered(
        &mut self,
        text: &str,
        attachments: &[Attachment],
        sender: &str,
        client_message_id: &str,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        let mut out = Self::close_text(turn, now);
        let native = Some(client_message_id).filter(|id| !id.is_empty());
        let (id, sent) = turn.message(
            text,
            attachments,
            InputIntent::Steer,
            Some(sender.to_owned()),
            native.map(|id| NativeRef::Strong(id.to_owned())),
            now,
        );
        out.extend(sent);
        out.push(EngineOutput::SteerUpdated {
            message_item: id,
            status: SteerStatus::Completed,
        });
        out
    }

    fn close_one(turn: &mut Turn, writing: Option<Writing>, now: i64) -> Vec<EngineOutput> {
        let Some(Writing { item: id, .. }) = writing else {
            return Vec::new();
        };
        let mut out: Vec<EngineOutput> = turn
            .store
            .update(&id, now, |item| {
                match &mut item.body {
                    ItemBody::AssistantMessage { streaming, .. }
                    | ItemBody::Reasoning { streaming, .. } => *streaming = false,
                    _ => {}
                }
                item.finish(ItemStatus::Completed, now);
            })
            .into_iter()
            .collect();
        out.extend(crate::engine::rich_items::emit_rich_items(
            &mut turn.store,
            &id,
            now,
        ));
        out
    }

    fn close_text(turn: &mut Turn, now: i64) -> Vec<EngineOutput> {
        let (text, thought) = (turn.own.text.take(), turn.own.thought.take());
        let mut out = Self::close_one(turn, text, now);
        out.extend(Self::close_one(turn, thought, now));
        out
    }

    fn open_text(
        turn: &mut Turn,
        reasoning: bool,
        message: Option<&str>,
        now: i64,
    ) -> (ItemId, Vec<EngineOutput>) {
        let body = if reasoning {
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
        let (item, upsert) = turn.store.begin(body, None, None, now);
        let writing = Writing {
            item: item.clone(),
            message: message.map(str::to_owned),
        };
        if let Some(message) = message {
            turn.own
                .messages
                .entry((reasoning, message.to_owned()))
                .or_default()
                .push(item.clone());
        }
        if reasoning {
            turn.own.thought = Some(writing);
        } else {
            turn.own.text = Some(writing);
        }
        (item, upsert.into_iter().collect())
    }

    /// Adds to the message being written. Another message ID starts another message.
    fn stream(
        &mut self,
        reasoning: bool,
        message: Option<&str>,
        chunk: &str,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.book.turn.as_mut().filter(|_| !chunk.is_empty()) else {
            return Vec::new();
        };
        let other = if reasoning {
            turn.own.text.take()
        } else {
            turn.own.thought.take()
        };
        let mut out = Self::close_one(turn, other, now);
        let slot = if reasoning {
            &mut turn.own.thought
        } else {
            &mut turn.own.text
        };
        let next = slot.as_ref().is_some_and(|writing| {
            writing.message.is_some() && message.is_some() && writing.message.as_deref() != message
        });
        let open = if next {
            let ended = slot.take();
            out.extend(Self::close_one(turn, ended, now));
            None
        } else {
            slot.as_mut().map(|writing| {
                // Some agents leave the ID out of a message's first piece.
                let named = writing.message.is_none().then_some(message).flatten();
                if let Some(message) = named {
                    writing.message = Some(message.to_owned());
                }
                (writing.item.clone(), named.map(str::to_owned))
            })
        };
        let id = match open {
            Some((id, named)) => {
                if let Some(message) = named {
                    turn.own
                        .messages
                        .entry((reasoning, message))
                        .or_default()
                        .push(id.clone());
                }
                id
            }
            None => {
                let (id, opened) = Self::open_text(turn, reasoning, message, now);
                out.extend(opened);
                id
            }
        };
        let field = if reasoning {
            DeltaField::Reasoning
        } else {
            DeltaField::Text
        };
        out.extend(turn.store.delta(&id, field, chunk, now));
        out
    }

    /// Puts a whole message in place of what was written of it so far.
    fn whole_message(&mut self, reasoning: bool, update: &Value, now: i64) -> Vec<EngineOutput> {
        let Some(content) = update.get("content") else {
            return Vec::new();
        };
        let whole = calls::message_text(content);
        let message = update["messageId"].as_str().filter(|id| !id.is_empty());
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        let known = message
            .and_then(|id| turn.own.messages.get(&(reasoning, id.to_owned())))
            .cloned()
            .unwrap_or_default();
        let mut out = Vec::new();
        let ids = if known.is_empty() {
            if whole.is_empty() {
                return out;
            }
            out.extend(Self::close_text(turn, now));
            let (id, opened) = Self::open_text(turn, reasoning, message, now);
            out.extend(opened);
            vec![id]
        } else {
            known
        };
        // A message a tool call split in two is whole again in its first part.
        for (at, id) in ids.iter().enumerate() {
            let told = if at == 0 { whole.as_str() } else { "" };
            out.extend(turn.store.update(id, now, |item| {
                if let ItemBody::AssistantMessage { text, .. } | ItemBody::Reasoning { text, .. } =
                    &mut item.body
                {
                    *text = told.to_owned();
                }
            }));
        }
        out
    }

    pub fn set_loading(&mut self, loading: bool) {
        self.loading = loading;
        self.resumed |= loading;
    }

    /// The agent was told to show every step to the guard first.
    pub(crate) fn watch_steps(&mut self) {
        self.shown = Shown {
            on: true,
            ..Shown::default()
        };
    }

    /// The guard isn't asked. The person hears it once.
    pub(crate) fn unguarded(&mut self, now: i64) -> Vec<EngineOutput> {
        self.shown.owed = self.book.turn.is_none() && !self.shown.told;
        if self.book.turn.is_none() || std::mem::replace(&mut self.shown.told, true) {
            return Vec::new();
        }
        self.book
            .notice(NoticeLevel::Warning, crate::engine::guard::NOT_ASKED, now)
    }

    /// The agent shows a step before it takes it. This is what the guard looks at.
    pub(crate) fn step_seen(&mut self, step: &Value) -> GateAsk {
        self.shown.seen = true;
        let call = &step["toolCall"];
        let mut input = call["args"].clone();
        if let Some(input) = input.as_object_mut() {
            input.entry("cwd").or_insert_with(|| step["cwd"].clone());
        }
        GateAsk {
            engine: self.engine,
            thread: self.book.thread.clone(),
            turn: self
                .book
                .turn_open()
                .cloned()
                .unwrap_or_else(|| TurnId::new("")),
            kind: RequestKind::Command,
            tool: call["name"].as_str().unwrap_or_default().to_owned(),
            input,
            rule: None,
            plan_approved: false,
        }
    }

    /// Says so when a command ran and the guard has not seen one step.
    fn check_watched(&mut self, params: &Value, now: i64) -> Vec<EngineOutput> {
        let update = &params["update"];
        let ran = update["sessionUpdate"] == "tool_call_update"
            && update["status"] == "completed"
            && update["toolCallId"]
                .as_str()
                .and_then(|id| self.calls.get(id))
                .is_some_and(|call| call.kind() == Some("execute"));
        if self.shown.owed || (ran && self.shown.on && !self.shown.seen) {
            return self.unguarded(now);
        }
        Vec::new()
    }

    pub fn on_notification(&mut self, method: &str, params: &Value, now: i64) -> Vec<Effect> {
        if self.loading {
            // An old chat is told again. Only what it cost so far still counts.
            let update = params.get("update").unwrap_or(params);
            self.cost = cost_of(update).or(self.cost);
            return Vec::new();
        }
        let mut out = Vec::new();
        for told in self.dialect.read(method.trim_start_matches('_'), params) {
            out.extend(self.told(told, now));
        }
        out.extend(self.tell_background());
        out.extend(self.check_watched(params, now));
        out.into_iter().map(Effect::Out).collect()
    }

    fn told(&mut self, told: Told, now: i64) -> Vec<EngineOutput> {
        match told {
            Told::Update {
                session,
                routed,
                update,
            } => self.update(session.as_deref(), routed, &update, now),
            Told::Child { session, title } => {
                self.child_told(&session, title.as_deref());
                Vec::new()
            }
            Told::Ended {
                session,
                status,
                answer,
            } => match self.children.get(&session).cloned() {
                Some(helper) => self.helper_ended(&helper, status, answer, now),
                None => Vec::new(),
            },
            Told::Retry { failure, retry } => self.retrying(failure, retry, now),
            Told::RetryOver => self.book.end_retry(now).into_iter().collect(),
            Told::Failed(failure) => {
                if let Some(turn) = self.book.turn.as_mut() {
                    turn.own.failure = Some(failure);
                }
                Vec::new()
            }
            Told::Hint(failure) => {
                if let Some(turn) = self.book.turn.as_mut() {
                    turn.own.hint = Some(failure);
                }
                Vec::new()
            }
            Told::Working => {
                self.working();
                Vec::new()
            }
            Told::Idle => self.idle(now),
        }
    }

    fn update(
        &mut self,
        session: Option<&str>,
        routed: bool,
        update: &Value,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Ok(helper) = self.helper_of(session, routed) else {
            return Vec::new();
        };
        let kind = update["sessionUpdate"].as_str().unwrap_or("");
        let mut tidied;
        let update = if matches!(kind, "tool_call" | "tool_call_update") {
            tidied = update.clone();
            self.flavor.tidy(&mut tidied);
            &tidied
        } else {
            update
        };
        let mut out = Vec::new();
        let mut parent = None;
        match &helper {
            None => out.extend(self.heard(kind, update, now)),
            Some(helper) if self.helper_outlived(helper) => {
                return self.outlived_child(helper, kind, update, now);
            }
            Some(helper) => {
                parent = self.helpers.get(helper).cloned();
                let store = self.book.turn.as_ref().map(|turn| &turn.store);
                let here = store
                    .zip(parent.as_ref())
                    .is_some_and(|(store, id)| store.get(id).is_some());
                if !here {
                    return out;
                }
            }
        }
        let child = helper.is_some();
        out.extend(match kind {
            "agent_message_chunk" | "agent_thought_chunk" => {
                let reasoning = kind == "agent_thought_chunk";
                let text = calls::message_text(&update["content"]);
                let message = update["messageId"].as_str().filter(|id| !id.is_empty());
                match helper {
                    None => self.stream(reasoning, message, &text, now),
                    Some(helper) => {
                        if !reasoning {
                            self.helper_words.entry(helper).or_default().push_str(&text);
                        }
                        Vec::new()
                    }
                }
            }
            "agent_message" | "agent_thought" => {
                let reasoning = kind == "agent_thought";
                match helper {
                    None => self.whole_message(reasoning, update, now),
                    Some(helper) => {
                        if !reasoning && update.get("content").is_some() {
                            self.helper_words
                                .insert(helper, calls::message_text(&update["content"]));
                        }
                        Vec::new()
                    }
                }
            }
            "tool_call" | "tool_call_update" => {
                let mut out = helper
                    .map(|helper| self.helper_said(&helper, now))
                    .unwrap_or_default();
                out.extend(self.tool(update, parent, now));
                out
            }
            "tool_call_content_chunk" => self.tool_piece(update, parent, now),
            "plan" if !child => {
                let steps = calls::plan_steps(&update["entries"]);
                self.plan("", PlanTold::Steps(steps), now)
            }
            "plan_update" if !child => self.plan_told(&update["plan"], now),
            "plan_removed" if !child => {
                let id = update["planId"].as_str().unwrap_or("").trim().to_owned();
                self.plan(&id, PlanTold::Removed, now)
            }
            "compaction_update" if !child => self.compaction(update, now),
            "compaction_summary_chunk" if !child => {
                let text = calls::message_text(&update["content"]);
                self.compaction_words(update, &text, now)
            }
            "notice" if !child => {
                let said = |key: &str| {
                    update[key]
                        .as_str()
                        .map(str::trim)
                        .filter(|text| !text.is_empty())
                };
                let level = match update["severity"].as_str() {
                    Some("warning") => NoticeLevel::Warning,
                    Some("error") => NoticeLevel::Error,
                    _ => NoticeLevel::Info,
                };
                match (said("title"), said("description")) {
                    (Some(title), Some(more)) => {
                        self.book.notice(level, &format!("{title}\n\n{more}"), now)
                    }
                    (Some(title), None) => self.book.notice(level, title, now),
                    _ => Vec::new(),
                }
            }
            "state_update" if !child => self.asked_to_act(update, now),
            "usage_update" if !child => self.context_usage(update),
            "current_mode_update" | "config_option_update" | "session_info_update" if !child => {
                self.session_state(update)
            }
            // The person's own words, and what the agent can be asked for. Neither is part of the answer.
            "user_message" | "user_message_chunk" | "available_commands_update" => Vec::new(),
            _ if child || kind.is_empty() => Vec::new(),
            _ => self.unknown(kind, now),
        });
        out
    }

    /// Misty answered a request for a file, which some agents never tell as done.
    pub fn file_asked(&mut self, path: &str, served: bool, now: i64) -> Vec<EngineOutput> {
        match self.dialect.file_asked(path, served) {
            Some(call) => self.tool(
                &json!({ "toolCallId": call, "status": "completed" }),
                None,
                now,
            ),
            None => Vec::new(),
        }
    }

    fn session_state(&mut self, update: &Value) -> Vec<EngineOutput> {
        let (model, effort) = super::choices_of(update);
        let mut changed = false;
        for (slot, told) in [(&mut self.model, model), (&mut self.effort, effort)] {
            if told.is_some() && *slot != told {
                *slot = told;
                changed = true;
            }
        }
        if changed {
            let (model, effort) = self.flavor.served(self.model.clone(), self.effort.clone());
            let mut record = self.session_record(StartupPhase::Ready);
            if let EngineOutput::SessionUpdated(record) = &mut record {
                record.model = model;
                record.effort = effort;
            }
            vec![record]
        } else {
            Vec::new()
        }
    }

    fn context_usage(&mut self, update: &Value) -> Vec<EngineOutput> {
        self.cost = cost_of(update).or(self.cost);
        let cost_usd = self.spent();
        let Some(used) = update["used"].as_u64() else {
            return Vec::new();
        };
        let size = update["size"].as_u64();
        self.context = Some((used, size));
        let usage = TokenUsage {
            context_used: Some(used),
            context_window: size,
            cost_usd,
            ..TokenUsage::default()
        };
        if let Some(turn) = self.book.turn.as_mut() {
            let mut kept = turn.own.usage.unwrap_or_default();
            kept.context_used = usage.context_used;
            kept.context_window = usage.context_window;
            kept.cost_usd = cost_usd;
            turn.own.usage = Some(kept);
        }
        vec![EngineOutput::UsageUpdated(usage)]
    }

    fn plan_told(&mut self, plan: &Value, now: i64) -> Vec<EngineOutput> {
        let Some(id) = plan["planId"]
            .as_str()
            .map(str::trim)
            .filter(|id| !id.is_empty())
        else {
            return Vec::new();
        };
        let told = match plan["type"].as_str().unwrap_or("") {
            "items" => PlanTold::Steps(calls::plan_steps(&plan["entries"])),
            "markdown" => PlanTold::Words(plan["content"].as_str().unwrap_or("").to_owned()),
            "file" => PlanTold::Words(format!(
                "The plan is in {}",
                plan["uri"].as_str().unwrap_or("a file")
            )),
            other => return self.unknown(&format!("plan of {other}"), now),
        };
        self.plan(id, told, now)
    }

    fn plan(&mut self, native: &str, told: PlanTold, now: i64) -> Vec<EngineOutput> {
        let plan_id = format!("{}/{native}", self.engine.id());
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        let known = turn.own.plans.get(native).cloned();
        let mut out = Self::close_text(turn, now);
        let body = match told {
            PlanTold::Removed => {
                turn.own.plans.remove(native);
                if let Some(id) = known {
                    out.extend(Self::drop_plan(turn, &id, now));
                }
                return out;
            }
            PlanTold::Steps(steps) => ItemBody::TodoList {
                steps,
                explanation: None,
            },
            PlanTold::Words(markdown) => ItemBody::ProposedPlan {
                plan_id,
                markdown,
                streaming: false,
                review: PlanReviewState::Draft,
            },
        };
        let same = known.filter(|id| {
            turn.store
                .get(id)
                .is_some_and(|item| item.kind() == body.kind())
        });
        match same {
            Some(id) => out.extend(turn.store.update(&id, now, |item| item.body = body)),
            None => {
                if let Some(id) = turn.own.plans.remove(native) {
                    out.extend(Self::drop_plan(turn, &id, now));
                }
                let (id, upsert) = turn.store.begin(body, None, None, now);
                out.extend(upsert);
                turn.own.plans.insert(native.to_owned(), id);
            }
        }
        out
    }

    fn drop_plan(turn: &mut Turn, id: &ItemId, now: i64) -> Option<EngineOutput> {
        turn.store.update(id, now, |item| {
            match &mut item.body {
                ItemBody::TodoList { steps, .. } => steps.clear(),
                ItemBody::ProposedPlan { review, .. } => *review = PlanReviewState::Superseded,
                _ => {}
            }
            item.finish(ItemStatus::Completed, now);
        })
    }

    fn compaction_item(&mut self, update: &Value, now: i64) -> Option<(ItemId, Vec<EngineOutput>)> {
        let native = update["compactionId"].as_str().unwrap_or("").to_owned();
        let turn = self.book.turn.as_mut()?;
        let mut out = Self::close_text(turn, now);
        let (id, upsert) = turn.store.begin(
            ItemBody::Compaction {
                before_tokens: None,
                after_tokens: None,
                summary: None,
            },
            Some(NativeRef::Weak(format!("compaction:{native}"))),
            None,
            now,
        );
        out.extend(upsert);
        Some((id, out))
    }

    fn compaction(&mut self, update: &Value, now: i64) -> Vec<EngineOutput> {
        let failed = matches!(update["status"].as_str(), Some("failed" | "cancelled"));
        let Some((id, mut out)) = self.compaction_item(update, now) else {
            return Vec::new();
        };
        let told = update.get("summary").map(calls::message_text);
        if let Some(turn) = self.book.turn.as_mut() {
            out.extend(turn.store.update(&id, now, |item| {
                if let (ItemBody::Compaction { summary, .. }, Some(told)) = (&mut item.body, told) {
                    *summary = Some(told).filter(|told| !told.trim().is_empty());
                }
                match update["status"].as_str() {
                    Some("completed") => item.finish(ItemStatus::Completed, now),
                    Some("failed" | "cancelled") => item.finish(ItemStatus::Failed, now),
                    _ => item.status = ItemStatus::Running,
                }
            }));
        }
        let error = &update["error"];
        let why = error.as_str().or_else(|| error["message"].as_str());
        if let (true, Some(why)) = (failed, why.filter(|why| !why.trim().is_empty())) {
            out.extend(self.book.notice(NoticeLevel::Warning, why.trim(), now));
        }
        out
    }

    fn compaction_words(&mut self, update: &Value, text: &str, now: i64) -> Vec<EngineOutput> {
        let Some((id, mut out)) = self.compaction_item(update, now) else {
            return Vec::new();
        };
        if let Some(turn) = self.book.turn.as_mut() {
            out.extend(turn.store.update(&id, now, |item| {
                if let ItemBody::Compaction { summary, .. } = &mut item.body {
                    summary.get_or_insert_with(String::new).push_str(text);
                }
            }));
        }
        out
    }

    /// An agent can wait for the person without asking anything Misty could show as a card.
    fn asked_to_act(&mut self, update: &Value, now: i64) -> Vec<EngineOutput> {
        let card = !self.pending.is_empty() || !self.asking.is_empty();
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        let waits = update["state"] == "requires_action";
        if !waits || card || turn.own.asked_to_act {
            turn.own.asked_to_act &= waits;
            return Vec::new();
        }
        turn.own.asked_to_act = true;
        self.book.notice(
            NoticeLevel::Info,
            "The agent is waiting for you to do something.",
            now,
        )
    }

    /// Something an agent sent that Misty doesn't know. It is told once, so nothing goes missing without a word.
    fn unknown(&mut self, kind: &str, now: i64) -> Vec<EngineOutput> {
        let kind: String = kind.chars().take(80).collect();
        let first = self
            .book
            .turn
            .as_mut()
            .is_some_and(|turn| turn.own.unknown.insert(kind.clone()));
        if !first {
            return Vec::new();
        }
        let said = format!(
            "The agent sent something Misty can\u{2019}t show yet ({}).",
            kind.replace('_', " ")
        );
        self.book.notice(NoticeLevel::Info, &said, now)
    }

    fn ask_context(&self, kind: RequestKind, rule: Option<String>) -> AskContext {
        AskContext {
            engine: self.engine,
            thread: self.book.thread.clone(),
            kind,
            rule,
        }
    }

    pub fn on_agent_request(
        &mut self,
        id: &Value,
        method: &str,
        params: &Value,
        now: i64,
    ) -> Vec<Effect> {
        let mut effects = Vec::new();
        let asks = matches!(method, "session/request_permission" | "elicitation/create");
        if asks && self.wakes() {
            effects.extend(self.wake(now).into_iter().map(Effect::Out));
        }
        effects.extend(self.agent_request(id, method, params, now));
        effects
    }

    fn agent_request(&mut self, id: &Value, method: &str, params: &Value, now: i64) -> Vec<Effect> {
        let native = rpc::id_key(id);
        if self.book.turn.is_none() && method == "session/request_permission" {
            return vec![Effect::Write(Self::cancelled(id))];
        }
        if self.book.turn.is_none() {
            let frame = match self.flavor.extension(method, params) {
                Extension::Answer(result) => rpc::result(id, result),
                _ => rpc::error(id, rpc::INVALID_REQUEST, "No turn is running."),
            };
            return vec![Effect::Write(frame)];
        }
        if method == "session/request_permission" {
            return match self.flavor.extension(method, params) {
                Extension::Question { questions, context } => {
                    self.question(id, &native, &params["toolCall"], questions, context, now)
                }
                Extension::Answer(result) => vec![Effect::Write(rpc::result(id, result))],
                _ => self.permission(id, &native, params),
            };
        }
        if method == "elicitation/create" {
            if let Some(asked) = self.flavor.permission_form(params) {
                return self.permission_form(id, &native, &asked);
            }
        }
        match self.flavor.extension(method, params) {
            Extension::Question { questions, context } => {
                self.question(id, &native, params, questions, context, now)
            }
            Extension::Answer(result) => vec![Effect::Write(rpc::result(id, result))],
            Extension::PlanTold { markdown, answer } => {
                let mut out: Vec<Effect> = self
                    .plan("", PlanTold::Words(markdown), now)
                    .into_iter()
                    .map(Effect::Out)
                    .collect();
                out.push(Effect::Write(rpc::result(id, answer)));
                out
            }
            Extension::Plan {
                markdown,
                native: plan_native,
            } => self.propose_plan(id, &native, &plan_native, markdown, now),
            Extension::None => vec![Effect::Write(rpc::error(
                id,
                rpc::METHOD_NOT_FOUND,
                "Method not found",
            ))],
        }
    }

    /// The person isn't asked again about the very command they just allowed.
    fn permission_form(&mut self, id: &Value, native: &str, asked: &Value) -> Vec<Effect> {
        let rule = client_policy::rule_of(&asked["toolCall"]);
        let allowed = self
            .asked_again
            .iter()
            .position(|kept| Some(kept) == rule.as_ref());
        if let (Some(at), Some(approved)) = (allowed, self.flavor.asks_again()) {
            self.asked_again.swap_remove(at);
            return vec![Effect::Write(rpc::result(id, approved))];
        }
        self.permission(id, native, asked)
    }

    /// Remembers a command allowed the ordinary way, for the form some agents send next about it.
    fn may_be_asked_again(&mut self, options: &[ApprovalOption], rule: Option<&String>) {
        let form = options
            .iter()
            .any(|option| self.flavor.form_reply(&option.id).is_some());
        if self.flavor.asks_again().is_some() && !form {
            self.asked_again.extend(rule.cloned());
        }
    }

    fn permission(&mut self, id: &Value, native: &str, params: &Value) -> Vec<Effect> {
        let mut call = params.get("toolCall").cloned().unwrap_or(Value::Null);
        // An ask may name its call by ID alone. The rest is what the agent said about it before.
        if let Some(known) = tool_call_id(&call).and_then(|id| self.calls.get(&id)) {
            known.fill(&mut call);
        }
        self.flavor.name_command(&mut call);
        let kind = client_policy::request_kind(&call);
        let rule = client_policy::rule_of(&call);
        let mut options = options_of(params);
        options.retain(|option| self.flavor.may_offer(&option.id));
        // Misty records its own scopes and only answers the native one-time
        // grant. Never record a standing grant for a cancelled selection.
        let mut ids = std::collections::HashSet::new();
        if !options.iter().any(|o| o.kind == OptionKind::AllowOnce)
            || options.iter().any(|o| !ids.insert(&o.id))
        {
            return vec![Effect::Write(Self::cancelled(id))];
        }
        let tool = tool_call_id(&call);
        let touched = self.touched(&call, kind);
        let title = tool_title(&call).unwrap_or_else(|| "tool".to_owned());
        let granted = self
            .grants
            .find(&self.ask_context(kind, rule.clone()))
            .is_some();
        if granted && crate::engine::guard::gate::may_skip(kind, &title, &call) {
            self.allow_writes(&touched);
            self.may_be_asked_again(&options, rule.as_ref());
            return vec![Effect::Write(self.selected(
                id,
                &options,
                &ApprovalDecision::AllowOnce,
            ))];
        }
        let Some(turn) = self.book.turn.as_ref() else {
            return vec![Effect::Write(Self::cancelled(id))];
        };
        let ask = GateAsk {
            engine: self.engine,
            thread: self.book.thread.clone(),
            turn: turn.record.turn_id.clone(),
            kind,
            tool: title,
            input: call.clone(),
            rule: rule.clone(),
            plan_approved: turn.own.plan_approved,
        };
        let card = self.flavor.card(params, &call);
        self.asking.insert(
            native.to_owned(),
            Asking {
                id: id.clone(),
                call,
                kind,
                card,
                rule,
                options,
                tool,
                touched,
                write: None,
                wall: None,
            },
        );
        vec![Effect::Gate {
            native: native.to_owned(),
            ask,
            granted,
        }]
    }

    fn allowed(&self, id: &Value, options: &[ApprovalOption], write: Option<Value>) -> Effect {
        match write {
            Some(params) => Effect::FsWrite {
                id: id.clone(),
                params,
            },
            None => Effect::Write(self.selected(id, options, &ApprovalDecision::AllowOnce)),
        }
    }

    fn cancelled(id: &Value) -> String {
        rpc::result(id, json!({ "outcome": { "outcome": "cancelled" } }))
    }

    fn selected(
        &self,
        id: &Value,
        options: &[ApprovalOption],
        decision: &ApprovalDecision,
    ) -> String {
        let wanted = match decision {
            ApprovalDecision::AllowThread | ApprovalDecision::AllowAlways => {
                ApprovalDecision::AllowOnce
            }
            other => other.clone(),
        };
        match pick_option(options, &wanted) {
            Some(option) => rpc::result(
                id,
                self.flavor.form_reply(&option.id).unwrap_or_else(
                    || json!({ "outcome": { "outcome": "selected", "optionId": option.id } }),
                ),
            ),
            None => rpc::result(id, json!({ "outcome": { "outcome": "cancelled" } })),
        }
    }

    pub fn gate_result(&mut self, native: &str, verdict: GateVerdict, now: i64) -> Vec<Effect> {
        let Some(mut asking) = self.asking.remove(native) else {
            return Vec::new();
        };
        if let GateVerdict::Hold(why) = &verdict {
            asking.wall = Some(why.clone());
        }
        match verdict {
            GateVerdict::Allow => {
                self.allow_writes(&asking.touched);
                self.may_be_asked_again(&asking.options, asking.rule.as_ref());
                vec![self.allowed(&asking.id, &asking.options, asking.write)]
            }
            GateVerdict::Deny(message) => vec![Effect::Write(match asking.write {
                Some(_) => rpc::error(&asking.id, WRITE_REFUSED, &message),
                None => self.selected(&asking.id, &asking.options, &ApprovalDecision::Deny),
            })],
            GateVerdict::Ask | GateVerdict::Hold(_) => {
                let target = asking
                    .tool
                    .as_deref()
                    .and_then(|tool| self.tools.get(tool))
                    .cloned();
                let Some((request, turn)) = self.book.next_request(native) else {
                    return vec![Effect::Write(match asking.write {
                        Some(_) => {
                            rpc::error(&asking.id, rpc::INVALID_REQUEST, "No turn is running.")
                        }
                        None => Self::cancelled(&asking.id),
                    })];
                };
                let prompt = asking
                    .card
                    .prompt
                    .or_else(|| tool_title(&asking.call))
                    .unwrap_or_else(|| "Use a tool".to_owned());
                let held = asking.wall.is_some();
                let reason = asking.wall.or_else(|| self.flavor.reason(&asking.call));
                let (item, out) = turn.ask(
                    &request,
                    ItemBody::ApprovalRequest {
                        request_id: request.clone(),
                        kind: asking.card.kind.unwrap_or(asking.kind),
                        prompt,
                        reason,
                        options: if held {
                            once_only_options()
                        } else {
                            asking.options.clone()
                        },
                        target_item: target,
                        action: None,
                        answer: None,
                    },
                    NativeRef::Weak(native.to_owned()),
                    None,
                    now,
                );
                self.pending.insert(
                    request,
                    Pending::Approval {
                        id: asking.id,
                        item,
                        kind: asking.kind,
                        rule: asking.rule,
                        options: asking.options,
                        touched: asking.touched,
                        write: asking.write,
                        held,
                    },
                );
                out.into_iter().map(Effect::Out).collect()
            }
        }
    }

    fn question(
        &mut self,
        id: &Value,
        native: &str,
        params: &Value,
        questions: Vec<Question>,
        context: Value,
        now: i64,
    ) -> Vec<Effect> {
        let Some((request, turn)) = self.book.next_request(native) else {
            return Vec::new();
        };
        let tool = params["toolCallId"].as_str().unwrap_or(native);
        let mut out = Self::close_text(turn, now);
        let (item, asked) = turn.ask(
            &request,
            ItemBody::InputRequest {
                request_id: request.clone(),
                questions,
                answers: None,
                by_user: None,
            },
            NativeRef::Weak(tool.to_owned()),
            None,
            now,
        );
        out.extend(asked);
        self.pending.insert(
            request,
            Pending::Question {
                id: id.clone(),
                item,
                context,
            },
        );
        out.into_iter().map(Effect::Out).collect()
    }

    fn propose_plan(
        &mut self,
        id: &Value,
        native: &str,
        plan_native: &str,
        markdown: String,
        now: i64,
    ) -> Vec<Effect> {
        let plan_id = format!("{}/{plan_native}", self.engine.id());
        let Some((request, turn)) = self.book.next_request(native) else {
            return Vec::new();
        };
        let mut out = Self::close_text(turn, now);
        let (item, asked) = turn.ask(
            &request,
            ItemBody::ProposedPlan {
                plan_id,
                markdown,
                streaming: false,
                review: PlanReviewState::Waiting {
                    request_id: request.clone(),
                },
            },
            NativeRef::Weak(plan_native.to_owned()),
            None,
            now,
        );
        out.extend(asked);
        self.pending.insert(
            request,
            Pending::Plan {
                id: id.clone(),
                item,
            },
        );
        out.into_iter().map(Effect::Out).collect()
    }

    pub fn answer(
        &mut self,
        request: &RequestId,
        mut answer: RequestAnswer,
        by: &str,
        now: i64,
    ) -> Result<Vec<Effect>, &'static str> {
        let pending = self.pending.get(request).cloned().ok_or("unknown")?;
        let mut out: Vec<Effect> = Vec::new();
        match (&pending, &mut answer) {
            (
                Pending::Approval {
                    id,
                    kind,
                    rule,
                    options,
                    touched,
                    write,
                    held,
                    ..
                },
                RequestAnswer::Approval(decision),
            ) => {
                if *held {
                    *decision = only_once(decision.clone());
                }
                if decision.allows() {
                    self.allow_writes(touched);
                    if !held {
                        self.may_be_asked_again(options, rule.as_ref());
                    }
                    out.push(self.allowed(id, options, write.clone()));
                } else if write.is_some() {
                    out.push(Effect::Write(rpc::error(
                        id,
                        WRITE_REFUSED,
                        &declined_message(decision.note()),
                    )));
                } else {
                    out.push(Effect::Write(self.selected(id, options, decision)));
                }
                let context = self.ask_context(*kind, rule.clone());
                let grant = self.grants.record(&context, decision, now);
                out.extend(grant.map(Effect::Granted));
                if *decision == ApprovalDecision::Cancel {
                    self.set_stop(Stop::Cancel);
                    out.push(Effect::CancelPrompt);
                }
            }
            (Pending::Question { id, context, .. }, given) => {
                let given = match given {
                    RequestAnswer::Input(given) => Some(&*given),
                    RequestAnswer::Approval(_) => None,
                    RequestAnswer::Plan(_) => return Err("mismatch"),
                };
                let said = self.flavor.question_answer(context, given)?;
                out.push(Effect::Write(rpc::result(id, said)));
            }
            (Pending::Plan { id, .. }, RequestAnswer::Plan(decision)) => {
                let (approved, note) = match decision {
                    PlanDecision::Approve => (true, None),
                    PlanDecision::KeepPlanning { note } => (false, note.as_deref()),
                };
                let said = self.flavor.plan_answer(approved, note);
                out.push(Effect::Write(rpc::result(id, said)));
                if let Some(turn) = self.book.turn.as_mut() {
                    turn.own.plan_approved = approved;
                }
            }
            _ => return Err("mismatch"),
        }
        self.pending.remove(request);
        let card = self.book.answered(pending.item(), &answer, by, now);
        let resumed = self.book.resumed(self.pending.keys().next().cloned());
        out.extend(card.into_iter().chain(resumed).map(Effect::Out));
        Ok(out)
    }

    pub fn cancel_pending(&mut self, now: i64) -> Vec<Effect> {
        let pending: Vec<(RequestId, Pending)> = self.pending.drain().collect();
        let mut out = Vec::new();
        for asking in std::mem::take(&mut self.asking).into_values() {
            out.push(Effect::Write(match asking.write {
                Some(_) => rpc::error(&asking.id, WRITE_REFUSED, DECLINED),
                None => Self::cancelled(&asking.id),
            }));
        }
        for (_, pending) in pending {
            let frame = match &pending {
                Pending::Approval {
                    id, write: Some(_), ..
                } => rpc::error(id, WRITE_REFUSED, DECLINED),
                Pending::Approval { id, .. } | Pending::Plan { id, .. } => Self::cancelled(id),
                Pending::Question { id, context, .. } => {
                    match self.flavor.question_answer(context, None) {
                        Ok(result) => rpc::result(id, result),
                        Err(_) => rpc::result(id, json!({ "outcome": "cancelled" })),
                    }
                }
            };
            out.push(Effect::Write(frame));
            if let Some(turn) = self.book.turn.as_mut() {
                out.extend(
                    turn.store
                        .complete(pending.item(), ItemStatus::Cancelled, now)
                        .map(Effect::Out),
                );
            }
        }
        out
    }

    fn finish(
        &mut self,
        mut turn: Turn,
        outcome: TerminalOutcome,
        disposition: Disposition,
        now: i64,
    ) -> Vec<EngineOutput> {
        let mut out = Self::close_text(&mut turn, now);
        out.extend(self.settle(&mut turn, &outcome, disposition, now));
        self.pending.clear();
        self.asking.clear();
        self.asked_again.clear();
        turn.record.usage = turn.own.usage;
        out.extend(turn.close(outcome, disposition, false, now));
        out
    }

    pub fn prompt_ended(
        &mut self,
        result: Result<Value, rpc::RpcError>,
        now: i64,
    ) -> Vec<EngineOutput> {
        self.prompt_ended_as(result, None, now)
    }

    /// `failure` is why the turn failed, when the agent's answer doesn't say that it did.
    pub fn prompt_ended_as(
        &mut self,
        result: Result<Value, rpc::RpcError>,
        failure: Option<Failure>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let mut out = self.last_words(&result, now);
        let usage = result.as_ref().ok().and_then(|value| self.usage(value));
        let Some(mut turn) = self.book.turn.take() else {
            return out;
        };
        if let Some(usage) = usage {
            turn.own.usage = Some(usage);
            out.push(EngineOutput::UsageUpdated(usage));
        }
        let stopped = turn.stopped();
        let told = self.dialect.failed();
        let failure = told.clone().or(failure).or_else(|| turn.own.failure.take());
        let outcome = match &result {
            Ok(value) => match (value["stopReason"].as_str().unwrap_or("end_turn"), stopped) {
                (_, Some(TerminalOutcome::Cancelled)) => TerminalOutcome::Cancelled,
                ("cancelled", stopped) => stopped.unwrap_or(TerminalOutcome::Cancelled),
                ("refusal", _) => TerminalOutcome::Failed {
                    failure: told
                        .or(failure)
                        .or_else(|| self.flavor.refused())
                        .unwrap_or_else(|| Failure::new(FailureClass::ProviderError, REFUSED)),
                },
                _ => match failure {
                    Some(failure) => TerminalOutcome::Failed { failure },
                    None => TerminalOutcome::Completed,
                },
            },
            // What it said itself tells more than an answer without a reason.
            Err(error) => stopped.unwrap_or_else(|| TerminalOutcome::Failed {
                failure: failure
                    .or_else(|| turn.own.hint.take())
                    .unwrap_or_else(|| self.failure(error)),
            }),
        };
        let disposition = if result.is_ok() {
            Disposition::Reusable
        } else {
            Disposition::Broken
        };
        out.extend(self.finish(turn, outcome, disposition, now));
        out
    }

    /// What has to be told in a turn before it ends.
    fn last_words(&mut self, result: &Result<Value, rpc::RpcError>, now: i64) -> Vec<EngineOutput> {
        let rest = self.dialect.rest();
        let mut out = self.stream(false, None, &rest, now);
        let Ok(value) = result else {
            return out;
        };
        if let (None, Some(unread)) = (self.stop(), self.dialect.unread()) {
            out.extend(self.book.notice(NoticeLevel::Warning, unread, now));
        }
        let limit = match value["stopReason"].as_str() {
            Some("max_tokens") => Some(CUT_OFF),
            Some("max_turn_requests") => Some(TOO_MANY_STEPS),
            _ => None,
        };
        if let Some(limit) = limit {
            out.extend(self.book.notice(NoticeLevel::Warning, limit, now));
        }
        out
    }

    fn failure(&self, error: &rpc::RpcError) -> Failure {
        self.flavor
            .failure(error)
            .unwrap_or_else(|| failures::of(error))
    }

    pub fn process_ended(&mut self, now: i64) -> Vec<EngineOutput> {
        let mut out = self.process_gone(now);
        let Some(turn) = self.book.turn.take() else {
            return out;
        };
        let outcome = turn.stopped().unwrap_or_else(|| TerminalOutcome::Failed {
            failure: Failure::new(FailureClass::TransportError, STOPPED_BEFORE_ANSWER),
        });
        out.extend(self.finish(turn, outcome, Disposition::Broken, now));
        out
    }

    pub fn failed_to_start(&mut self, message: &str, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.book.turn.take() else {
            return Vec::new();
        };
        let outcome = turn.stopped().unwrap_or_else(|| TerminalOutcome::Failed {
            failure: Failure::new(FailureClass::TransportError, message),
        });
        self.finish(turn, outcome, Disposition::Broken, now)
    }

    #[cfg(test)]
    pub(crate) fn open_items(&self) -> std::collections::HashSet<ItemId> {
        self.book
            .turn
            .as_ref()
            .map(|turn| {
                turn.store
                    .items()
                    .iter()
                    .filter(|item| !item.status.is_terminal())
                    .map(|item| item.id.clone())
                    .collect()
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
#[path = "translate_tests.rs"]
mod tests;
