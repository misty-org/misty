use std::collections::HashMap;

use serde_json::{json, Value};

use crate::engine::adapter::{PlanDecision, RequestAnswer, TurnInput};
use crate::engine::approvals::{
    declined_message, pick_option, ApprovalAnswer, ApprovalDecision, ApprovalOption, AskContext,
    Grants, OptionKind, RequestKind, DECLINED,
};
use crate::engine::engine::EngineKind;
use crate::engine::gate::{GateAsk, GateVerdict};
use crate::engine::ids::{derive_request_id, ItemId, NativeRef, RequestId, ThreadId, TurnId};
use crate::engine::item_store::ItemStore;
use crate::engine::items::{ItemBody, ItemStatus, PlanReviewState, Question, TodoStatus, TodoStep};
use crate::engine::output::{
    DeltaField, Disposition, EngineOutput, Failure, FailureClass, McpReport, SessionRecord,
    StartupPhase, TerminalOutcome, TurnRecord, TurnStatus, TurnTerminal,
};
use crate::engine::usage::{token_count, TokenUsage};

use super::client_policy;
use super::flavor::{Extension, Flavor};
use super::omp;
use super::rpc;

pub const STOPPED_BEFORE_ANSWER: &str = "The engine stopped before it answered.";
pub const REFUSED: &str = "The engine refused to answer.";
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Steer,
    Interrupt,
    Cancel,
    Force,
}

#[derive(Debug)]
pub enum Effect {
    Out(EngineOutput),
    Write(String),
    Gate { native: String, ask: GateAsk },
    Granted(crate::engine::approvals::Grant),
    CancelPrompt,
    FsWrite { id: Value, params: Value },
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
    rule: Option<String>,
    options: Vec<ApprovalOption>,
    tool: Option<String>,
    touched: Vec<String>,
    write: Option<Value>,
}

struct Turn {
    record: TurnRecord,
    store: ItemStore,
    text: Option<ItemId>,
    thought: Option<ItemId>,
    todos: Option<ItemId>,
    stop: Option<Stop>,
    usage: Option<TokenUsage>,
    plan_approved: bool,
    written: Vec<String>,
}

pub struct State {
    engine: EngineKind,
    flavor: Flavor,
    thread: ThreadId,
    session: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    mcp: Option<McpReport>,
    turn: Option<Turn>,
    tools: HashMap<String, ItemId>,
    tool_names: HashMap<String, String>,
    helpers: HashMap<String, ItemId>,
    waiting_helpers: Vec<String>,
    children: HashMap<String, String>,
    pending: HashMap<RequestId, Pending>,
    asking: HashMap<String, Asking>,
    grants: Grants,
    /// Commands allowed in this turn that OMP will ask about once more.
    omp_allowed: Vec<String>,
    context: Option<(u64, Option<u64>)>,
    request_ordinal: u32,
    loading: bool,
    folder: Option<std::path::PathBuf>,
}

fn text_of(content: Option<&Value>) -> String {
    let Some(content) = content else {
        return String::new();
    };
    if let Some(text) = content.as_str() {
        return text.to_owned();
    }
    if let Some(text) = content.get("text").and_then(Value::as_str) {
        return text.to_owned();
    }
    if let Some(parts) = content.as_array() {
        return parts
            .iter()
            .map(|part| {
                part.as_str()
                    .map(str::to_owned)
                    .or_else(|| part.get("text").and_then(Value::as_str).map(str::to_owned))
                    .unwrap_or_else(|| text_of(part.get("content")))
            })
            .collect();
    }
    String::new()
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

/// The tool's own name. A title that is a whole sentence ("Write `notes.txt`") names the
/// call, not the tool, so the kind stands in for it.
fn tool_name(update: &Value) -> Option<String> {
    let title = tool_title(update)?;
    if !title.contains(|c: char| c.is_whitespace() || matches!(c, '`' | '/' | '\\')) {
        return Some(title);
    }
    update
        .get("kind")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|kind| !kind.is_empty() && *kind != "other")
        .map(str::to_owned)
        .or(Some(title))
}

/// What the engine says the call is about, once it says more than the tool's name.
fn call_title(update: &Value) -> Option<String> {
    tool_title(update).filter(|title| title.contains(char::is_whitespace))
}

/// The call's input, with the file and the change filled in from its locations and diff when
/// the engine left them out of the raw input.
fn told_input(update: &Value, known: &Value) -> Option<Value> {
    let raw = update
        .get("rawInput")
        .filter(|input| !input.is_null() && **input != json!({}));
    let mut input = match raw.unwrap_or(known) {
        Value::Null => serde_json::Map::new(),
        Value::Object(fields) => fields.clone(),
        other => return raw.is_some().then(|| other.clone()),
    };
    let names_file = [
        "path",
        "file_path",
        "filePath",
        "absolute_path",
        "target_file",
    ]
    .iter()
    .any(|key| input.contains_key(*key));
    let diff = update["content"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|part| part["type"] == "diff");
    let path = diff
        .and_then(|diff| diff["path"].as_str())
        .or_else(|| update["locations"][0]["path"].as_str());
    if raw.is_none() && path.is_none() {
        return None;
    }
    if let (false, Some(path)) = (names_file, path) {
        input.insert("path".into(), json!(path));
    }
    if let (true, Some(diff)) = (input.keys().all(|key| key == "path"), diff) {
        input.insert(
            "old_string".into(),
            json!(diff["oldText"].as_str().unwrap_or("")),
        );
        input.insert(
            "new_string".into(),
            json!(diff["newText"].as_str().unwrap_or("")),
        );
    }
    Some(Value::Object(input))
}

fn tool_output(update: &Value) -> Option<Value> {
    update
        .get("rawOutput")
        .filter(|output| !output.is_null())
        .cloned()
        .or_else(|| {
            update
                .get("content")
                .filter(|content| !content.is_null())
                .cloned()
        })
}

fn todo_status(status: Option<&str>) -> TodoStatus {
    match status.unwrap_or("") {
        "in_progress" => TodoStatus::Running,
        "completed" => TodoStatus::Completed,
        "failed" => TodoStatus::Failed,
        _ => TodoStatus::Pending,
    }
}

fn plan_steps(update: &Value) -> Vec<TodoStep> {
    update["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(at, entry)| {
            let text = entry["content"]
                .as_str()
                .or_else(|| entry["title"].as_str())
                .map(str::trim)
                .filter(|text| !text.is_empty())?;
            Some(TodoStep {
                id: format!("{at}"),
                text: text.to_owned(),
                status: todo_status(entry["status"].as_str()),
                note: None,
                depth: 0,
            })
        })
        .collect()
}

// Keep a bounded plain-text warning, never the provider's metadata object.
fn option_warning(option: &Value) -> Option<String> {
    let warning = &option["_meta"]["agy.security.warning"];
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
            Some(ApprovalOption {
                warning: option_warning(option),
                label: option["name"].as_str().unwrap_or(&id).to_owned(),
                kind: OptionKind::from_acp(option["kind"].as_str().unwrap_or("")),
                id,
            })
        })
        .collect()
}

pub fn usage_of(result: &Value) -> Option<TokenUsage> {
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
    Some(TokenUsage::from_buckets(
        input.saturating_sub(cached).saturating_sub(write),
        cached,
        write,
        output,
        reasoning,
    ))
}

fn failure_of(error: &rpc::RpcError) -> Failure {
    let lower = error.message.to_ascii_lowercase();
    if ["rate limit", "quota", "usage limit", "too many requests"]
        .iter()
        .any(|marker| lower.contains(marker))
    {
        return Failure::usage_limit(&error.message, None).with_code(error.code.to_string());
    }
    if lower.contains("auth") || lower.contains("sign in") || lower.contains("login") {
        return Failure::new(FailureClass::SignInNeeded, &error.message)
            .with_code(error.code.to_string());
    }
    Failure::new(FailureClass::ProviderError, &error.message).with_code(error.code.to_string())
}

impl State {
    pub fn new(
        engine: EngineKind,
        flavor: Flavor,
        thread: ThreadId,
        session: Option<String>,
    ) -> Self {
        Self {
            engine,
            flavor,
            thread,
            session,
            model: None,
            effort: None,
            mcp: None,
            turn: None,
            tools: HashMap::new(),
            tool_names: HashMap::new(),
            helpers: HashMap::new(),
            waiting_helpers: Vec::new(),
            children: HashMap::new(),
            pending: HashMap::new(),
            asking: HashMap::new(),
            grants: Grants::default(),
            omp_allowed: Vec::new(),
            context: None,
            request_ordinal: 0,
            loading: false,
            folder: None,
        }
    }

    pub fn set_folder(&mut self, folder: std::path::PathBuf) {
        self.folder = Some(folder);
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
        if let Some(turn) = self.turn.as_mut() {
            for path in paths {
                if !turn.written.contains(path) {
                    turn.written.push(path.clone());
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
        let Some(turn) = self.turn.as_mut() else {
            return vec![Effect::Write(rpc::error(
                id,
                rpc::INVALID_REQUEST,
                "No turn is running.",
            ))];
        };
        if let Some(at) = turn.written.iter().position(|kept| *kept == key) {
            turn.written.remove(at);
            return vec![Effect::FsWrite {
                id: id.clone(),
                params: params.clone(),
            }];
        }
        let plan_approved = turn.plan_approved;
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
            thread: self.thread.clone(),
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
                rule,
                options: write_options(),
                tool: None,
                touched: Vec::new(),
                write: Some(params.clone()),
            },
        );
        vec![Effect::Gate { native, ask }]
    }

    pub fn native_session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    pub fn turn_open(&self) -> Option<&TurnId> {
        self.turn.as_ref().map(|turn| &turn.record.turn_id)
    }

    pub fn turn_sender(&self) -> Option<&str> {
        self.turn.as_ref()?.record.sender.as_deref()
    }

    pub fn stop(&self) -> Option<Stop> {
        self.turn.as_ref()?.stop
    }

    pub fn set_stop(&mut self, stop: Stop) {
        if let Some(turn) = self.turn.as_mut() {
            if turn.stop.is_none() || turn.stop == Some(Stop::Steer) || stop == Stop::Force {
                turn.stop = Some(stop);
            }
        }
    }

    pub fn clear_steer_stop(&mut self) {
        if let Some(turn) = self.turn.as_mut() {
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

    pub fn reset_process(&mut self) {
        self.asking.clear();
        self.omp_allowed.clear();
        self.children.clear();
        self.waiting_helpers.clear();
    }

    fn session_record(&self, phase: StartupPhase) -> EngineOutput {
        EngineOutput::SessionUpdated(SessionRecord {
            thread_id: self.thread.clone(),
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
            text: None,
            thought: None,
            todos: None,
            stop: None,
            usage: None,
            plan_approved: false,
            written: Vec::new(),
        });
        out
    }

    pub fn pause_for_steer(
        &mut self,
        result: &Result<Value, rpc::RpcError>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let mut out = Self::close_text(turn, now);
        if let Ok(value) = result {
            if let Some(mut usage) = usage_of(value) {
                if let Some((used, size)) = self.context {
                    usage.context_used = Some(used);
                    usage.context_window = size;
                }
                turn.usage = Some(usage);
                out.push(EngineOutput::UsageUpdated(usage));
            }
        }
        if turn.stop == Some(Stop::Steer) {
            turn.stop = None;
        }
        out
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
        let mut out = Self::close_text(turn, now);
        let (id, upsert) = turn.store.begin(
            ItemBody::UserMessage {
                text: text.to_owned(),
                attachments: attachments.to_vec(),
                intent: crate::engine::items::InputIntent::Steer,
                sender: Some(sender.to_owned()),
            },
            (!client_message_id.is_empty())
                .then(|| NativeRef::Strong(client_message_id.to_owned())),
            None,
            now,
        );
        out.extend(upsert);
        out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
        out.push(EngineOutput::SteerUpdated {
            message_item: id,
            status: crate::engine::output::SteerStatus::Completed,
        });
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

    fn close_text(turn: &mut Turn, now: i64) -> Vec<EngineOutput> {
        let mut out = Vec::new();
        for id in [turn.text.take(), turn.thought.take()]
            .into_iter()
            .flatten()
        {
            out.extend(turn.store.update(&id, now, |item| {
                match &mut item.body {
                    ItemBody::AssistantMessage { streaming, .. }
                    | ItemBody::Reasoning { streaming, .. } => *streaming = false,
                    _ => {}
                }
                item.finish(ItemStatus::Completed, now);
            }));
            out.extend(crate::engine::rich_items::emit_rich_items(
                &mut turn.store,
                &id,
                now,
                "acp",
            ));
        }
        out
    }

    fn stream(&mut self, reasoning: bool, chunk: &str, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let other = if reasoning {
            turn.text.take()
        } else {
            turn.thought.take()
        };
        if let Some(id) = other {
            out.extend(turn.store.update(&id, now, |item| {
                match &mut item.body {
                    ItemBody::AssistantMessage { streaming, .. }
                    | ItemBody::Reasoning { streaming, .. } => *streaming = false,
                    _ => {}
                }
                item.finish(ItemStatus::Completed, now);
            }));
            out.extend(crate::engine::rich_items::emit_rich_items(
                &mut turn.store,
                &id,
                now,
                "acp",
            ));
        }
        let slot = if reasoning {
            &mut turn.thought
        } else {
            &mut turn.text
        };
        let id = match slot {
            Some(id) => id.clone(),
            None => {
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
                let (id, upsert) = turn.store.begin(body, None, None, now);
                out.extend(upsert);
                *slot = Some(id.clone());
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

    fn child_parent(&mut self, params: &Value) -> Result<Option<ItemId>, ()> {
        let Some(session) = params["sessionId"].as_str() else {
            return Ok(None);
        };
        if self.session.as_deref().is_none_or(|main| main == session) {
            return Ok(None);
        }
        let helper = match self.children.get(session) {
            Some(helper) => helper.clone(),
            None => {
                if self.waiting_helpers.is_empty() {
                    return Err(());
                }
                let helper = self.waiting_helpers.remove(0);
                self.children.insert(session.to_owned(), helper.clone());
                helper
            }
        };
        Ok(self.helpers.get(&helper).cloned())
    }

    pub fn set_loading(&mut self, loading: bool) {
        self.loading = loading;
    }

    pub fn on_notification(&mut self, method: &str, params: &Value, now: i64) -> Vec<Effect> {
        if method != "session/update" || self.loading {
            return Vec::new();
        }
        let update = params.get("update").unwrap_or(params);
        let parent = match self.child_parent(params) {
            Ok(parent) => parent,
            Err(()) => return Vec::new(),
        };
        let kind = update["sessionUpdate"].as_str().unwrap_or("");
        let child = parent.is_some();
        let out = match kind {
            "agent_message_chunk" if !child => {
                let text = text_of(update.get("content"));
                self.stream(false, &text, now)
            }
            "agent_thought_chunk" if !child => {
                let text = text_of(update.get("content"));
                self.stream(true, &text, now)
            }
            "tool_call" => self.tool_started(update, parent, now),
            "tool_call_update" => self.tool_updated(update, parent, now),
            "plan" if !child => self.plan(update, now),
            "usage_update" if !child => self.context_usage(update),
            "current_mode_update" | "config_option_update" | "session_info_update" if !child => {
                self.session_state(update)
            }
            _ => Vec::new(),
        };
        out.into_iter().map(Effect::Out).collect()
    }

    fn session_state(&mut self, update: &Value) -> Vec<EngineOutput> {
        let mut changed = false;
        for option in update["configOptions"].as_array().into_iter().flatten() {
            let Some(value) = option["currentValue"].as_str().filter(|v| !v.is_empty()) else {
                continue;
            };
            let id = option["id"].as_str().unwrap_or("");
            let category = option["category"].as_str().unwrap_or("");
            let slot = match (category, id) {
                ("model", _) | (_, "model") => &mut self.model,
                ("thought_level", _) | (_, "reasoning_effort" | "effort" | "thought_level") => {
                    &mut self.effort
                }
                _ => continue,
            };
            let value = Some(value.to_owned());
            if *slot != value {
                *slot = value;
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
        let Some(used) = update["used"].as_u64() else {
            return Vec::new();
        };
        let size = update["size"].as_u64();
        self.context = Some((used, size));
        let usage = TokenUsage {
            context_used: Some(used),
            context_window: size,
            ..TokenUsage::default()
        };
        if let Some(turn) = self.turn.as_mut() {
            let mut kept = turn.usage.unwrap_or_default();
            kept.context_used = usage.context_used;
            kept.context_window = usage.context_window;
            turn.usage = Some(kept);
        }
        vec![EngineOutput::UsageUpdated(usage)]
    }

    fn plan(&mut self, update: &Value, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let steps = plan_steps(update);
        let mut out = Self::close_text(turn, now);
        match turn.todos.clone() {
            Some(id) => out.extend(turn.store.update(&id, now, |item| {
                if let ItemBody::TodoList { steps: kept, .. } = &mut item.body {
                    *kept = steps;
                }
            })),
            None => {
                let (id, upsert) = turn.store.begin(
                    ItemBody::TodoList {
                        steps,
                        explanation: None,
                    },
                    None,
                    None,
                    now,
                );
                out.extend(upsert);
                turn.todos = Some(id);
            }
        }
        out
    }

    fn tool_started(
        &mut self,
        update: &Value,
        parent: Option<ItemId>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(call) = tool_call_id(update) else {
            return Vec::new();
        };
        if self.tools.contains_key(&call) {
            return self.tool_updated(update, parent, now);
        }
        let name = tool_title(update).unwrap_or_else(|| "tool".to_owned());
        let shown = tool_name(update).unwrap_or_else(|| name.clone());
        let title = call_title(update);
        let input = told_input(update, &Value::Null).unwrap_or(Value::Null);
        let spawns = parent.is_none() && self.flavor.spawns_subagent(&name);
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let mut out = if parent.is_none() {
            Self::close_text(turn, now)
        } else {
            Vec::new()
        };
        let (id, upsert) = turn.store.begin(
            ItemBody::Tool {
                name: shown,
                server: None,
                input: input.clone(),
                output: None,
                pictures: Vec::new(),
            },
            Some(NativeRef::Strong(call.clone())),
            parent.clone(),
            now,
        );
        out.extend(upsert);
        out.extend(turn.store.update(&id, now, |item| {
            item.status = ItemStatus::Running;
            item.title = title;
        }));
        if spawns {
            let prompt = input["prompt"]
                .as_str()
                .or_else(|| input["description"].as_str())
                .unwrap_or("")
                .to_owned();
            let (helper, upsert) = turn.store.begin(
                ItemBody::Subagent {
                    subagent_id: call.clone(),
                    prompt,
                    progress: None,
                    result: None,
                },
                Some(NativeRef::Strong(call.clone())),
                None,
                now,
            );
            out.extend(upsert);
            out.extend(
                turn.store
                    .update(&helper, now, |item| item.status = ItemStatus::Running),
            );
            self.helpers.insert(call.clone(), id.clone());
            self.waiting_helpers.push(call.clone());
        }
        self.tools.insert(call.clone(), id);
        self.tool_names.insert(call, name);
        out
    }

    fn tool_updated(
        &mut self,
        update: &Value,
        parent: Option<ItemId>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(call) = tool_call_id(update) else {
            return Vec::new();
        };
        if !self.tools.contains_key(&call) {
            let mut started = self.tool_started(update, parent.clone(), now);
            if !self.tools.contains_key(&call) {
                return started;
            }
            started.extend(self.tool_updated(update, parent, now));
            return started;
        }
        let id = self.tools[&call].clone();
        let status = update["status"].as_str().unwrap_or("");
        let title = call_title(update);
        let output = tool_output(update);
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let done = matches!(status, "completed" | "failed");
        out.extend(turn.store.update(&id, now, |item| {
            if title.is_some() {
                item.title = title;
            }
            if let ItemBody::Tool {
                input: kept,
                output: kept_output,
                ..
            } = &mut item.body
            {
                if let Some(input) = told_input(update, kept) {
                    *kept = input;
                }
                if done {
                    *kept_output = match (status, output) {
                        ("failed", None) => Some(json!({ "isError": true, "content": "" })),
                        ("failed", Some(output)) => Some(json!({
                            "isError": true,
                            "content": text_of(Some(&output)),
                        })),
                        (_, output) => output,
                    };
                }
            }
            if done {
                let end = if status == "failed" {
                    ItemStatus::Failed
                } else {
                    ItemStatus::Completed
                };
                item.finish(end, now);
            }
        }));
        if done && status == "completed" {
            out.extend(crate::engine::rich_items::emit_rich_items(
                &mut turn.store,
                &id,
                now,
                "acp",
            ));
        }
        let helper = (done && self.helpers.contains_key(&call))
            .then(|| turn.store.id_for_native("subagent", &call).cloned())
            .flatten();
        if let Some(helper) = helper {
            let failed = status == "failed";
            let result = turn.store.get(&id).and_then(|item| match &item.body {
                ItemBody::Tool { output, .. } => output.as_ref().map(|o| text_of(Some(o))),
                _ => None,
            });
            let background = self.flavor.subagent_runs_on(&turn_input(turn, &id));
            if failed || !background {
                out.extend(turn.store.update(&helper, now, |item| {
                    if let ItemBody::Subagent { result: kept, .. } = &mut item.body {
                        *kept = result;
                    }
                    item.finish(
                        if failed {
                            ItemStatus::Failed
                        } else {
                            ItemStatus::Completed
                        },
                        now,
                    );
                }));
            }
        }
        out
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

    fn ask_context(&self, kind: RequestKind, rule: Option<String>) -> AskContext {
        AskContext {
            engine: self.engine,
            thread: self.thread.clone(),
            channel: String::new(),
            member: String::new(),
            kind,
            rule,
            misty_tool: false,
        }
    }

    fn waiting(&mut self, request: &RequestId) -> Option<EngineOutput> {
        let turn = self.turn.as_mut()?;
        turn.record.status = TurnStatus::Waiting;
        turn.record.waiting_on = Some(request.clone());
        Some(EngineOutput::TurnUpdated(turn.record.clone()))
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
        Some(EngineOutput::TurnUpdated(turn.record.clone()))
    }

    pub fn on_agent_request(
        &mut self,
        id: &Value,
        method: &str,
        params: &Value,
        now: i64,
    ) -> Vec<Effect> {
        let native = rpc::id_key(id);
        if self.turn.is_none() && method == "session/request_permission" {
            return vec![Effect::Write(Self::cancelled(id))];
        }
        if self.turn.is_none() {
            return vec![Effect::Write(rpc::error(
                id,
                rpc::INVALID_REQUEST,
                "No turn is running.",
            ))];
        }
        if method == "session/request_permission" {
            return self.permission(id, &native, params);
        }
        if self.engine == EngineKind::OMP && method == "elicitation/create" {
            if let Some(asked) = omp::permission(params) {
                return self.omp_form(id, &native, &asked);
            }
        }
        match self.flavor.extension(method, params) {
            Extension::Question { questions, context } => {
                self.question(id, &native, params, questions, context, now)
            }
            Extension::Decline(result) => vec![Effect::Write(rpc::result(id, result))],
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
    fn omp_form(&mut self, id: &Value, native: &str, asked: &Value) -> Vec<Effect> {
        let rule = client_policy::rule_of(&asked["toolCall"]);
        let allowed = self
            .omp_allowed
            .iter()
            .position(|kept| Some(kept) == rule.as_ref());
        if let Some(at) = allowed {
            self.omp_allowed.swap_remove(at);
            return vec![Effect::Write(rpc::result(id, omp::approved()))];
        }
        self.permission(id, native, asked)
    }

    /// Remembers a command allowed the ordinary way, for the form OMP sends next about it.
    fn omp_allows(&mut self, options: &[ApprovalOption], rule: Option<&String>) {
        let form = options
            .iter()
            .any(|option| omp::reply(&option.id).is_some());
        if self.engine == EngineKind::OMP && !form {
            self.omp_allowed.extend(rule.cloned());
        }
    }

    fn permission(&mut self, id: &Value, native: &str, params: &Value) -> Vec<Effect> {
        let call = params.get("toolCall").cloned().unwrap_or(Value::Null);
        let kind = client_policy::request_kind(&call);
        let rule = client_policy::rule_of(&call);
        let options = options_of(params);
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
        if self
            .grants
            .find(&self.ask_context(kind, rule.clone()))
            .is_some()
        {
            self.allow_writes(&touched);
            self.omp_allows(&options, rule.as_ref());
            return vec![Effect::Write(Self::selected(
                id,
                &options,
                &ApprovalDecision::AllowOnce,
            ))];
        }
        let Some(turn) = self.turn.as_ref() else {
            return vec![Effect::Write(Self::cancelled(id))];
        };
        let ask = GateAsk {
            engine: self.engine,
            thread: self.thread.clone(),
            turn: turn.record.turn_id.clone(),
            kind,
            tool: tool_title(&call).unwrap_or_else(|| "tool".to_owned()),
            input: call.clone(),
            rule: rule.clone(),
            plan_approved: turn.plan_approved,
        };
        self.asking.insert(
            native.to_owned(),
            Asking {
                id: id.clone(),
                call,
                kind,
                rule,
                options,
                tool,
                touched,
                write: None,
            },
        );
        vec![Effect::Gate {
            native: native.to_owned(),
            ask,
        }]
    }

    fn allowed(id: &Value, options: &[ApprovalOption], write: Option<Value>) -> Effect {
        match write {
            Some(params) => Effect::FsWrite {
                id: id.clone(),
                params,
            },
            None => Effect::Write(Self::selected(id, options, &ApprovalDecision::AllowOnce)),
        }
    }

    fn cancelled(id: &Value) -> String {
        rpc::result(id, json!({ "outcome": { "outcome": "cancelled" } }))
    }

    fn selected(id: &Value, options: &[ApprovalOption], decision: &ApprovalDecision) -> String {
        let wanted = match decision {
            ApprovalDecision::AllowThread | ApprovalDecision::AllowAlways => {
                ApprovalDecision::AllowOnce
            }
            other => other.clone(),
        };
        match pick_option(options, &wanted) {
            Some(option) => rpc::result(
                id,
                omp::reply(&option.id).unwrap_or_else(
                    || json!({ "outcome": { "outcome": "selected", "optionId": option.id } }),
                ),
            ),
            None => rpc::result(id, json!({ "outcome": { "outcome": "cancelled" } })),
        }
    }

    pub fn gate_result(&mut self, native: &str, verdict: GateVerdict, now: i64) -> Vec<Effect> {
        let Some(asking) = self.asking.remove(native) else {
            return Vec::new();
        };
        match verdict {
            GateVerdict::Allow => {
                self.allow_writes(&asking.touched);
                self.omp_allows(&asking.options, asking.rule.as_ref());
                vec![Self::allowed(&asking.id, &asking.options, asking.write)]
            }
            GateVerdict::Deny(message) => vec![Effect::Write(match asking.write {
                Some(_) => rpc::error(&asking.id, WRITE_REFUSED, &message),
                None => Self::selected(&asking.id, &asking.options, &ApprovalDecision::Deny),
            })],
            GateVerdict::Ask => {
                let Some(request) = self.next_request(native) else {
                    return vec![Effect::Write(match asking.write {
                        Some(_) => {
                            rpc::error(&asking.id, rpc::INVALID_REQUEST, "No turn is running.")
                        }
                        None => Self::cancelled(&asking.id),
                    })];
                };
                let target = asking
                    .tool
                    .as_deref()
                    .and_then(|tool| self.tools.get(tool))
                    .cloned();
                let Some(turn) = self.turn.as_mut() else {
                    return vec![Effect::Write(match asking.write {
                        Some(_) => {
                            rpc::error(&asking.id, rpc::INVALID_REQUEST, "No turn is running.")
                        }
                        None => Self::cancelled(&asking.id),
                    })];
                };
                let prompt = tool_title(&asking.call).unwrap_or_else(|| "Use a tool".to_owned());
                // Kimi's title names only the tool. What it wants to do is in the text below it.
                let reason = (self.engine == EngineKind::KIMI)
                    .then(|| asking.call["content"].as_array())
                    .flatten()
                    .and_then(|content| {
                        content
                            .iter()
                            .find_map(|entry| entry["content"]["text"].as_str())
                    })
                    .map(str::to_owned);
                let (item, upsert) = turn.store.begin(
                    ItemBody::ApprovalRequest {
                        request_id: request.clone(),
                        kind: asking.kind,
                        prompt,
                        reason,
                        options: asking.options.clone(),
                        target_item: target,
                        action: None,
                        answer: None,
                    },
                    Some(NativeRef::Weak(native.to_owned())),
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
                    Pending::Approval {
                        id: asking.id,
                        item,
                        kind: asking.kind,
                        rule: asking.rule,
                        options: asking.options,
                        touched: asking.touched,
                        write: asking.write,
                    },
                );
                out.extend(self.waiting(&request));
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
        let Some(request) = self.next_request(native) else {
            return Vec::new();
        };
        let tool = params["toolCallId"].as_str().map(str::to_owned);
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let mut out = Self::close_text(turn, now);
        let (item, upsert) = turn.store.begin(
            ItemBody::InputRequest {
                request_id: request.clone(),
                questions,
                answers: None,
                by_user: None,
            },
            Some(NativeRef::Weak(tool.unwrap_or_else(|| native.to_owned()))),
            None,
            now,
        );
        out.extend(upsert);
        out.extend(
            turn.store
                .update(&item, now, |item| item.status = ItemStatus::Waiting),
        );
        self.pending.insert(
            request.clone(),
            Pending::Question {
                id: id.clone(),
                item,
                context,
            },
        );
        out.extend(self.waiting(&request));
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
        let Some(request) = self.next_request(native) else {
            return Vec::new();
        };
        let plan_id = format!("{}/{plan_native}", self.engine.id());
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let mut out = Self::close_text(turn, now);
        let (item, upsert) = turn.store.begin(
            ItemBody::ProposedPlan {
                plan_id,
                markdown,
                streaming: false,
                review: PlanReviewState::Waiting {
                    request_id: request.clone(),
                },
            },
            Some(NativeRef::Weak(plan_native.to_owned())),
            None,
            now,
        );
        out.extend(upsert);
        out.extend(
            turn.store
                .update(&item, now, |item| item.status = ItemStatus::Waiting),
        );
        self.pending.insert(
            request.clone(),
            Pending::Plan {
                id: id.clone(),
                item,
            },
        );
        out.extend(self.waiting(&request));
        out.into_iter().map(Effect::Out).collect()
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
        match (&pending, answer) {
            (
                Pending::Approval {
                    id,
                    item,
                    kind,
                    rule,
                    options,
                    touched,
                    write,
                },
                RequestAnswer::Approval(decision),
            ) => {
                if decision.allows() {
                    self.allow_writes(touched);
                    self.omp_allows(options, rule.as_ref());
                    out.push(Self::allowed(id, options, write.clone()));
                } else if write.is_some() {
                    out.push(Effect::Write(rpc::error(
                        id,
                        WRITE_REFUSED,
                        &declined_message(decision.note()),
                    )));
                } else {
                    out.push(Effect::Write(Self::selected(id, options, &decision)));
                }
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
                    out.push(Effect::CancelPrompt);
                }
                let recorded = ApprovalAnswer {
                    decision,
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
            (Pending::Question { id, item, context }, RequestAnswer::Input(answers)) => {
                out.push(Effect::Write(rpc::result(
                    id,
                    self.flavor.question_answer(context, Some(&answers))?,
                )));
                let by = by.to_owned();
                if let Some(turn) = self.turn.as_mut() {
                    out.extend(
                        turn.store
                            .update(item, now, |item| {
                                if let ItemBody::InputRequest {
                                    answers: kept,
                                    by_user,
                                    ..
                                } = &mut item.body
                                {
                                    *kept = Some(answers.clone());
                                    *by_user = Some(by.clone());
                                }
                                item.finish(ItemStatus::Completed, now);
                            })
                            .map(Effect::Out),
                    );
                }
            }
            (Pending::Question { id, item, context }, RequestAnswer::Approval(_)) => {
                out.push(Effect::Write(rpc::result(
                    id,
                    self.flavor.question_answer(context, None)?,
                )));
                if let Some(turn) = self.turn.as_mut() {
                    out.extend(
                        turn.store
                            .complete(item, ItemStatus::Cancelled, now)
                            .map(Effect::Out),
                    );
                }
            }
            (Pending::Plan { id, item }, RequestAnswer::Plan(decision)) => {
                let (frame, review) = match &decision {
                    PlanDecision::Approve => (
                        self.flavor.plan_answer(true, None),
                        PlanReviewState::Approved {
                            by_user: Some(by.to_owned()),
                        },
                    ),
                    PlanDecision::KeepPlanning { note } => (
                        self.flavor.plan_answer(false, note.as_deref()),
                        PlanReviewState::KeepPlanning {
                            note: note.clone(),
                            by_user: Some(by.to_owned()),
                        },
                    ),
                };
                out.push(Effect::Write(rpc::result(id, frame)));
                if let Some(turn) = self.turn.as_mut() {
                    turn.plan_approved = decision == PlanDecision::Approve;
                    out.extend(
                        turn.store
                            .update(item, now, |item| {
                                if let ItemBody::ProposedPlan { review: kept, .. } = &mut item.body
                                {
                                    *kept = review;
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
        if let Some(resumed) = self.resumed() {
            out.push(Effect::Out(resumed));
        }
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
            if let Some(turn) = self.turn.as_mut() {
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
        out.extend(turn.store.settle(outcome.item_status(), now));
        self.pending.clear();
        self.asking.clear();
        self.omp_allowed.clear();
        turn.record.status = outcome.turn_status();
        turn.record.ended_at_ms = Some(now);
        turn.record.waiting_on = None;
        turn.record.usage = turn.usage;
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

    pub fn prompt_ended(
        &mut self,
        result: Result<Value, rpc::RpcError>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(mut turn) = self.turn.take() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let stopped = turn.stop;
        let outcome = match &result {
            Ok(value) => {
                if let Some(mut usage) = usage_of(value) {
                    if let Some((used, size)) = self.context {
                        usage.context_used = Some(used);
                        usage.context_window = size;
                    }
                    turn.usage = Some(usage);
                    out.push(EngineOutput::UsageUpdated(usage));
                }
                match (value["stopReason"].as_str().unwrap_or("end_turn"), stopped) {
                    (_, Some(Stop::Cancel)) => TerminalOutcome::Cancelled,
                    ("cancelled", Some(Stop::Interrupt | Stop::Force)) => {
                        TerminalOutcome::Interrupted
                    }
                    ("cancelled", None | Some(Stop::Steer)) => TerminalOutcome::Cancelled,
                    ("refusal", _) => TerminalOutcome::Failed {
                        failure: Failure::new(FailureClass::ProviderError, REFUSED),
                    },
                    _ => TerminalOutcome::Completed,
                }
            }
            Err(error) => match stopped {
                Some(Stop::Cancel) => TerminalOutcome::Cancelled,
                Some(Stop::Interrupt | Stop::Force) => TerminalOutcome::Interrupted,
                None | Some(Stop::Steer) => TerminalOutcome::Failed {
                    failure: failure_of(error),
                },
            },
        };
        let disposition = if result.is_ok() {
            Disposition::Reusable
        } else {
            Disposition::Broken
        };
        out.extend(self.finish(turn, outcome, disposition, now));
        out
    }

    pub fn process_ended(&mut self, now: i64) -> Vec<EngineOutput> {
        self.reset_process();
        let Some(turn) = self.turn.take() else {
            return Vec::new();
        };
        let outcome = match turn.stop {
            Some(Stop::Cancel) => TerminalOutcome::Cancelled,
            Some(Stop::Interrupt | Stop::Force) => TerminalOutcome::Interrupted,
            None | Some(Stop::Steer) => TerminalOutcome::Failed {
                failure: Failure::new(FailureClass::TransportError, STOPPED_BEFORE_ANSWER),
            },
        };
        self.finish(turn, outcome, Disposition::Broken, now)
    }

    pub fn failed_to_start(&mut self, message: &str, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.take() else {
            return Vec::new();
        };
        let outcome = match turn.stop {
            Some(Stop::Cancel) => TerminalOutcome::Cancelled,
            Some(Stop::Interrupt | Stop::Force) => TerminalOutcome::Interrupted,
            None | Some(Stop::Steer) => TerminalOutcome::Failed {
                failure: Failure::new(FailureClass::TransportError, message),
            },
        };
        self.finish(turn, outcome, Disposition::Broken, now)
    }

    pub fn notice(&mut self, message: &str, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let (id, upsert) = turn.store.begin(
            ItemBody::Notice {
                level: crate::engine::items::NoticeLevel::Info,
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

    #[cfg(test)]
    pub(crate) fn open_items(&self) -> std::collections::HashSet<ItemId> {
        self.turn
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

fn turn_input(turn: &Turn, id: &ItemId) -> Value {
    turn.store
        .get(id)
        .and_then(|item| match &item.body {
            ItemBody::Tool { input, .. } => Some(input.clone()),
            _ => None,
        })
        .unwrap_or(Value::Null)
}

#[cfg(test)]
#[path = "translate_tests.rs"]
mod tests;
