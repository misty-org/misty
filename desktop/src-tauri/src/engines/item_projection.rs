use std::collections::{HashMap, HashSet};

use misty_agents::engine::items::{ItemBody, ItemStatus, TodoStatus};
use misty_agents::engine::output::{DeltaField, EngineOutput, TerminalOutcome};
use misty_agents::engine::{Item, ItemId, TurnId};
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Payload {
    pub(crate) kind: &'static str,
    pub(crate) data: Value,
}

fn payload(kind: &'static str, data: Value) -> Payload {
    Payload { kind, data }
}

#[derive(Default)]
struct ToolSeen {
    args: Option<Value>,
    closed: bool,
}

#[derive(Default)]
pub(crate) struct Projector {
    texts: HashMap<ItemId, usize>,
    /// What helpers say and think.
    inside: HashSet<ItemId>,
    tools: HashMap<ItemId, ToolSeen>,
    helpers: HashMap<ItemId, bool>,
    natives: HashMap<ItemId, String>,
    agent_rows: HashSet<String>,
    asked: HashSet<ItemId>,
    session: Option<String>,
    model: (Option<String>, Option<String>),
    turns: HashSet<TurnId>,
}

fn tool_name(item: &Item) -> String {
    match &item.body {
        ItemBody::Command { .. } => "Bash".into(),
        ItemBody::Tool {
            name,
            server: Some(server),
            ..
        } if !server.is_empty() && !name.starts_with("mcp__") => format!("mcp__{server}__{name}"),
        ItemBody::Tool { name, .. } => name.clone(),
        ItemBody::FileChange { .. } => "apply_patch".into(),
        ItemBody::Search { .. } => "web_search".into(),
        ItemBody::FileRead { .. } => "Read".into(),
        _ => "tool".into(),
    }
}

fn tool_args(item: &Item) -> Value {
    match &item.body {
        ItemBody::Command { command, .. } => {
            let mut args = json!({ "command": command });
            if let Some(title) = &item.title {
                args["description"] = json!(title);
            }
            args
        }
        ItemBody::Tool { input, .. } => input.clone(),
        ItemBody::FileChange { path, changes, .. } => {
            let first = changes.first();
            json!({
                "path": path,
                "kind": first.map(|change| change.kind),
                "diff": first.and_then(|change| change.diff.clone()),
                "changes": changes,
            })
        }
        ItemBody::Search { queries, .. } => json!({ "query": queries.join(" ") }),
        ItemBody::FileRead { path, .. } => json!({ "file_path": path }),
        _ => Value::Null,
    }
}

fn tool_result(item: &Item) -> Value {
    let failed = item.status == ItemStatus::Failed;
    match &item.body {
        ItemBody::Command { output, .. } => {
            let text = output.clone().unwrap_or_default();
            if failed {
                json!({ "isError": true, "content": text })
            } else {
                json!({ "stdout": text, "stderr": "", "interrupted": false })
            }
        }
        ItemBody::Tool { output, .. } => match output {
            Some(output) => output.clone(),
            None if failed => json!({ "isError": true, "content": "" }),
            None => Value::Null,
        },
        ItemBody::FileChange { .. } => {
            json!({ "status": if failed { "failed" } else { "completed" } })
        }
        ItemBody::Search { results, .. } => json!({ "results": results }),
        ItemBody::FileRead { .. } if failed => json!({ "isError": true, "content": "" }),
        ItemBody::FileRead { .. } => json!({ "status": "completed" }),
        _ => Value::Null,
    }
}

/// The words of an answer, which some tools give as a list of blocks.
fn content_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|block| block["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn output_text(item: &Item) -> String {
    match &item.body {
        ItemBody::Command { output, .. } => output.clone().unwrap_or_default(),
        ItemBody::Tool {
            output: Some(output),
            ..
        } => match output {
            Value::String(text) => text.clone(),
            other => content_text(other.get("content").unwrap_or(other)),
        },
        _ => String::new(),
    }
}

fn tool_args_value(value: &Value) -> Option<Value> {
    match value {
        Value::Null => None,
        Value::Object(map) if map.is_empty() => None,
        Value::Array(items) if items.is_empty() => None,
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return None;
            }
            match serde_json::from_str::<Value>(trimmed) {
                Ok(parsed) => tool_args_value(&parsed).or_else(|| Some(json!(trimmed))),
                Err(_) => Some(json!(trimmed)),
            }
        }
        other => Some(other.clone()),
    }
}

fn tool_row(name: &str, args: Option<&Value>, result: Option<&Value>, wire: &str) -> Payload {
    let mut data = json!({ "role": "tool", "text": name, "toolCallId": wire });
    if let Some(args) = args.and_then(tool_args_value) {
        data["args"] = args;
    }
    if let Some(result) = result {
        data["result"] = result.clone();
        data["patch"] = json!(true);
    }
    payload("message", data)
}

fn tool_patch(name: &str, args: Option<&Value>, wire: &str) -> Payload {
    let mut row = tool_row(name, args, None, wire);
    row.data["patch"] = json!(true);
    row
}

fn clipped(text: Option<String>, most: usize) -> Option<String> {
    let text = text?;
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if text.chars().count() <= most {
        return Some(text.to_owned());
    }
    let mut cut: String = text.chars().take(most).collect();
    cut.push('…');
    Some(cut)
}

#[derive(Clone, Copy)]
enum HelperKind {
    Agent,
    Task,
}

fn helper(
    phase: &str,
    id: &str,
    kind: HelperKind,
    state: &str,
    title: Option<String>,
    summary: Option<String>,
) -> Payload {
    let mut data = json!({
        "phase": phase,
        "id": id,
        "kind": match kind {
            HelperKind::Agent => "agent",
            HelperKind::Task => "task",
        },
        "state": state,
    });
    if let Some(title) = clipped(title, 200) {
        data["title"] = json!(title);
    }
    if let Some(summary) = clipped(summary, 4000) {
        data["summary"] = json!(summary);
    }
    payload("helper", data)
}

fn todo_status(status: TodoStatus) -> &'static str {
    match status {
        TodoStatus::Pending | TodoStatus::Waiting => "pending",
        TodoStatus::Running => "in_progress",
        TodoStatus::Completed => "completed",
        TodoStatus::Failed => "failed",
    }
}

pub(crate) fn usage_payload(usage: &misty_agents::engine::usage::TokenUsage) -> Value {
    let mut data = json!({
        "input_tokens": usage.input_uncached,
        "cache_read_input_tokens": usage.input_cached,
        "cache_creation_input_tokens": usage.cache_write,
        "output_tokens": usage.output,
        "reasoning_output_tokens": usage.reasoning,
        "thread_total": usage.thread_total,
    });
    if let Some(window) = usage.context_window {
        data["model_context_window"] = json!(window);
    }
    if let Some(cost) = usage.cost_usd {
        data["cost_usd"] = json!(cost);
    }
    data
}

pub(crate) fn items_payload(output: &EngineOutput) -> Option<Payload> {
    if let EngineOutput::SessionUpdated(session) = output {
        if session.model.is_none() && session.effort.is_none() {
            return None;
        }
        return Some(payload(
            "items",
            json!({
                "type": "session_updated",
                "data": { "model": session.model, "effort": session.effort },
            }),
        ));
    }
    serde_json::to_value(output)
        .ok()
        .map(|data| payload("items", data))
}

impl Projector {
    pub(crate) fn project_with_items(&mut self, output: &EngineOutput) -> Vec<Payload> {
        let mut out: Vec<Payload> = items_payload(output).into_iter().collect();
        out.extend(self.project(output));
        out
    }

    pub(crate) fn expect_turn(&mut self, turn: &TurnId) {
        self.turns.insert(turn.clone());
    }

    pub(crate) fn project(&mut self, output: &EngineOutput) -> Vec<Payload> {
        match output {
            EngineOutput::SessionUpdated(record) => {
                let mut out = Vec::new();
                if let Some(session) = record.native_session_id.as_ref() {
                    if self.session.as_ref() != Some(session) {
                        self.session = Some(session.clone());
                        out.push(payload("session", json!(session)));
                    }
                }
                let model = (record.model.clone(), record.effort.clone());
                if (model.0.is_some() || model.1.is_some()) && model != self.model {
                    self.model = model.clone();
                    out.push(payload(
                        "served",
                        json!({ "model": model.0, "effort": model.1 }),
                    ));
                }
                out
            }
            EngineOutput::TurnUpdated(record) => {
                if self.turns.insert(record.turn_id.clone()) && !record.status.is_terminal() {
                    vec![payload("turn_resumed", Value::Null)]
                } else {
                    Vec::new()
                }
            }
            EngineOutput::ItemUpserted(item) => self.item(item),
            EngineOutput::ItemDelta(delta) => {
                let kind = match delta.field {
                    DeltaField::Text => "delta",
                    DeltaField::Reasoning => "thinking",
                    _ => return Vec::new(),
                };
                if self.inside.contains(&delta.item_id) {
                    return Vec::new();
                }
                *self.texts.entry(delta.item_id.clone()).or_default() += delta.chunk.len();
                vec![payload(kind, json!(delta.chunk))]
            }
            EngineOutput::UsageUpdated(usage) => vec![payload("usage", usage_payload(usage))],
            EngineOutput::BackgroundWork { pending } => {
                vec![payload("background_tasks", json!({ "pending": pending }))]
            }
            EngineOutput::Terminal(terminal) => match &terminal.outcome {
                TerminalOutcome::Completed => {
                    vec![payload("done", json!({ "usage": null, "warm": true }))]
                }
                TerminalOutcome::Failed { failure } => {
                    vec![payload("error", json!(failure.message))]
                }
                TerminalOutcome::Interrupted | TerminalOutcome::Cancelled => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    fn scoped(&self, item: &Item, inner: Vec<Payload>) -> Vec<Payload> {
        let Some(parent) = item.parent_id.as_ref().and_then(|id| self.natives.get(id)) else {
            return inner;
        };
        if inner.is_empty() {
            return inner;
        }
        let mut out = vec![payload("scope", json!({ "parent": parent }))];
        out.extend(inner);
        out.push(payload("scope", json!({ "parent": null })));
        out
    }

    fn item(&mut self, item: &Item) -> Vec<Payload> {
        if let Some(native) = item.native.as_ref() {
            self.natives.insert(item.id.clone(), native.id().to_owned());
        }
        let inner = match &item.body {
            // What a helper says and thinks stays with it, and isn't part of the answer.
            ItemBody::AssistantMessage { .. } | ItemBody::Reasoning { .. }
                if item.parent_id.is_some() =>
            {
                self.inside.insert(item.id.clone());
                Vec::new()
            }
            ItemBody::AssistantMessage { text, .. } | ItemBody::Reasoning { text, .. } => {
                let sent = self.texts.entry(item.id.clone()).or_default();
                if text.len() <= *sent || !text.is_char_boundary(*sent) {
                    Vec::new()
                } else {
                    let rest = text[*sent..].to_owned();
                    *sent = text.len();
                    let kind = if matches!(item.body, ItemBody::Reasoning { .. }) {
                        "thinking"
                    } else {
                        "delta"
                    };
                    vec![payload(kind, json!(rest))]
                }
            }
            ItemBody::Command { .. }
            | ItemBody::Tool { .. }
            | ItemBody::FileChange { .. }
            | ItemBody::Search { .. }
            | ItemBody::FileRead { .. } => self.tool(item),
            ItemBody::TodoList { steps, explanation } => {
                let items: Vec<Value> = steps
                    .iter()
                    .map(|step| {
                        json!({
                            "id": step.id,
                            "content": step.text,
                            "status": todo_status(step.status),
                        })
                    })
                    .collect();
                let mut data = json!({ "items": items, "replace": true });
                if let Some(explanation) = explanation
                    .as_deref()
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                {
                    data["explanation"] = json!(explanation);
                }
                vec![payload("todos", data)]
            }
            ItemBody::Subagent {
                subagent_id,
                result,
                ..
            } => self.subagent(item, subagent_id, result.clone()),
            ItemBody::InputRequest {
                request_id,
                questions,
                ..
            } => {
                if !item.status.is_terminal() {
                    if self.asked.insert(item.id.clone()) {
                        let questions: Vec<Value> = questions
                            .iter()
                            .map(|question| {
                                json!({
                                    "question": question.question,
                                    "header": question.header,
                                    "multiSelect": question.multiple,
                                    "options": question.options.iter().map(|option| json!({
                                        "label": option.label,
                                        "description": option.description,
                                    })).collect::<Vec<_>>(),
                                })
                            })
                            .collect();
                        vec![payload(
                            "question",
                            json!({
                                "requestId": request_id,
                                "toolUseId": item.native.as_ref().map(|native| native.id()),
                                "input": { "questions": questions },
                                "goesOn": item.status != ItemStatus::Waiting,
                            }),
                        )]
                    } else {
                        Vec::new()
                    }
                } else if self.asked.remove(&item.id) {
                    vec![payload(
                        "question_settled",
                        json!({ "requestId": request_id }),
                    )]
                } else {
                    Vec::new()
                }
            }
            ItemBody::ApprovalRequest { .. } => {
                if !item.status.is_terminal() && self.asked.insert(item.id.clone()) {
                    vec![payload("waiting", Value::Null)]
                } else {
                    Vec::new()
                }
            }
            ItemBody::Compaction {
                after_tokens: Some(after),
                ..
            } if item.status.is_terminal() => vec![payload(
                "usage",
                json!({ "input_tokens": after, "total_tokens": after, "context_only": true }),
            )],
            ItemBody::Notice { message, .. } => vec![payload("warn", json!(message))],
            ItemBody::Error {
                failure,
                retry: Some(retry),
            } => vec![payload(
                "retry",
                json!({
                    "attempt": retry.attempt,
                    "max": retry.max_attempts.unwrap_or(0),
                    "message": failure.message,
                }),
            )],
            _ => Vec::new(),
        };
        self.scoped(item, inner)
    }

    fn tool(&mut self, item: &Item) -> Vec<Payload> {
        let name = tool_name(item);
        let wire = item
            .native
            .as_ref()
            .map(|native| native.id().to_owned())
            .unwrap_or_else(|| item.id.0.clone());
        if matches!(name.as_str(), "Agent" | "Task") {
            self.agent_rows.insert(wire.clone());
        }
        let args = tool_args(item);
        let seen = self.tools.entry(item.id.clone()).or_default();
        if seen.closed {
            return Vec::new();
        }
        let mut out = Vec::new();
        let given = (!args.is_null() && args.as_object().is_none_or(|fields| !fields.is_empty()))
            .then_some(&args);
        match seen.args.as_ref() {
            None => {
                out.push(tool_row(&name, given, None, &wire));
                seen.args = Some(args.clone());
            }
            Some(before) if *before != args && given.is_some() => {
                out.push(tool_patch(&name, given, &wire));
                seen.args = Some(args.clone());
            }
            _ => {}
        }
        if item.status.is_terminal() {
            seen.closed = true;
            let text = output_text(item);
            let denied = (item.status == ItemStatus::Failed)
                .then(|| super::claude::denial(&text))
                .flatten();
            match denied {
                Some(path) => out.push(payload(
                    "permission_denied",
                    json!({
                        "tool": name,
                        "path": path.or_else(|| args["file_path"].as_str().map(str::to_owned)),
                        "message": text.chars().take(500).collect::<String>(),
                        "toolUseId": wire,
                    }),
                )),
                None => {
                    let result = tool_result(item);
                    let mut row = tool_row(&name, None, Some(&result), &wire);
                    if let ItemBody::Tool { pictures, .. } = &item.body {
                        if !pictures.is_empty() {
                            row.data["pictures"] = json!(pictures);
                        }
                    }
                    out.push(row);
                }
            }
        }
        out
    }

    fn subagent(&mut self, item: &Item, native: &str, result: Option<String>) -> Vec<Payload> {
        let kind = if self.agent_rows.contains(native) {
            HelperKind::Agent
        } else {
            HelperKind::Task
        };
        let started = self.helpers.get(&item.id).copied();
        let mut out = Vec::new();
        if started.is_none() {
            out.push(helper(
                "started",
                native,
                kind,
                "working",
                item.title.clone(),
                None,
            ));
            self.helpers.insert(item.id.clone(), false);
        }
        if item.status.is_terminal() && self.helpers.get(&item.id) == Some(&false) {
            let state = match item.status {
                ItemStatus::Failed => "failed",
                ItemStatus::Cancelled | ItemStatus::Interrupted => "stopped",
                _ => "done",
            };
            out.push(helper("ended", native, kind, state, None, result));
            self.helpers.insert(item.id.clone(), true);
        } else if started.is_some() && !item.status.is_terminal() {
            if let ItemBody::Subagent {
                progress: Some(progress),
                ..
            } = &item.body
            {
                out.push(helper(
                    "updated",
                    native,
                    kind,
                    "working",
                    Some(progress.clone()),
                    None,
                ));
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "item_projection_tests.rs"]
mod tests;
