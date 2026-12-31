//! Flexible JSON-line / stream-json wire translation for CLIs that do not speak ACP natively
//! (such as `cursor-agent --print --output-format stream-json` or `pi --mode rpc`).

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::engine::approvals::Grants;
use crate::engine::engine::EngineKind;
use crate::engine::harness::TurnInput;
use crate::engine::ids::{ItemId, ThreadId, TurnId};
use crate::engine::items::{Item, ItemBody, ItemStatus};
use crate::engine::output::{
    DeltaField, Disposition, EngineOutput, Failure, FailureClass, ItemDelta, SessionRecord,
    StartupPhase, TerminalOutcome, TurnRecord, TurnStatus, TurnTerminal,
};
use crate::engine::providers::pi;
use crate::engine::usage::TokenUsage;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JsonlProtocol {
    /// Cursor / Claude-style NDJSON stream (`--output-format stream-json`):
    /// `system/init`, `assistant`, `content_block_delta`, `tool_use`, `tool_result`, `result`.
    StreamJson,
    /// Pi RPC line protocol (`pi --mode rpc`):
    /// stdin `{"type":"prompt","message":...}` / `{"type":"abort"}`,
    /// stdout `message_update`, `tool_execution_start`, `tool_execution_end`, `agent_end`/`turn_end`.
    PiRpc,
    /// Generic JSON-line or plain-text line streaming adapter.
    #[default]
    GenericJsonl,
}

impl JsonlProtocol {
    /// True when the subprocess stays alive across turns and reads JSON commands on stdin.
    pub fn is_persistent_rpc(self) -> bool {
        matches!(self, Self::PiRpc)
    }
}

pub struct State {
    pub(crate) kind: EngineKind,
    pub(crate) protocol: JsonlProtocol,
    pub(crate) thread: ThreadId,
    pub(crate) native_session: Option<String>,
    pub(crate) model: Option<String>,
    pub(crate) turn: Option<TurnState>,
    pub(crate) stopped: bool,
    pub(crate) held: HashMap<String, pi::Held>,
    pub(crate) asked: HashMap<String, pi::Asked>,
    pub(crate) grants: Grants,
    pub(crate) background: pi::background::PiSession,
    pub(crate) context_window: Option<u64>,
    /// Where pictures in a result are kept. Without it they aren't shown.
    pub(crate) pictures: Option<PathBuf>,
}

pub(crate) struct TurnState {
    pub(crate) id: TurnId,
    pub(crate) sender: String,
    pub(crate) started_at_ms: i64,
    pub(crate) next_ordinal: u32,
    pub(crate) assistant_item: Option<Item>,
    pub(crate) reasoning_item: Option<Item>,
    pub(crate) tools: HashMap<String, Item>,
    pub(crate) approvals: HashMap<String, Item>,
    pub(crate) failure: Option<String>,
    pub(crate) usage: TokenUsage,
    pub(crate) has_usage: bool,
    pub(crate) terminal_sent: bool,
    pub(crate) pi: pi::steps::PiTurn,
}

impl TurnState {
    pub(crate) fn new(id: TurnId, sender: String, now_ms: i64) -> Self {
        Self {
            id,
            sender,
            started_at_ms: now_ms,
            next_ordinal: 1,
            assistant_item: None,
            reasoning_item: None,
            tools: HashMap::new(),
            approvals: HashMap::new(),
            failure: None,
            usage: TokenUsage::default(),
            has_usage: false,
            terminal_sent: false,
            pi: pi::steps::PiTurn::default(),
        }
    }

    pub(crate) fn alloc_ordinal(&mut self) -> u32 {
        let ord = self.next_ordinal;
        self.next_ordinal += 1;
        ord
    }
}

impl State {
    pub fn new(
        kind: EngineKind,
        protocol: JsonlProtocol,
        thread: ThreadId,
        native_session: Option<String>,
    ) -> Self {
        Self {
            kind,
            protocol,
            thread,
            native_session,
            model: None,
            turn: None,
            stopped: false,
            held: HashMap::new(),
            asked: HashMap::new(),
            grants: Grants::default(),
            background: pi::background::PiSession::default(),
            context_window: None,
            pictures: None,
        }
    }

    pub fn with_pictures(mut self, folder: Option<PathBuf>) -> Self {
        self.pictures = folder;
        self
    }

    pub fn native_session(&self) -> Option<&str> {
        self.native_session.as_deref()
    }

    pub fn open_turn(&self) -> Option<&TurnId> {
        self.turn
            .as_ref()
            .filter(|turn| !turn.terminal_sent)
            .map(|turn| &turn.id)
    }

    pub fn mark_stopped(&mut self) {
        self.stopped = true;
    }

    pub fn begin_turn(&mut self, input: &TurnInput, now_ms: i64) -> Vec<EngineOutput> {
        self.stopped = false;
        let mut record = TurnRecord::new(
            self.thread.clone(),
            input.turn.clone(),
            Some(input.sender.clone()),
        );
        record.status = TurnStatus::Running;
        record.started_at_ms = Some(now_ms);
        self.turn = Some(TurnState::new(
            input.turn.clone(),
            input.sender.clone(),
            now_ms,
        ));
        self.background.began(&input.turn, &input.sender);
        vec![EngineOutput::TurnUpdated(record)]
    }

    pub fn on_line(&mut self, line: &str, now_ms: i64) -> Vec<EngineOutput> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            if self.protocol == JsonlProtocol::GenericJsonl {
                return self.append_assistant_delta(&format!("{trimmed}\n"), now_ms);
            }
            return Vec::new();
        };
        match self.protocol {
            JsonlProtocol::StreamJson => self.on_stream_json(&value, now_ms),
            JsonlProtocol::PiRpc => self.on_pi_rpc(&value, now_ms),
            JsonlProtocol::GenericJsonl => self.on_generic_json(&value, now_ms),
        }
    }

    pub fn on_process_exit(&mut self, exit_code: Option<i32>, now_ms: i64) -> Vec<EngineOutput> {
        let mut out = self.pi_closed(now_ms);
        out.extend(self.end_with_process(exit_code, now_ms));
        out
    }

    fn end_with_process(&mut self, exit_code: Option<i32>, now_ms: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_ref() else {
            return Vec::new();
        };
        if turn.terminal_sent {
            return Vec::new();
        }
        if self.stopped {
            return self.finish_turn(TerminalOutcome::Interrupted, Disposition::Broken, now_ms);
        }
        match exit_code {
            Some(0) | None if self.protocol == JsonlProtocol::PiRpc => self.finish_turn(
                TerminalOutcome::Failed {
                    failure: Failure::new(
                        FailureClass::TransportError,
                        "Pi closed before it finished.",
                    ),
                },
                Disposition::Broken,
                now_ms,
            ),
            Some(0) | None => {
                self.finish_turn(TerminalOutcome::Completed, Disposition::Reusable, now_ms)
            }
            Some(code) => self.finish_turn(
                TerminalOutcome::Failed {
                    failure: Failure::new(
                        FailureClass::ProviderError,
                        &format!("{} exited with status {code}", self.kind.display_name()),
                    ),
                },
                Disposition::Broken,
                now_ms,
            ),
        }
    }

    pub fn failed_to_start(&mut self, message: &str, now_ms: i64) -> Vec<EngineOutput> {
        self.finish_turn(
            TerminalOutcome::Failed {
                failure: Failure::new(FailureClass::TransportError, message),
            },
            Disposition::Broken,
            now_ms,
        )
    }

    pub(super) fn emit_session(
        &mut self,
        session_id: Option<String>,
        model: Option<String>,
    ) -> Vec<EngineOutput> {
        let mut changed = false;
        if let Some(id) = session_id.filter(|s| !s.is_empty()) {
            if self.native_session.as_deref() != Some(id.as_str()) {
                self.native_session = Some(id);
                changed = true;
            }
        }
        if let Some(m) = model.filter(|s| !s.is_empty()) {
            if self.model.as_deref() != Some(m.as_str()) {
                self.model = Some(m);
                changed = true;
            }
        }
        if !changed {
            return Vec::new();
        }
        vec![EngineOutput::SessionUpdated(SessionRecord {
            thread_id: self.thread.clone(),
            native_session_id: self.native_session.clone(),
            model: self.model.clone(),
            effort: None,
            phase: StartupPhase::Ready,
            runtime: None,
            interaction: None,
            mcp: None,
        })]
    }

    pub(crate) fn append_assistant_delta(&mut self, chunk: &str, now_ms: i64) -> Vec<EngineOutput> {
        if chunk.is_empty() {
            return Vec::new();
        }
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(item) = turn.assistant_item.as_mut() {
            item.push_text(chunk);
            out.push(EngineOutput::ItemDelta(ItemDelta {
                item_id: item.id.clone(),
                field: DeltaField::Text,
                chunk: chunk.to_owned(),
            }));
        } else {
            let ordinal = turn.alloc_ordinal();
            let id = ItemId::from(format!("{}:assistant:{ordinal}", turn.id));
            let mut item = Item::new(
                id,
                self.thread.clone(),
                turn.id.clone(),
                ordinal,
                ItemBody::AssistantMessage {
                    text: chunk.to_owned(),
                    streaming: true,
                },
            );
            item.started_at_ms = Some(now_ms);
            out.push(EngineOutput::upserted(&item));
            turn.assistant_item = Some(item);
        }
        out
    }

    pub(crate) fn append_reasoning_delta(&mut self, chunk: &str, now_ms: i64) -> Vec<EngineOutput> {
        if chunk.is_empty() {
            return Vec::new();
        }
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(item) = turn.reasoning_item.as_mut() {
            item.push_text(chunk);
            out.push(EngineOutput::ItemDelta(ItemDelta {
                item_id: item.id.clone(),
                field: DeltaField::Reasoning,
                chunk: chunk.to_owned(),
            }));
        } else {
            let ordinal = turn.alloc_ordinal();
            let id = ItemId::from(format!("{}:reasoning:{ordinal}", turn.id));
            let mut item = Item::new(
                id,
                self.thread.clone(),
                turn.id.clone(),
                ordinal,
                ItemBody::Reasoning {
                    text: chunk.to_owned(),
                    streaming: true,
                },
            );
            item.started_at_ms = Some(now_ms);
            out.push(EngineOutput::upserted(&item));
            turn.reasoning_item = Some(item);
        }
        out
    }

    fn start_tool(
        &mut self,
        tool_id: &str,
        name: &str,
        input: Value,
        now_ms: i64,
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let ordinal = turn.alloc_ordinal();
        let key = if tool_id.is_empty() {
            format!("tool-{ordinal}")
        } else {
            tool_id.to_owned()
        };
        let id = ItemId::from(format!("{}:tool:{key}", turn.id));
        let mut item = Item::new(
            id,
            self.thread.clone(),
            turn.id.clone(),
            ordinal,
            ItemBody::Tool {
                name: name.to_owned(),
                server: None,
                input,
                output: None,
                pictures: Vec::new(),
            },
        );
        item.started_at_ms = Some(now_ms);
        let out = vec![EngineOutput::upserted(&item)];
        turn.tools.insert(key, item);
        out
    }

    fn finish_tool(
        &mut self,
        tool_id: &str,
        output: Value,
        is_error: bool,
        now_ms: i64,
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let Some(item) = turn.tools.get_mut(tool_id) else {
            return Vec::new();
        };
        if let ItemBody::Tool {
            output: ref mut slot,
            ..
        } = item.body
        {
            *slot = Some(output);
        }
        item.finish(
            if is_error {
                ItemStatus::Failed
            } else {
                ItemStatus::Completed
            },
            now_ms,
        );
        vec![EngineOutput::upserted(item)]
    }

    fn record_usage(&mut self, value: &Value) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let input = value["input_tokens"]
            .as_u64()
            .or_else(|| value["inputTokens"].as_u64())
            .or_else(|| value["prompt_tokens"].as_u64());
        let output = value["output_tokens"]
            .as_u64()
            .or_else(|| value["outputTokens"].as_u64())
            .or_else(|| value["completion_tokens"].as_u64());
        let cache_read = value["cache_read_input_tokens"]
            .as_u64()
            .or_else(|| value["cacheReadTokens"].as_u64());
        let cache_write = value["cache_creation_input_tokens"]
            .as_u64()
            .or_else(|| value["cacheWriteTokens"].as_u64());
        let cost_usd = value["total_cost_usd"]
            .as_f64()
            .or_else(|| value["cost_usd"].as_f64())
            .or_else(|| value["costUsd"].as_f64());

        if input.is_none() && output.is_none() && cost_usd.is_none() {
            return Vec::new();
        }
        if let Some(v) = input {
            turn.usage.input_uncached = v;
        }
        if let Some(v) = output {
            turn.usage.output = v;
        }
        if let Some(v) = cache_read {
            turn.usage.input_cached = v;
        }
        if let Some(v) = cache_write {
            turn.usage.cache_write = v;
        }
        turn.usage.total = turn.usage.computed_total();
        if let Some(v) = cost_usd {
            turn.usage.cost_usd = Some(v);
        }
        turn.has_usage = true;
        vec![EngineOutput::UsageUpdated(turn.usage)]
    }

    fn finish_turn(
        &mut self,
        outcome: TerminalOutcome,
        disposition: Disposition,
        now_ms: i64,
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        if turn.terminal_sent {
            return Vec::new();
        }
        turn.terminal_sent = true;
        let item_status = outcome.item_status();
        let mut out = Vec::new();
        if disposition != Disposition::Broken {
            turn.leave_pi(&mut self.background, self.stopped, now_ms);
        }
        if let Some(item) = turn.reasoning_item.as_mut() {
            if item.settle(item_status, now_ms) {
                out.push(EngineOutput::upserted(item));
            }
        }
        if let Some(item) = turn.assistant_item.as_mut() {
            if item.settle(item_status, now_ms) {
                out.push(EngineOutput::upserted(item));
            }
        }
        for item in turn.tools.values_mut().chain(turn.approvals.values_mut()) {
            if item.settle(item_status, now_ms) {
                out.push(EngineOutput::upserted(item));
            }
        }
        out.extend(turn.end_pi(&self.thread, item_status, now_ms));
        // Told before the end, or what goes on would be closed with the turn.
        out.extend(self.background.background());
        let mut record = TurnRecord::new(
            self.thread.clone(),
            turn.id.clone(),
            Some(turn.sender.clone()),
        );
        record.status = outcome.turn_status();
        record.started_at_ms = Some(turn.started_at_ms);
        record.ended_at_ms = Some(now_ms);
        if turn.has_usage {
            record.usage = Some(turn.usage);
        }
        out.push(EngineOutput::TurnUpdated(record));
        out.push(EngineOutput::Terminal(TurnTerminal {
            thread_id: self.thread.clone(),
            turn_id: turn.id.clone(),
            outcome,
            disposition,
            prompt_dropped: false,
        }));
        out
    }

    fn on_stream_json(&mut self, value: &Value, now_ms: i64) -> Vec<EngineOutput> {
        let kind = value["type"].as_str().unwrap_or("");
        match kind {
            "system" => {
                let session_id = value["session_id"]
                    .as_str()
                    .or_else(|| value["sessionId"].as_str())
                    .map(str::to_owned);
                let model = value["model"].as_str().map(str::to_owned);
                self.emit_session(session_id, model)
            }
            "content_block_delta" => {
                let delta = &value["delta"];
                if let Some(text) = delta["text"].as_str() {
                    self.append_assistant_delta(text, now_ms)
                } else if let Some(thinking) = delta["thinking"].as_str() {
                    self.append_reasoning_delta(thinking, now_ms)
                } else {
                    Vec::new()
                }
            }
            "assistant" => {
                let mut out = Vec::new();
                if let Some(session_id) = value["session_id"].as_str() {
                    out.extend(self.emit_session(Some(session_id.to_owned()), None));
                }
                let content = &value["message"]["content"];
                if let Some(text) = content.as_str() {
                    out.extend(self.append_assistant_delta(text, now_ms));
                } else if let Some(blocks) = content.as_array() {
                    for block in blocks {
                        match block["type"].as_str() {
                            Some("text") => {
                                if let Some(text) = block["text"].as_str() {
                                    out.extend(self.append_assistant_delta(text, now_ms));
                                }
                            }
                            Some("thinking") => {
                                if let Some(thinking) = block["thinking"].as_str() {
                                    out.extend(self.append_reasoning_delta(thinking, now_ms));
                                }
                            }
                            Some("tool_use") => {
                                let id = block["id"].as_str().unwrap_or("");
                                let name = block["name"].as_str().unwrap_or("tool");
                                let input = block["input"].clone();
                                out.extend(self.start_tool(id, name, input, now_ms));
                            }
                            _ => {}
                        }
                    }
                }
                out
            }
            "tool_call" | "tool_use" => {
                let subtype = value["subtype"].as_str().unwrap_or("started");
                let call_id = value["call_id"]
                    .as_str()
                    .or_else(|| value["id"].as_str())
                    .unwrap_or("");
                if subtype == "completed" {
                    let result = value
                        .get("tool_call")
                        .or_else(|| value.get("result"))
                        .cloned()
                        .unwrap_or(Value::Null);
                    let is_err = value["is_error"].as_bool() == Some(true);
                    self.finish_tool(call_id, result, is_err, now_ms)
                } else {
                    let name = value["name"]
                        .as_str()
                        .or_else(|| {
                            value["tool_call"]
                                .as_object()
                                .and_then(|obj| obj.keys().next().map(String::as_str))
                        })
                        .unwrap_or("tool");
                    let input = value
                        .get("input")
                        .or_else(|| value.get("tool_call"))
                        .cloned()
                        .unwrap_or_else(|| json!({}));
                    self.start_tool(call_id, name, input, now_ms)
                }
            }
            "tool_result" => {
                let id = value["tool_use_id"]
                    .as_str()
                    .or_else(|| value["call_id"].as_str())
                    .or_else(|| value["id"].as_str())
                    .unwrap_or("");
                let output = value
                    .get("content")
                    .or_else(|| value.get("output"))
                    .cloned()
                    .unwrap_or(Value::Null);
                let is_error = value["is_error"].as_bool() == Some(true);
                self.finish_tool(id, output, is_error, now_ms)
            }
            "result" => {
                let mut out = Vec::new();
                if let Some(session_id) = value["session_id"].as_str() {
                    out.extend(self.emit_session(Some(session_id.to_owned()), None));
                }
                if let Some(usage) = value.get("usage") {
                    out.extend(self.record_usage(usage));
                }
                out.extend(self.record_usage(value));
                let is_error = value["is_error"].as_bool() == Some(true)
                    || value["subtype"].as_str() == Some("error");
                if is_error {
                    let message = value["error"]
                        .as_str()
                        .or_else(|| value["result"].as_str())
                        .unwrap_or("The turn failed.");
                    out.extend(self.finish_turn(
                        TerminalOutcome::Failed {
                            failure: Failure::new(FailureClass::ProviderError, message),
                        },
                        Disposition::Reusable,
                        now_ms,
                    ));
                } else {
                    if let Some(text) = value["result"].as_str().filter(|t| !t.is_empty()) {
                        let empty_so_far = self
                            .turn
                            .as_ref()
                            .is_some_and(|t| t.assistant_item.is_none());
                        if empty_so_far {
                            out.extend(self.append_assistant_delta(text, now_ms));
                        }
                    }
                    out.extend(self.finish_turn(
                        TerminalOutcome::Completed,
                        Disposition::Reusable,
                        now_ms,
                    ));
                }
                out
            }
            _ => self.on_generic_json(value, now_ms),
        }
    }

    fn on_pi_rpc(&mut self, value: &Value, now_ms: i64) -> Vec<EngineOutput> {
        let kind = value["type"].as_str().unwrap_or("");
        match kind {
            // Misty's own questions, too late or refused by an older Pi. They say nothing about the turn.
            "response"
                if value["id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with("misty-"))
                    || value["command"] == "clear_queue"
                    || value["command"] == "abort" =>
            {
                Vec::new()
            }
            "response" if value["command"] == "prompt" && value["success"] == true => {
                // An extension's own command answers here and starts no run.
                if value["data"]["disposition"] == "handled" {
                    return self.finish_turn(
                        TerminalOutcome::Completed,
                        Disposition::Reusable,
                        now_ms,
                    );
                }
                Vec::new()
            }
            "response" if value["command"] == "compact" => match self.pi_compacted(value) {
                Some(outcome) => self.finish_turn(outcome, Disposition::Reusable, now_ms),
                None => Vec::new(),
            },
            "session_start" | "ready" | "response" => {
                let session_id = value["sessionId"]
                    .as_str()
                    .or_else(|| value["data"]["sessionId"].as_str())
                    .map(str::to_owned);
                let model = value["model"]
                    .as_str()
                    .or_else(|| value["data"]["model"].as_str())
                    .map(str::to_owned);
                let mut out = self.emit_session(session_id, model);
                if value["success"].as_bool() == Some(false) {
                    let message = value["error"].as_str().unwrap_or("Pi RPC command failed.");
                    out.extend(self.finish_turn(
                        TerminalOutcome::Failed {
                            failure: Failure::new(FailureClass::ProviderError, message),
                        },
                        Disposition::Reusable,
                        now_ms,
                    ));
                }
                out
            }
            "message_start" => self.pi_message_start(&value["message"]),
            "message_update" => self.pi_message_update(value, now_ms),
            "tool_execution_start" => self.pi_tool_start(value, now_ms),
            "tool_execution_update" => self.pi_tool_update(value, now_ms),
            "tool_execution_end" => self.pi_tool_end(value, now_ms),
            "compaction_start" => self.pi_compaction_start(now_ms),
            "compaction_end" => self.pi_compaction_end(value, now_ms),
            "auto_retry_start" => self.pi_retry_start(value, now_ms),
            "auto_retry_end" => self.pi_retry_end(value, now_ms),
            "extension_error" => self.pi_extension_error(value, now_ms),
            "agent_start" => self.pi_wake(now_ms),
            // A run has many turns, and Pi may retry after `agent_end`. `agent_settled` is the end.
            "turn_end" => Vec::new(),
            "agent_end" if value["willRetry"].is_boolean() => Vec::new(),
            "message_end" if value["message"]["role"] == "custom" => {
                self.pi_custom_message(&value["message"], now_ms)
            }
            "message_end" => self.end_pi_message(&value["message"], now_ms),
            "agent_settled" => {
                let failure = self.turn.as_mut().and_then(|turn| turn.failure.take());
                let outcome = match failure {
                    _ if self.stopped || value["aborted"] == true => TerminalOutcome::Interrupted,
                    Some(message) => TerminalOutcome::Failed {
                        failure: Failure::new(FailureClass::ProviderError, &message),
                    },
                    None => TerminalOutcome::Completed,
                };
                self.finish_turn(outcome, Disposition::Reusable, now_ms)
            }
            // These carry text of their own that isn't part of the answer.
            "extension_ui_request" | "turn_start" | "queue_update" => Vec::new(),
            "agent_end" => {
                let mut out = Vec::new();
                if let Some(usage) = value.get("usage").or_else(|| value["message"].get("usage")) {
                    out.extend(self.record_usage(usage));
                }
                if let Some(err) = value["error"].as_str().filter(|s| !s.is_empty()) {
                    out.extend(self.finish_turn(
                        TerminalOutcome::Failed {
                            failure: Failure::new(FailureClass::ProviderError, err),
                        },
                        Disposition::Reusable,
                        now_ms,
                    ));
                } else {
                    out.extend(self.finish_turn(
                        TerminalOutcome::Completed,
                        Disposition::Reusable,
                        now_ms,
                    ));
                }
                out
            }
            _ => self.on_generic_json(value, now_ms),
        }
    }

    /// Closes the message's text, so what comes after a tool starts a new one, and adds up its cost.
    fn end_pi_message(&mut self, message: &Value, now_ms: i64) -> Vec<EngineOutput> {
        if message["role"] != "assistant" {
            return Vec::new();
        }
        let window = self.context_window;
        let Some(turn) = self.turn.as_mut().filter(|turn| !turn.terminal_sent) else {
            return Vec::new();
        };
        turn.failure = (message["stopReason"] == "error").then(|| {
            message["errorMessage"]
                .as_str()
                .unwrap_or("Pi couldn't get an answer from the model.")
                .to_owned()
        });
        let mut out = Vec::new();
        for mut item in [turn.reasoning_item.take(), turn.assistant_item.take()]
            .into_iter()
            .flatten()
        {
            if item.settle(ItemStatus::Completed, now_ms) {
                out.push(EngineOutput::upserted(&item));
            }
        }
        let used = &message["usage"];
        if used.is_object() {
            let count = |key: &str| used[key].as_u64().unwrap_or(0);
            turn.usage.input_uncached += count("input");
            turn.usage.output += count("output");
            turn.usage.input_cached += count("cacheRead");
            turn.usage.cache_write += count("cacheWrite");
            turn.usage.reasoning += count("reasoning");
            turn.usage.total = turn.usage.computed_total();
            if count("totalTokens") > 0 {
                turn.usage.context_used = Some(count("totalTokens"));
                turn.usage.context_window = window;
            }
            if let Some(cost) = used["cost"]["total"].as_f64() {
                turn.usage.cost_usd = Some(turn.usage.cost_usd.unwrap_or(0.0) + cost);
            }
            turn.has_usage = true;
            out.push(EngineOutput::UsageUpdated(turn.usage));
        }
        out
    }

    fn on_generic_json(&mut self, value: &Value, now_ms: i64) -> Vec<EngineOutput> {
        let mut out = Vec::new();
        if let Some(session_id) = value["session_id"]
            .as_str()
            .or_else(|| value["sessionId"].as_str())
        {
            out.extend(self.emit_session(
                Some(session_id.to_owned()),
                value["model"].as_str().map(str::to_owned),
            ));
        }
        if let Some(delta) = value["delta"]
            .as_str()
            .or_else(|| value["text"].as_str())
            .or_else(|| value["content"].as_str())
        {
            out.extend(self.append_assistant_delta(delta, now_ms));
        }
        if let Some(usage) = value.get("usage") {
            out.extend(self.record_usage(usage));
        }
        if let Some(err) = value["error"].as_str().filter(|s| !s.is_empty()) {
            out.extend(self.finish_turn(
                TerminalOutcome::Failed {
                    failure: Failure::new(FailureClass::ProviderError, err),
                },
                Disposition::Reusable,
                now_ms,
            ));
        } else if value["done"].as_bool() == Some(true)
            || matches!(
                value["type"].as_str(),
                Some("done" | "complete" | "completed")
            )
        {
            out.extend(self.finish_turn(TerminalOutcome::Completed, Disposition::Reusable, now_ms));
        }
        out
    }
}
