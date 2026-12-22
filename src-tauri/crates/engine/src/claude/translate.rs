// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong), src-tauri/src/engine/claude.rs, and T3 Code (MIT, Copyright (c) 2026 T3 Tools Inc.), apps/server/src/orchestration-v2/Adapters/ClaudeAdapterV2.ts. Changed by Misty.
use std::collections::{HashMap, HashSet};

use serde_json::{json, Value};

use crate::adapter::{PlanDecision, RequestAnswer, TurnInput};
use crate::approvals::{ApprovalAnswer, ApprovalDecision, AskContext, Grant, Grants, RequestKind};
use crate::engine::EngineKind;
use crate::gate::{GateAsk, GateVerdict};
use crate::ids::{derive_request_id, ItemId, NativeRef, RequestId, ThreadId, TurnId};
use crate::item_store::ItemStore;
use crate::items::{
    InputIntent, ItemBody, ItemStatus, NoticeLevel, PlanReviewState, Question, QuestionOption,
    TodoStatus, TodoStep,
};
use crate::output::{
    DeltaField, Disposition, EngineOutput, Failure, FailureClass, McpReport, McpServerStatus,
    Retry, SessionRecord, StartupPhase, SteerStatus, TerminalOutcome, TurnRecord, TurnStatus,
    TurnTerminal,
};
use crate::usage::{LimitWindow, TokenUsage};

use super::answers;

pub const STOPPED_BEFORE_ANSWER: &str = "The engine stopped before it answered.";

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
    Gate { native: String, ask: GateAsk },
    Response { request_id: String, response: Value },
    Granted(Grant),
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
    tool_use: Option<String>,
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
    subagents: HashMap<String, ItemId>,
    tasks: HashMap<String, String>,
    pending: HashMap<RequestId, Pending>,
    natives: HashMap<String, RequestId>,
    asking: HashMap<String, Asking>,
    steers: HashMap<String, ItemId>,
    grants: Grants,
    background: u32,
    rate_limit: Option<Value>,
    request_ordinal: u32,
    spent: f64,
}

fn text_of(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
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

fn todo_steps(input: &Value) -> Vec<TodoStep> {
    input["todos"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(at, todo)| {
            let text = text_of(todo, "content")?;
            let status = match todo["status"].as_str() {
                Some("in_progress") => TodoStatus::Running,
                Some("completed") => TodoStatus::Completed,
                _ => TodoStatus::Pending,
            };
            Some(TodoStep {
                id: todo["id"]
                    .as_str()
                    .map_or_else(|| at.to_string(), str::to_owned),
                text,
                status,
                note: None,
                depth: 0,
            })
        })
        .collect()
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
                            // T3 Code ClaudeAdapter.ts (3230a8a3, MIT © 2026 T3 Tools Inc.).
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

fn mcp_server(name: &str) -> Option<String> {
    let rest = name.strip_prefix("mcp__")?;
    rest.split("__").next().map(str::to_owned)
}

fn result_text(block: &Value) -> String {
    match block.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter(|part| part["type"].as_str() == Some("text"))
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn reset_ms(rate: &Value) -> Option<i64> {
    rate["resetsAt"].as_i64().map(|seconds| seconds * 1000)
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

fn note_call(turn: &mut Turn, message: &str, usage: &Value) {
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
    usage.context_used = turn
        .calls
        .last()
        .map(|(_, last)| last[0].saturating_add(last[1]).saturating_add(last[2]));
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
            subagents: HashMap::new(),
            tasks: HashMap::new(),
            pending: HashMap::new(),
            natives: HashMap::new(),
            asking: HashMap::new(),
            steers: HashMap::new(),
            grants: Grants::default(),
            background: 0,
            rate_limit: None,
            spent: 0.0,
            request_ordinal: 0,
        }
    }

    pub fn native_session(&self) -> Option<&str> {
        self.native_session.as_deref()
    }

    pub fn background(&self) -> u32 {
        self.background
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
        self.turn = Some(Turn {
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
        });
        self.last = Some((input.turn.clone(), Some(input.sender.clone())));
        self.more = 0;
        out
    }

    pub fn steered(&mut self, text: &str, sender: &str, uuid: &str, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let (id, upsert) = turn.store.begin(
            ItemBody::UserMessage {
                text: text.to_owned(),
                attachments: Vec::new(),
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
        self.turn = Some(Turn {
            record: record.clone(),
            store: ItemStore::new(self.thread.clone(), id),
            blocks: HashMap::new(),
            streamed: HashSet::new(),
            current: HashMap::new(),
            stop: None,
            plan_approved: false,
            wrote: false,
            calls: Vec::new(),
            last_compaction_item: None,
        });
        vec![EngineOutput::TurnUpdated(record)]
    }

    pub fn on_frame(&mut self, value: &Value, now: i64) -> Vec<Effect> {
        let kind = value["type"].as_str().unwrap_or("");
        let out = match kind {
            "system" => self.on_system(value, now),
            "stream_event" => {
                let mut out = Vec::new();
                if value["event"]["type"].as_str() == Some("message_start") {
                    out.extend(self.ensure_turn(now));
                }
                out.extend(self.on_stream(value, now));
                out
            }
            "assistant" => {
                let mut out = self.ensure_turn(now);
                out.extend(self.on_assistant(value, now));
                out
            }
            "user" => self.on_user(value, now),
            "result" => self.on_result(value, now),
            "rate_limit_event" => {
                let rate = value["rate_limit_info"].clone();
                let window = limit_window(&rate);
                self.rate_limit = Some(rate);
                window
                    .map(|window| vec![EngineOutput::LimitsUpdated(vec![window])])
                    .unwrap_or_default()
            }
            "command_lifecycle" => {
                let uuid = value["command_uuid"].as_str().unwrap_or("");
                match value["state"].as_str() {
                    Some("completed") => self
                        .steers
                        .remove(uuid)
                        .map(|item| {
                            vec![EngineOutput::SteerUpdated {
                                message_item: item,
                                status: SteerStatus::Completed,
                            }]
                        })
                        .unwrap_or_default(),
                    _ => Vec::new(),
                }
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
                    let (id, upsert) = turn.store.begin(
                        ItemBody::Error {
                            failure: Failure::new(FailureClass::ProviderError, &message),
                            retry: Some(Retry {
                                attempt,
                                max_attempts: max,
                                at_ms: Some(now + delay),
                            }),
                        },
                        None,
                        None,
                        now,
                    );
                    out.extend(upsert);
                    out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
                    turn.last_compaction_item = Some(id);
                }
            }
            "compact_boundary" => {
                let meta = value
                    .get("compact_metadata")
                    .or_else(|| value.get("compactMetadata"))
                    .cloned()
                    .unwrap_or(Value::Null);
                let number =
                    |a: &str, b: &str| meta.get(a).or_else(|| meta.get(b)).and_then(Value::as_u64);
                out.extend(self.ensure_turn(now));
                if let Some(turn) = self.turn.as_mut() {
                    let (id, upsert) = turn.store.begin(
                        ItemBody::Compaction {
                            before_tokens: number("pre_tokens", "preTokens"),
                            after_tokens: number("post_tokens", "postTokens"),
                            summary: None,
                        },
                        None,
                        None,
                        now,
                    );
                    out.extend(upsert);
                    out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
                    turn.last_compaction_item = Some(id);
                }
            }
            "background_tasks_changed" => {
                self.background = value["tasks"].as_array().map_or(0, Vec::len) as u32;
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

    fn subagent_of(&mut self, value: &Value) -> Option<String> {
        let task = text_of(value, "task_id");
        if let Some(tool) = text_of(value, "tool_use_id") {
            if let Some(task) = task {
                self.tasks.insert(task, tool.clone());
            }
            return Some(tool);
        }
        let task = task?;
        Some(self.tasks.get(&task).cloned().unwrap_or(task))
    }

    fn on_task(&mut self, value: &Value, now: i64) -> Vec<EngineOutput> {
        let Some(native) = self.subagent_of(value) else {
            return Vec::new();
        };
        let subtype = value["subtype"].as_str().unwrap_or("");
        let title = text_of(value, "description").or_else(|| text_of(value, "prompt"));
        let mut out = self.ensure_turn(now);
        let Some(turn) = self.turn.as_mut() else {
            return out;
        };
        let id = match self.subagents.get(&native) {
            Some(id) if turn.store.get(id).is_some() => id.clone(),
            _ => {
                let (id, upsert) = turn.store.begin(
                    ItemBody::Subagent {
                        subagent_id: native.clone(),
                        prompt: title.clone().unwrap_or_default(),
                        progress: None,
                        result: None,
                    },
                    Some(NativeRef::Strong(native.clone())),
                    None,
                    now,
                );
                out.extend(upsert);
                self.subagents.insert(native.clone(), id.clone());
                id
            }
        };
        let ended = match subtype {
            "task_notification" => Some(value["status"].as_str().map(str::to_owned)),
            "task_updated" => match value.pointer("/patch/status").and_then(Value::as_str) {
                Some(status @ ("completed" | "failed" | "killed" | "stopped" | "cancelled")) => {
                    Some(Some(status.to_owned()))
                }
                _ => None,
            },
            _ => None,
        };
        let summary = text_of(value, "summary");
        out.extend(turn.store.update(&id, now, |item| {
            if item.title.is_none() {
                item.title = title.clone();
            }
            if let ItemBody::Subagent {
                progress, result, ..
            } = &mut item.body
            {
                if subtype == "task_progress" {
                    *progress = title.clone();
                }
                if summary.is_some() {
                    *result = summary.clone();
                }
            }
        }));
        if let Some(status) = ended {
            let status = match status.as_deref() {
                Some("failed" | "error") => ItemStatus::Failed,
                Some("stopped" | "killed" | "cancelled") => ItemStatus::Cancelled,
                _ => ItemStatus::Completed,
            };
            out.extend(turn.store.complete(&id, status, now));
        }
        out
    }

    fn parent_of(&self, value: &Value) -> Option<ItemId> {
        let parent = value["parent_tool_use_id"]
            .as_str()
            .filter(|id| !id.is_empty())?;
        self.subagents
            .get(parent)
            .or_else(|| self.tools.get(parent))
            .cloned()
    }

    fn on_stream(&mut self, value: &Value, now: i64) -> Vec<EngineOutput> {
        let event = &value["event"];
        let scope = value["parent_tool_use_id"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let parent = self.parent_of(value);
        let index = event["index"].as_u64();
        let mut out = Vec::new();
        match event["type"].as_str() {
            Some("message_start") => {
                if let (Some(turn), Some(id)) =
                    (self.turn.as_mut(), event["message"]["id"].as_str())
                {
                    note_call(turn, id, &event["message"]["usage"]);
                    turn.current.insert(scope, id.to_owned());
                }
            }
            Some("message_delta") => {
                if let Some(turn) = self.turn.as_mut() {
                    if let Some(id) = turn.current.get(&scope).cloned() {
                        note_call(turn, &id, &event["usage"]);
                        out.extend(turn_usage(turn).map(EngineOutput::UsageUpdated));
                    }
                }
            }
            Some("content_block_start") => {
                let (Some(index), Some(block)) = (index, event.get("content_block")) else {
                    return out;
                };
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
                    Some("tool_use") => {
                        let name = block["name"].as_str().unwrap_or("tool").to_owned();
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
                match (turn.blocks.get_mut(&(scope, index)), delta["type"].as_str()) {
                    (Some(Block::Text(id)), Some("text_delta")) => {
                        let id = id.clone();
                        let chunk = delta["text"].as_str().unwrap_or("");
                        out.extend(turn.store.delta(&id, DeltaField::Text, chunk, now));
                    }
                    (Some(Block::Thinking(id)), Some("thinking_delta")) => {
                        let id = id.clone();
                        let chunk = delta["thinking"].as_str().unwrap_or("");
                        out.extend(turn.store.delta(&id, DeltaField::Reasoning, chunk, now));
                    }
                    (Some(Block::Tool { json, .. }), Some("input_json_delta")) => {
                        json.push_str(delta["partial_json"].as_str().unwrap_or(""));
                    }
                    _ => {}
                }
            }
            Some("content_block_stop") => {
                let Some(index) = index else {
                    return out;
                };
                let block = self
                    .turn
                    .as_mut()
                    .and_then(|turn| turn.blocks.remove(&(scope, index)));
                match block {
                    Some(Block::Text(id)) => {
                        if let Some(turn) = self.turn.as_mut() {
                            out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
                            out.extend(crate::rich_items::emit_rich_items(
                                &mut turn.store,
                                &id,
                                now,
                                "claude",
                            ));
                        }
                    }
                    Some(Block::Thinking(id)) => {
                        if let Some(turn) = self.turn.as_mut() {
                            out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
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
            "Bash" => ItemBody::Command {
                command: input["command"].as_str().unwrap_or("").to_owned(),
                cwd: None,
                output: None,
                output_truncated: false,
                exit_code: None,
                failed_output: false,
            },
            "TodoWrite" => ItemBody::TodoList {
                steps: todo_steps(input),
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
        self.tool_inputs.insert(native.to_owned(), input.clone());
        let Some(turn) = self.turn.as_mut() else {
            return out;
        };
        if let Some(id) = self.tools.get(native) {
            let title = text_of(&input, "description");
            out.extend(turn.store.update(id, now, |item| {
                if title.is_some() {
                    item.title = title.clone();
                }
                match &mut item.body {
                    ItemBody::Command { command, .. } => {
                        *command = input["command"].as_str().unwrap_or("").to_owned();
                    }
                    ItemBody::TodoList { steps, .. } => *steps = todo_steps(&input),
                    ItemBody::Tool { input: kept, .. } => *kept = input.clone(),
                    _ => {}
                }
            }));
        }
        if matches!(name, "Agent" | "Task") {
            if let Some(sub) = self.subagents.get(native) {
                let title = text_of(&input, "description");
                out.extend(turn.store.update(sub, now, |item| {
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
        if (model.is_some() && model != self.model) || (effort.is_some() && effort != self.effort) {
            if model.is_some() {
                self.model = model;
            }
            if effort.is_some() {
                self.effort = effort;
            }
            out.push(self.session_record(StartupPhase::Ready, None));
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
        for block in message["content"].as_array().into_iter().flatten() {
            match block["type"].as_str() {
                Some("tool_use") => {
                    if let Some(native) = block["id"].as_str() {
                        let name = block["name"].as_str().unwrap_or("tool");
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
                        out.extend(crate::rich_items::emit_rich_items(
                            &mut turn.store,
                            &id,
                            now,
                            "claude",
                        ));
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn on_user(&mut self, value: &Value, now: i64) -> Vec<EngineOutput> {
        let mut out = Vec::new();
        if value["isSynthetic"].as_bool() == Some(true) {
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
        let blocks: Vec<Value> = value["message"]["content"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|block| block["type"].as_str() == Some("tool_result"))
            .collect();
        if blocks.is_empty() {
            return out;
        }
        out.extend(self.ensure_turn(now));
        let single = blocks.len() == 1;
        for block in blocks {
            let Some(native) = block["tool_use_id"].as_str() else {
                continue;
            };
            let Some(id) = self.tools.get(native).cloned() else {
                continue;
            };
            let failed = block["is_error"].as_bool().unwrap_or(false);
            let text = result_text(&block);
            let structured = if failed {
                json!({ "isError": true, "content": text })
            } else if single && value.get("toolUseResult").is_some() {
                value["toolUseResult"].clone()
            } else {
                block.get("content").cloned().unwrap_or(Value::Null)
            };
            let name = self.tool_names.get(native).cloned().unwrap_or_default();
            let background = self
                .tool_inputs
                .get(native)
                .is_some_and(|input| input["run_in_background"].as_bool() == Some(true));
            let Some(turn) = self.turn.as_mut() else {
                continue;
            };
            out.extend(turn.store.update(&id, now, |item| {
                if matches!(item.body, ItemBody::Command { .. }) {
                    item.push_output(&text);
                }
                match &mut item.body {
                    ItemBody::Command { failed_output, .. } => *failed_output = failed,
                    ItemBody::Tool { output, .. } => *output = Some(structured.clone()),
                    _ => {}
                }
            }));
            let status = if failed {
                ItemStatus::Failed
            } else {
                ItemStatus::Completed
            };
            out.extend(turn.store.complete(&id, status, now));
            if status == ItemStatus::Completed {
                out.extend(crate::rich_items::emit_rich_items(
                    &mut turn.store,
                    &id,
                    now,
                    "claude",
                ));
            }
            if matches!(name.as_str(), "Agent" | "Task") && !background {
                if let Some(sub) = self.subagents.get(native).cloned() {
                    out.extend(turn.store.update(&sub, now, |item| {
                        if let ItemBody::Subagent { result, .. } = &mut item.body {
                            *result = Some(text.clone());
                        }
                    }));
                    out.extend(turn.store.complete(&sub, status, now));
                }
            }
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
        let failed = value["is_error"].as_bool().unwrap_or(false)
            || value["subtype"].as_str().unwrap_or("").starts_with("error");
        let answered = turn.store.items().iter().any(|item| {
            item.parent_id.is_none() && matches!(item.body, ItemBody::AssistantMessage { .. })
        });
        if !failed && !answered {
            if let Some(text) = text_of(value, "result") {
                let (id, upsert) = turn.store.begin(
                    ItemBody::AssistantMessage {
                        text,
                        streaming: false,
                    },
                    None,
                    None,
                    now,
                );
                out.extend(upsert);
                out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
                out.extend(crate::rich_items::emit_rich_items(
                    &mut turn.store,
                    &id,
                    now,
                    "claude",
                ));
            }
        }
        let usage = usage_of(value).map(|mut usage| {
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
        let outcome = if !failed {
            TerminalOutcome::Completed
        } else {
            match turn.stop {
                Some(Stop::Cancel) => TerminalOutcome::Cancelled,
                Some(Stop::Interrupt | Stop::Force) => TerminalOutcome::Interrupted,
                None => TerminalOutcome::Failed {
                    failure: self.failure_of(value),
                },
            }
        };
        out.extend(self.finish(&mut turn, outcome, Disposition::Reusable, usage, now));
        out
    }

    fn failure_of(&self, value: &Value) -> Failure {
        let listed = value["errors"]
            .as_array()
            .map(|errors| {
                errors
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .filter(|text| !text.is_empty());
        let message = text_of(value, "result")
            .or(listed)
            .unwrap_or_else(|| "The turn failed.".to_owned());
        let limited = self
            .rate_limit
            .as_ref()
            .filter(|rate| rate["status"].as_str() == Some("rejected"));
        match limited {
            Some(rate) => Failure::usage_limit(&message, reset_ms(rate)),
            None => Failure::new(FailureClass::ProviderError, &message),
        }
    }

    fn finish(
        &mut self,
        turn: &mut Turn,
        outcome: TerminalOutcome,
        disposition: Disposition,
        usage: Option<TokenUsage>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let mut out = turn.store.settle(outcome.item_status(), now);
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
        out
    }

    pub fn process_ended(&mut self, now: i64) -> Vec<EngineOutput> {
        self.asking.clear();
        let Some(mut turn) = self.turn.take() else {
            return Vec::new();
        };
        let outcome = match turn.stop {
            Some(Stop::Cancel) => TerminalOutcome::Cancelled,
            Some(Stop::Interrupt | Stop::Force) => TerminalOutcome::Interrupted,
            None => TerminalOutcome::Failed {
                failure: Failure::new(FailureClass::TransportError, STOPPED_BEFORE_ANSWER),
            },
        };
        self.finish(&mut turn, outcome, Disposition::Broken, None, now)
    }

    pub fn failed_to_send(&mut self, message: &str, now: i64) -> Vec<EngineOutput> {
        let Some(mut turn) = self.turn.take() else {
            return Vec::new();
        };
        let outcome = TerminalOutcome::Failed {
            failure: Failure::new(FailureClass::TransportError, message),
        };
        self.finish(&mut turn, outcome, Disposition::Broken, None, now)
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
                    if self.grants.find(&context).is_some() {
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
                        rule: rule.clone(),
                        plan_approved: turn.plan_approved,
                    };
                    self.asking.insert(
                        native.to_owned(),
                        Asking {
                            tool,
                            input,
                            suggestions,
                            kind,
                            rule,
                            elicitation: false,
                            tool_use: request["tool_use_id"].as_str().map(str::to_owned),
                        },
                    );
                    effects.push(Effect::Gate {
                        native: native.to_owned(),
                        ask,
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
                        tool: server,
                        input,
                        suggestions: Value::Null,
                        kind: RequestKind::McpElicitation,
                        rule: None,
                        elicitation: true,
                        tool_use: None,
                    },
                );
                effects.push(Effect::Gate {
                    native: native.to_owned(),
                    ask,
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
            channel: String::new(),
            member: String::new(),
            kind,
            rule,
            misty_tool: false,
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
        let Some(asking) = self.asking.remove(native) else {
            return Vec::new();
        };
        let answer =
            |response: Value| vec![Effect::Write(answers::control_response(native, response))];
        match verdict {
            GateVerdict::Allow if asking.elicitation => answer(answers::elicitation(true)),
            GateVerdict::Allow => answer(answers::allow(&asking.input)),
            GateVerdict::Deny(_) if asking.elicitation => answer(answers::elicitation(false)),
            GateVerdict::Deny(message) => answer(answers::deny(&message)),
            GateVerdict::Ask => {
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
                let reason = match asking.kind {
                    RequestKind::McpElicitation => Some(asking.tool.clone()),
                    _ => None,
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
                        reason,
                        options: Vec::new(),
                        target_item: target,
                        action: Some(crate::approval_action::ApprovalAction::claude(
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

    pub fn has_request(&self, request: &RequestId) -> bool {
        self.pending.contains_key(request)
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
                },
                RequestAnswer::Approval(decision),
            ) => {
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
                    answers::deny(&crate::approvals::declined_message(decision.note())),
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
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let (id, upsert) = turn.store.begin(
            ItemBody::Notice {
                level: NoticeLevel::Info,
                message: message.to_owned(),
            },
            None,
            None,
            now,
        );
        let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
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
