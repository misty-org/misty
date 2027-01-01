use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::engine::approval_action::ApprovalAction;
use crate::engine::approvals::{
    declined_message, once_only_options, only_once, ApprovalDecision, AskContext, Grant, Grants,
    RequestKind,
};
use crate::engine::engine::EngineKind;
use crate::engine::gate::{GateAsk, GateVerdict};
use crate::engine::harness::{PlanDecision, RequestAnswer, TurnInput};
use crate::engine::ids::{ItemId, NativeRef, RequestId, ThreadId, TurnId};
use crate::engine::item_store::ItemStore;
use crate::engine::items::{
    Attachment, FileChangeDetail, FileChangeKind, InputIntent, ItemBody, ItemStatus, NoticeLevel,
    PlanReviewState, Question, QuestionOption, SearchKind, TodoStatus, TodoStep,
};
use crate::engine::outlived::Outlived;
use crate::engine::output::{
    DeltaField, Disposition, EngineOutput, Failure, FailureClass, McpReport, McpServerStatus,
    Retry, SessionRecord, StartupPhase, SteerStatus, TerminalOutcome, TurnStatus,
};
use crate::engine::turn_book::{write_answer, OpenTurn, Stop, TurnBook};
use crate::engine::usage::{
    LimitWindow, TokenUsage, KIND_MONTHLY, KIND_OTHER, KIND_SESSION, KIND_WEEKLY,
};

use super::failures::{
    failure_of, fuller, merge_limits, overload_wait_ms, retry_count, MOST_OVERLOAD_TRIES,
    OVERLOADED,
};
use super::protocol as wire;
use super::words;
use crate::engine::pictures;
use crate::engine::providers::acp::rpc::id_key;

#[path = "agents.rs"]
mod agents;

use agents::Agents;

pub const STOPPED_BEFORE_ANSWER: &str = "Codex stopped before it answered.";
pub const UNSUPPORTED_REQUEST: i64 = -32601;
pub const EXECUTE_PLAN_PROMPT: &str = "The plan has been reviewed and approved. Leave plan mode and implement it exactly as approved: do not rewrite the plan, start executing now.";

#[derive(Debug, PartialEq)]
pub enum Effect {
    Out(EngineOutput),
    Reply {
        id: Value,
        result: Value,
    },
    ReplyError {
        id: Value,
        message: String,
    },
    Gate {
        native: String,
        ask: GateAsk,
        /// The person gave a lasting yes to this, so only the guard looks at it.
        granted: bool,
    },
    /// The person answered about a step the guard holds: what Codex hears instead, or nothing for a yes.
    Step {
        step: String,
        no: Option<String>,
        stop: bool,
    },
    Granted(Grant),
    Steer {
        text: String,
    },
    PlanTurn {
        text: String,
        plan: bool,
    },
    /// Go on with the same turn after a wait, because Codex was overloaded.
    Again {
        turn: TurnId,
        attempt: u32,
        after_ms: i64,
    },
    /// Ask Codex which of these commands it still runs.
    CheckCommands {
        items: Vec<ItemId>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    Command,
    FileChange,
    Permissions,
    Elicitation,
    /// A step the guard holds. Its hook waits for the answer, and not a request of Codex.
    Step,
}

#[derive(Clone, Debug)]
struct Asking {
    id: Value,
    asked: Asked,
    kind: RequestKind,
    params: Value,
    rule: Option<String>,
    target: Option<ItemId>,
    action: ApprovalAction,
    prompt: String,
    reason: Option<String>,
    /// Why the guard holds it. It may be allowed this once.
    wall: Option<String>,
}

/// What the guard has seen of Codex's steps.
#[derive(Default)]
struct Watched {
    /// Codex was told to show every step first.
    on: bool,
    told: bool,
    seen: HashSet<String>,
    /// Steps the guard held and the person allowed.
    allowed: HashSet<String>,
}

#[derive(Clone, Debug)]
enum Pending {
    Approval {
        native: String,
        asking: Asking,
        item: ItemId,
    },
    Question {
        native: String,
        id: Value,
        ids: HashMap<String, String>,
        item: ItemId,
    },
    Plan {
        item: ItemId,
        turn: TurnId,
    },
    /// Codex asked and went on. The answer reaches it as a message.
    Open {
        item: ItemId,
        questions: Vec<Question>,
    },
}

impl Pending {
    fn item(&self) -> &ItemId {
        match self {
            Self::Approval { item, .. }
            | Self::Question { item, .. }
            | Self::Plan { item, .. }
            | Self::Open { item, .. } => item,
        }
    }

    fn is_named(&self, name: &str) -> bool {
        matches!(self, Self::Approval { native, .. } | Self::Question { native, .. } if native == name)
    }
}

struct Steer {
    client: String,
    text: String,
    item: ItemId,
}

#[derive(Default)]
pub struct Own {
    failure: Option<Failure>,
    usage: Option<TokenUsage>,
    held: Option<RequestId>,
    resume: bool,
    /// How often Codex tried again in a row.
    tries: u32,
    /// Final answers still being written, and those a retry cut off.
    finals: HashSet<String>,
    cut_off: HashSet<String>,
    /// A turn that began with a prompt can be asked again when Codex is overloaded.
    prompted: bool,
    overloads: u32,
    waits: Option<u32>,
    /// Codex hasn't said yet that it has the prompt.
    prompt_pending: bool,
    heard: HashSet<String>,
    steers: Vec<Steer>,
    delivered: HashSet<String>,
    used_before: Option<wire::TokenUsageBreakdown>,
}

type Turn = OpenTurn<Own>;

pub struct State {
    pub book: TurnBook<Own>,
    native_thread: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    pending: HashMap<RequestId, Pending>,
    asking: HashMap<String, Asking>,
    grants: Grants,
    watched: Watched,
    agents: Agents,
    outlived: Outlived,
    told_background: u32,
    /// Open commands with the process Codex runs them in.
    commands: Vec<(ItemId, Option<String>)>,
    check_commands: Vec<ItemId>,
    again: Option<Effect>,
    /// The last turn that ended, by Codex's name for it.
    ended: Option<String>,
    mcp: Vec<McpServerStatus>,
    warned: HashSet<String>,
    used: Option<wire::TokenUsageBreakdown>,
    pictures: Option<PathBuf>,
    goal: Option<wire::ThreadGoal>,
    plan_mode: bool,
    plan_approved: bool,
    plan_turns: HashMap<RequestId, ItemStore>,
    limits: Option<wire::RateLimitSnapshot>,
}

fn parse<T: DeserializeOwned>(value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}

pub fn request_kind_of(method: &str) -> Option<RequestKind> {
    match method {
        wire::server_request::ITEM_COMMAND_EXECUTION_REQUEST_APPROVAL => Some(RequestKind::Command),
        wire::server_request::ITEM_FILE_CHANGE_REQUEST_APPROVAL => Some(RequestKind::FileChange),
        wire::server_request::ITEM_PERMISSIONS_REQUEST_APPROVAL => Some(RequestKind::Permission),
        wire::server_request::MCP_SERVER_ELICITATION_REQUEST => Some(RequestKind::McpElicitation),
        _ => None,
    }
}

fn change_kind(kind: &wire::PatchChangeKind) -> (FileChangeKind, Option<String>) {
    match kind {
        wire::PatchChangeKind::Add => (FileChangeKind::Add, None),
        wire::PatchChangeKind::Delete => (FileChangeKind::Delete, None),
        wire::PatchChangeKind::Update { move_path } => match move_path {
            Some(to) => (FileChangeKind::Move, Some(to.clone())),
            None => (FileChangeKind::Update, None),
        },
        wire::PatchChangeKind::Unknown => (FileChangeKind::Unknown, None),
    }
}

fn diff_counts(diff: &str) -> (u32, u32) {
    let mut added = 0;
    let mut removed = 0;
    for line in diff.lines() {
        if line.starts_with("+++") || line.starts_with("---") {
            continue;
        }
        if line.starts_with('+') {
            added += 1;
        } else if line.starts_with('-') {
            removed += 1;
        }
    }
    (added, removed)
}

fn file_change_body(changes: &[wire::FileUpdateChange]) -> ItemBody {
    let mut additions = 0;
    let mut deletions = 0;
    let details: Vec<FileChangeDetail> = changes
        .iter()
        .map(|change| {
            let (kind, move_to) = change_kind(&change.kind);
            let lines = change.diff.lines().count() as u32;
            let (added, removed) = match kind {
                FileChangeKind::Add => (lines, 0),
                FileChangeKind::Delete => (0, lines),
                _ => diff_counts(&change.diff),
            };
            additions += added;
            deletions += removed;
            FileChangeDetail {
                path: change.path.clone(),
                kind,
                move_to,
                diff: match kind {
                    FileChangeKind::Add | FileChangeKind::Delete => words::whole_file_patch(
                        &change.path,
                        &change.diff,
                        kind == FileChangeKind::Add,
                    ),
                    _ => Some(change.diff.clone()).filter(|diff| !diff.is_empty()),
                },
            }
        })
        .collect();
    let diff = details
        .iter()
        .filter_map(|change| {
            let diff = change.diff.as_deref()?;
            Some(words::in_whole_patch(
                &change.path,
                change.move_to.as_deref(),
                diff,
            ))
        })
        .collect::<Vec<_>>()
        .join("\n");
    ItemBody::FileChange {
        path: changes
            .first()
            .map(|change| change.path.clone())
            .unwrap_or_default(),
        changes: details,
        additions: Some(additions),
        deletions: Some(deletions),
        diff: Some(diff).filter(|diff| !diff.is_empty()),
    }
}

/// What a command only looked at, in plain words, from how Codex itself reads it
/// ("Read cart.ts"). None when any part of the command does something else.
fn looked_at(actions: &[wire::CommandAction]) -> Option<String> {
    let last = |path: &str| {
        path.rsplit(['/', '\\'])
            .find(|part| !part.is_empty() && *part != ".")
            .map(str::to_owned)
    };
    let mut words: Vec<String> = Vec::new();
    for action in actions {
        let said = match action {
            wire::CommandAction::Read { name, .. } => format!("Read {name}"),
            wire::CommandAction::ListFiles { path, .. } => match path.as_deref().and_then(last) {
                Some(folder) => format!("Listed {folder}"),
                None => "Listed files".to_owned(),
            },
            wire::CommandAction::Search { query, path, .. } => {
                let query = query.as_deref().filter(|query| !query.trim().is_empty())?;
                match path.as_deref().and_then(last) {
                    Some(place) => format!("Searched {query} in {place}"),
                    None => format!("Searched {query}"),
                }
            }
            wire::CommandAction::Unknown { .. } | wire::CommandAction::Unrecognized => return None,
        };
        if !words.contains(&said) {
            words.push(said);
        }
    }
    let more = words.len().saturating_sub(2);
    words.truncate(2);
    match (words.is_empty(), more) {
        (true, _) => None,
        (false, 0) => Some(words.join(", ")),
        (false, more) => Some(format!("{} and {more} more", words.join(", "))),
    }
}

fn todo_status(status: wire::TurnPlanStepStatus) -> TodoStatus {
    match status {
        wire::TurnPlanStepStatus::Completed => TodoStatus::Completed,
        wire::TurnPlanStepStatus::InProgress => TodoStatus::Running,
        _ => TodoStatus::Pending,
    }
}

fn count(value: i64) -> u64 {
    value.max(0) as u64
}

fn buckets(used: &wire::TokenUsageBreakdown) -> TokenUsage {
    let cached = count(used.cached_input_tokens);
    TokenUsage::from_buckets(
        count(used.input_tokens).saturating_sub(cached),
        cached,
        count(used.cache_write_input_tokens.unwrap_or(0)),
        count(used.output_tokens),
        count(used.reasoning_output_tokens),
    )
}

fn used_since(
    now: &wire::TokenUsageBreakdown,
    before: &wire::TokenUsageBreakdown,
) -> wire::TokenUsageBreakdown {
    let since = |now: i64, before: i64| now.saturating_sub(before).max(0);
    wire::TokenUsageBreakdown {
        cache_write_input_tokens: now
            .cache_write_input_tokens
            .map(|now| since(now, before.cache_write_input_tokens.unwrap_or(0))),
        cached_input_tokens: since(now.cached_input_tokens, before.cached_input_tokens),
        input_tokens: since(now.input_tokens, before.input_tokens),
        output_tokens: since(now.output_tokens, before.output_tokens),
        reasoning_output_tokens: since(now.reasoning_output_tokens, before.reasoning_output_tokens),
        total_tokens: since(now.total_tokens, before.total_tokens),
    }
}

fn usage_of(usage: &wire::ThreadTokenUsage) -> TokenUsage {
    let last = &usage.last;
    let mut tokens = buckets(last);
    tokens.context_used = Some(count(last.total_tokens));
    tokens.context_window = usage.model_context_window.map(count);
    let all = &usage.total;
    tokens.thread_total = Some(
        count(all.input_tokens)
            .saturating_add(count(all.cache_write_input_tokens.unwrap_or(0)))
            .saturating_add(count(all.output_tokens)),
    );
    tokens
}

fn window(id: &str, kind: &str, window: &wire::RateLimitWindow) -> LimitWindow {
    LimitWindow {
        id: id.to_owned(),
        kind: kind.to_owned(),
        label: None,
        used_percent: (window.used_percent as f64).clamp(0.0, 100.0),
        window_seconds: window.window_duration_mins.map(|mins| mins * 60),
        resets_at: window.resets_at,
        status: None,
    }
}

pub fn limit_windows(snapshot: &wire::RateLimitSnapshot) -> Vec<LimitWindow> {
    let kind_of = |window: &wire::RateLimitWindow, fallback: &'static str| match window
        .window_duration_mins
    {
        Some(mins) if mins <= 24 * 60 => KIND_SESSION,
        Some(mins) if mins <= 8 * 24 * 60 => KIND_WEEKLY,
        Some(mins) if mins <= 32 * 24 * 60 => KIND_MONTHLY,
        Some(_) => KIND_OTHER,
        None => fallback,
    };
    let prefix = snapshot.limit_id.as_deref().unwrap_or("codex");
    let mut out = Vec::new();
    if let Some(primary) = snapshot.primary.as_ref() {
        out.push(window(
            &format!("{prefix}/primary"),
            kind_of(primary, KIND_SESSION),
            primary,
        ));
    }
    if let Some(secondary) = snapshot.secondary.as_ref() {
        out.push(window(
            &format!("{prefix}/secondary"),
            kind_of(secondary, KIND_WEEKLY),
            secondary,
        ));
    }
    out
}

pub fn command_rule(params: &wire::CommandExecutionRequestApprovalParams) -> Option<String> {
    let amendment = params
        .proposed_execpolicy_amendment
        .as_ref()
        .filter(|words| !words.is_empty())
        .map(|words| words.join(" "));
    amendment
        .or_else(|| params.command.clone())
        .map(|command| command.trim().to_owned())
        .filter(|command| !command.is_empty())
        .map(|command| format!("Shell({command})"))
}

fn questions_of(
    params: &wire::ToolRequestUserInputParams,
) -> (Vec<Question>, HashMap<String, String>) {
    let mut ids = HashMap::new();
    let mut out = Vec::new();
    for (index, question) in params.questions.iter().enumerate() {
        let text = question.question.trim();
        if text.is_empty() {
            continue;
        }
        let header = Some(question.header.trim().to_owned())
            .filter(|header| !header.is_empty())
            .unwrap_or_else(|| format!("Q{}", index + 1));
        ids.insert(text.to_owned(), question.id.clone());
        out.push(Question {
            id: question.id.clone(),
            header: Some(header),
            question: text.to_owned(),
            options: question
                .options
                .iter()
                .flatten()
                .map(|option| QuestionOption {
                    id: None,
                    label: option.label.clone(),
                    description: Some(option.description.trim().to_owned())
                        .filter(|description| !description.is_empty()),
                    preview: None,
                })
                .collect(),
            multiple: false,
            free_text: question.is_other.unwrap_or(false),
        });
    }
    (out, ids)
}

fn answer_map(ids: &HashMap<String, String>, answers: &Value) -> Result<Value, &'static str> {
    if answers.is_null() {
        return Ok(json!({ "answers": {} }));
    }
    let mut out = serde_json::Map::new();
    let Some(answers) = answers.as_object() else {
        return Err("answers must be an object");
    };
    for (text, choice) in answers {
        let Some(id) = ids
            .get(text)
            .or_else(|| ids.values().find(|id| *id == text))
        else {
            return Err("Codex didn't ask that");
        };
        let labels: Vec<Value> = match choice {
            Value::String(label) => vec![json!(label)],
            Value::Array(labels) => labels.clone(),
            Value::Null => Vec::new(),
            _ => return Err("unsupported answer"),
        };
        out.insert(id.clone(), json!({ "answers": labels }));
    }
    Ok(json!({ "answers": out }))
}

fn approval_reply(asking: &Asking, decision: &ApprovalDecision) -> Value {
    match asking.asked {
        Asked::Command | Asked::FileChange => {
            let named = match decision {
                ApprovalDecision::AllowOnce => "accept",
                ApprovalDecision::AllowThread | ApprovalDecision::AllowAlways => "acceptForSession",
                ApprovalDecision::Deny | ApprovalDecision::DenyWithNote(_) => "decline",
                ApprovalDecision::Cancel => "cancel",
            };
            json!({ "decision": named })
        }
        Asked::Permissions => match decision {
            ApprovalDecision::AllowOnce => {
                json!({ "permissions": asking.params["permissions"], "scope": "turn" })
            }
            ApprovalDecision::AllowThread | ApprovalDecision::AllowAlways => {
                json!({ "permissions": asking.params["permissions"], "scope": "session" })
            }
            _ => json!({ "permissions": {}, "scope": "turn" }),
        },
        Asked::Step => Value::Null,
        Asked::Elicitation => match decision {
            ApprovalDecision::Cancel => json!({ "action": "cancel" }),
            decision if decision.allows() => json!({ "action": "accept", "content": {} }),
            _ => json!({ "action": "decline" }),
        },
    }
}

/// The key of a step the guard holds, which no request of Codex has.
fn step_key(step: &str) -> String {
    format!("guard:{step}")
}

fn gate_reply(asking: &Asking, verdict: &GateVerdict) -> Value {
    match verdict {
        GateVerdict::Allow => approval_reply(asking, &ApprovalDecision::AllowOnce),
        _ => approval_reply(asking, &ApprovalDecision::Deny),
    }
}

/// How a step that never said how it went is left when its turn or helper is over.
fn left_as(body: &ItemBody, ended: ItemStatus) -> ItemStatus {
    let unknown = matches!(
        body,
        ItemBody::Search { .. } | ItemBody::Tool { .. } | ItemBody::FileRead { .. }
    );
    if unknown && ended == ItemStatus::Completed {
        ItemStatus::Cancelled
    } else {
        ended
    }
}

/// What a step shows, and how it ends.
struct Shown {
    body: ItemBody,
    finish: ItemStatus,
    title: Option<String>,
}

/// The step an item becomes. None for text, helpers and what has no step. `keep` is where its pictures go and what
/// they are called.
fn shown(
    item: &Value,
    parsed: Option<wire::ThreadItem>,
    completed: bool,
    keep: Option<(&Path, &str)>,
) -> Option<Shown> {
    let mut finish = ItemStatus::Completed;
    let mut title = None;
    let body = match parsed {
        Some(wire::ThreadItem::UserMessage { .. })
        | Some(wire::ThreadItem::AgentMessage { .. })
        | Some(wire::ThreadItem::Reasoning { .. })
        | Some(wire::ThreadItem::Plan { .. })
        | Some(wire::ThreadItem::HookPrompt { .. })
        | Some(wire::ThreadItem::FunctionCallOutput { .. })
        | Some(wire::ThreadItem::Sleep { .. })
        | Some(wire::ThreadItem::CollabAgentToolCall { .. })
        | Some(wire::ThreadItem::SubAgentActivity { .. })
        | Some(wire::ThreadItem::EnteredReviewMode { .. })
        | Some(wire::ThreadItem::ExitedReviewMode { .. }) => return None,
        Some(wire::ThreadItem::CommandExecution {
            command,
            command_actions,
            cwd,
            aggregated_output,
            exit_code,
            status,
            ..
        }) => {
            match status {
                wire::CommandExecutionStatus::Failed => finish = ItemStatus::Failed,
                wire::CommandExecutionStatus::Declined => finish = ItemStatus::Cancelled,
                _ => {}
            }
            title = looked_at(&command_actions);
            ItemBody::Command {
                command,
                cwd: Some(cwd),
                output: aggregated_output,
                output_truncated: false,
                exit_code: exit_code.and_then(|code| i32::try_from(code).ok()),
                failed_output: exit_code.is_some_and(|code| code != 0),
            }
        }
        Some(wire::ThreadItem::FileChange {
            changes, status, ..
        }) => {
            match status {
                wire::PatchApplyStatus::Failed => finish = ItemStatus::Failed,
                wire::PatchApplyStatus::Declined => finish = ItemStatus::Cancelled,
                _ => {}
            }
            file_change_body(&changes)
        }
        Some(wire::ThreadItem::McpToolCall {
            server,
            tool,
            arguments,
            result,
            error,
            status,
            app_context,
            mcp_app_resource_uri,
            mcp_app_ui,
            ..
        }) => {
            let failed = status == wire::McpToolCallStatus::Failed || error.is_some();
            if failed {
                finish = ItemStatus::Failed;
            }
            let app = mcp_app_ui
                .map(|ui| ui.resource_uri)
                .or(mcp_app_resource_uri)
                .or_else(|| {
                    app_context?
                        .resource_uri
                        .filter(|uri| uri.starts_with("ui://"))
                });
            let pictures = match (keep, result.as_ref()) {
                (Some((folder, name)), Some(result)) => {
                    pictures::answered(Some(folder), name, &result.content)
                }
                _ => Vec::new(),
            };
            ItemBody::Tool {
                name: format!("mcp__{server}__{tool}"),
                server: Some(server),
                input: arguments,
                output: words::mcp_answer(result, error, failed, app),
                pictures,
            }
        }
        Some(wire::ThreadItem::DynamicToolCall {
            tool,
            namespace,
            arguments,
            content_items,
            success,
            ..
        }) => {
            let failed = success == Some(false);
            if failed {
                finish = ItemStatus::Failed;
            }
            let parts: Option<Vec<Value>> = content_items.map(|parts| {
                parts
                    .iter()
                    .filter_map(|part| serde_json::to_value(part).ok())
                    .collect()
            });
            ItemBody::Tool {
                name: tool,
                server: namespace,
                input: arguments,
                pictures: match (keep, parts.as_deref()) {
                    (Some((folder, name)), Some(parts)) => {
                        pictures::answered(Some(folder), name, parts)
                    }
                    _ => Vec::new(),
                },
                output: parts.map(|parts| words::dynamic_answer(&parts, failed)),
            }
        }
        Some(wire::ThreadItem::WebSearch { query, action, .. }) => ItemBody::Search {
            kind: SearchKind::Web,
            queries: words::searched(query, action),
            results: Vec::new(),
        },
        Some(wire::ThreadItem::ImageView { path, .. }) => {
            if !completed {
                return None;
            }
            match keep.and_then(|(folder, name)| pictures::viewed(folder, name, &path)) {
                Some(copy) => ItemBody::Tool {
                    name: "view_image".into(),
                    server: None,
                    input: json!({ "path": path }),
                    output: None,
                    pictures: vec![copy],
                },
                None => ItemBody::FileRead { path, range: None },
            }
        }
        Some(wire::ThreadItem::ImageGeneration {
            revised_prompt,
            saved_path,
            status,
            result,
            failure,
            transparent_background,
            ..
        }) => {
            if failure.is_some() || status.eq_ignore_ascii_case("failed") {
                finish = ItemStatus::Failed;
            }
            ItemBody::Tool {
                name: "image_generation".into(),
                server: None,
                input: json!({ "revisedPrompt": revised_prompt }),
                output: Some(json!({
                    "status": status,
                    "savedPath": saved_path,
                    "result": result,
                    "failure": failure,
                    "transparentBackground": transparent_background,
                })),
                pictures: saved_path.into_iter().collect(),
            }
        }
        Some(wire::ThreadItem::ContextCompaction { .. }) => ItemBody::Compaction {
            before_tokens: None,
            after_tokens: None,
            summary: None,
        },
        Some(wire::ThreadItem::Unknown) | None => ItemBody::Tool {
            name: item["type"].as_str()?.to_owned(),
            server: None,
            input: item.clone(),
            output: None,
            pictures: Vec::new(),
        },
    };
    Some(Shown {
        body,
        finish,
        title,
    })
}

fn replace_body(item: &mut crate::engine::items::Item, body: ItemBody) {
    let kept = match &item.body {
        ItemBody::Command {
            output,
            output_truncated,
            ..
        } => Some((output.clone(), *output_truncated)),
        _ => None,
    };
    item.body = body;
    if let (
        ItemBody::Command {
            output,
            output_truncated,
            ..
        },
        Some((before, truncated)),
    ) = (&mut item.body, kept)
    {
        if output.is_none() {
            *output = before;
            *output_truncated = truncated;
        }
    }
}

pub(crate) fn parse_goal_value(value: &Value, now_ms: i64) -> Option<wire::ThreadGoal> {
    let raw = match value.get("goal") {
        Some(Value::Null) => return None,
        Some(obj) if obj.is_object() => obj,
        _ if value.is_object()
            && (value.get("objective").is_some()
                || value.get("status").is_some()
                || value.get("goal").is_some_and(Value::is_string)) =>
        {
            value
        }
        _ => return None,
    };
    let mut goal: wire::ThreadGoal = serde_json::from_value(raw.clone()).ok()?;
    if goal.objective.trim().is_empty() && goal.status == wire::CodexGoalStatus::Unknown {
        return None;
    }
    if goal.updated_at <= 0 {
        goal.updated_at = now_ms / 1000;
    } else if goal.updated_at > 10_000_000_000 {
        goal.updated_at /= 1000;
    }
    Some(goal)
}

impl State {
    pub fn new(thread: ThreadId, native_thread: Option<String>, plan_mode: bool) -> Self {
        Self {
            book: TurnBook::new(thread),
            native_thread,
            model: None,
            effort: None,
            pending: HashMap::new(),
            asking: HashMap::new(),
            grants: Grants::default(),
            watched: Watched::default(),
            agents: Agents::default(),
            outlived: Outlived::default(),
            told_background: 0,
            commands: Vec::new(),
            check_commands: Vec::new(),
            again: None,
            ended: None,
            mcp: Vec::new(),
            warned: HashSet::new(),
            used: None,
            pictures: None,
            goal: None,
            plan_mode,
            plan_approved: false,
            plan_turns: HashMap::new(),
            limits: None,
        }
    }

    pub fn goal(&self) -> Option<wire::ThreadGoal> {
        self.goal.clone()
    }

    pub fn set_goal(&mut self, goal: Option<wire::ThreadGoal>) {
        self.goal = goal;
    }

    pub fn native_thread(&self) -> Option<&str> {
        self.native_thread.as_deref()
    }

    pub fn set_native_thread(&mut self, thread: Option<String>) {
        self.native_thread = thread;
    }

    pub fn set_plan_mode(&mut self, plan: bool) {
        self.plan_mode = plan;
    }

    pub fn set_plan_approved(&mut self, approved: bool) {
        self.plan_approved = approved;
    }

    /// Where pictures of steps go. Without it none are kept.
    pub fn set_pictures(&mut self, folder: Option<PathBuf>) {
        self.pictures = folder;
    }

    pub fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }

    pub fn effort(&self) -> Option<&str> {
        self.effort.as_deref()
    }

    pub fn native_turn(&self) -> Option<&str> {
        let turn = self.book.turn.as_ref()?;
        if turn.own.held.is_some() {
            return None;
        }
        turn.record.native.turn_id.as_deref()
    }

    pub fn take_resume(&mut self) -> bool {
        match self.book.turn.as_mut() {
            Some(turn) if turn.own.resume => {
                turn.own.resume = false;
                true
            }
            _ => false,
        }
    }

    /// Whether the turn is open while Codex runs none: a plan waits, or Codex was overloaded.
    pub fn between(&self) -> bool {
        self.book
            .turn
            .as_ref()
            .is_some_and(|turn| turn.own.held.is_some() || turn.own.waits.is_some())
    }

    /// Whether to ask Codex again now, and in which mode. None when the turn is over, stopped or already going on.
    pub fn take_again(&mut self, id: &TurnId, attempt: u32) -> Option<bool> {
        let turn = self
            .book
            .turn
            .as_mut()
            .filter(|turn| turn.record.turn_id == *id && turn.stop.is_none())?;
        turn.own.waits.take_if(|waits| *waits == attempt)?;
        Some(self.plan_mode)
    }

    pub fn end_held(&mut self, now: i64) -> Vec<EngineOutput> {
        let Some(mut turn) = self
            .book
            .turn
            .take_if(|turn| turn.own.held.is_some() || turn.own.waits.is_some())
        else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(request) = turn.own.held.take() {
            if let Some(pending) = self.pending.remove(&request) {
                out.extend(
                    turn.store
                        .complete(pending.item(), ItemStatus::Cancelled, now),
                );
            }
        }
        let outcome = turn.stopped().unwrap_or(TerminalOutcome::Interrupted);
        let usage = turn.own.usage;
        out.extend(self.finish(turn, outcome, Disposition::Reusable, usage, now));
        out
    }

    pub fn grants(&self) -> &Grants {
        &self.grants
    }

    fn session_record(&self) -> EngineOutput {
        EngineOutput::SessionUpdated(SessionRecord {
            thread_id: self.book.thread.clone(),
            native_session_id: self.native_thread.clone(),
            model: self.model.clone(),
            effort: self.effort.clone(),
            phase: StartupPhase::Ready,
            runtime: None,
            interaction: None,
            mcp: (!self.mcp.is_empty()).then(|| McpReport {
                servers: self.mcp.clone(),
                tools: Vec::new(),
            }),
        })
    }

    pub fn opened(
        &mut self,
        thread: &str,
        model: Option<String>,
        effort: Option<String>,
    ) -> Vec<EngineOutput> {
        if self.native_thread.as_deref() != Some(thread) {
            self.used = None;
        }
        self.native_thread = Some(thread.to_owned());
        if model.is_some() {
            self.model = model;
        }
        if effort.is_some() {
            self.effort = effort;
        }
        vec![self.session_record()]
    }

    fn own(&self) -> Own {
        Own {
            used_before: self.used.clone(),
            ..Own::default()
        }
    }

    pub fn begin_turn(&mut self, input: &TurnInput, now: i64) -> Vec<EngineOutput> {
        // Codex runs a command such as `/compact` without a prompt.
        let prompted =
            super::args::native_call(&input.text, "", !input.attachments.is_empty()).is_none();
        let own = Own {
            prompted,
            prompt_pending: prompted,
            ..self.own()
        };
        self.book.begin(input, None, own, now)
    }

    pub fn continue_turn(&mut self, text: &str, now: i64) -> Vec<EngineOutput> {
        if self.book.turn.is_some() {
            return Vec::new();
        }
        let own = Own {
            prompted: true,
            ..self.own()
        };
        let Some(turn) = self.book.go_on(own, now) else {
            return Vec::new();
        };
        let mut out = vec![turn.told()];
        let sender = turn.record.sender.clone();
        out.extend(
            turn.message(text, &[], InputIntent::QueuedTurn, sender, None, now)
                .1,
        );
        out
    }

    pub fn turn_started(&mut self, native_turn: &str) -> Option<EngineOutput> {
        let turn = self.book.turn.as_mut()?;
        if turn.record.native.turn_id.as_deref() == Some(native_turn) {
            return None;
        }
        turn.record.native.turn_id = Some(native_turn.to_owned());
        turn.own.waits = None;
        Some(turn.told())
    }

    /// Codex took a message for the open turn. It says later when the agent has it.
    pub fn steered(
        &mut self,
        text: &str,
        attachments: &[Attachment],
        sender: &str,
        client: &str,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        let sender = Some(sender.to_owned());
        let (id, mut out) = turn.message(text, attachments, InputIntent::Steer, sender, None, now);
        let status = if turn.own.delivered.remove(client) {
            SteerStatus::Completed
        } else {
            turn.own.steers.push(Steer {
                client: client.to_owned(),
                text: text.to_owned(),
                item: id.clone(),
            });
            SteerStatus::Pending
        };
        out.push(EngineOutput::SteerUpdated {
            message_item: id,
            status,
        });
        out
    }

    fn is_child(&self, thread: Option<&str>) -> bool {
        match (thread, self.native_thread.as_deref()) {
            (Some(thread), Some(main)) => thread != main,
            _ => false,
        }
    }

    pub fn on_message(&mut self, value: &Value, now: i64) -> Vec<Effect> {
        let Some(method) = value["method"].as_str() else {
            return Vec::new();
        };
        let params = value.get("params").cloned().unwrap_or(Value::Null);
        match value.get("id").filter(|id| !id.is_null()) {
            Some(id) => self.on_request(id, method, &params, now),
            None => {
                let mut effects: Vec<Effect> = self
                    .on_notification(method, &params, now)
                    .into_iter()
                    .map(Effect::Out)
                    .collect();
                effects.extend(self.again.take());
                if !self.check_commands.is_empty() {
                    effects.push(Effect::CheckCommands {
                        items: std::mem::take(&mut self.check_commands),
                    });
                }
                effects
            }
        }
    }

    fn on_notification(&mut self, method: &str, params: &Value, now: i64) -> Vec<EngineOutput> {
        use wire::notification as n;
        let thread = params["threadId"].as_str();
        if method == n::THREAD_STARTED {
            self.announce(params);
            return Vec::new();
        }
        if method == n::ACCOUNT_RATE_LIMITS_UPDATED {
            let Some(update) = parse::<wire::AccountRateLimitsUpdatedNotification>(params) else {
                return Vec::new();
            };
            let own = merge_limits(&mut self.limits, &update.rate_limits);
            let windows = limit_windows(match self.limits.as_ref() {
                Some(limits) if own => limits,
                _ => &update.rate_limits,
            });
            return if windows.is_empty() {
                Vec::new()
            } else {
                vec![EngineOutput::LimitsUpdated(windows)]
            };
        }
        if self.is_child(thread) {
            return self.on_child(method, params, thread.unwrap_or(""), now);
        }
        if method == n::ITEM_COMMAND_EXECUTION_OUTPUT_DELTA {
            if let Some(out) = self.late_output(params) {
                return out;
            }
        }
        if let Some(out) = self.stream(method, params, None, now) {
            return out;
        }
        match method {
            n::TURN_STARTED => {
                let Some(native) = params["turn"]["id"].as_str() else {
                    return Vec::new();
                };
                self.go_on(Some(native), now)
            }
            n::ITEM_STARTED | n::ITEM_COMPLETED => {
                let item = &params["item"];
                let completed = method == n::ITEM_COMPLETED;
                let mut out = self.step_done(item, completed, now);
                if let Some(late) = self.late_item(item, completed, now) {
                    out.extend(late);
                    return out;
                }
                if self.book.turn.is_none() {
                    out.extend(self.go_on(params["turnId"].as_str(), now));
                }
                out.extend(self.on_item(item, completed, None, now));
                out
            }
            n::TURN_PLAN_UPDATED => self.on_plan_update(params, now),
            n::THREAD_GOAL_UPDATED => {
                if let Some(goal) = parse_goal_value(params, now) {
                    self.goal = Some(goal);
                } else if params.get("goal").is_some_and(Value::is_null) {
                    self.goal = None;
                }
                Vec::new()
            }
            n::THREAD_GOAL_CLEARED => {
                self.goal = None;
                Vec::new()
            }
            n::THREAD_TOKEN_USAGE_UPDATED => {
                let Some(update) = parse::<wire::ThreadTokenUsageUpdatedNotification>(params)
                else {
                    return Vec::new();
                };
                let usage = usage_of(&update.token_usage);
                let all = update.token_usage.total;
                if let Some(turn) = self.book.turn.as_mut() {
                    let before = turn
                        .own
                        .used_before
                        .get_or_insert_with(|| used_since(&all, &update.token_usage.last));
                    let of_turn = buckets(&used_since(&all, before));
                    turn.own.usage = Some(TokenUsage {
                        context_used: usage.context_used,
                        context_window: usage.context_window,
                        thread_total: usage.thread_total,
                        ..of_turn
                    });
                }
                self.used = Some(all);
                if let Some(goal) = self.goal.as_mut() {
                    if goal.status == wire::CodexGoalStatus::Active {
                        if let Some(total) = usage.thread_total {
                            goal.tokens_used = goal.tokens_used.max(total);
                            goal.updated_at = (now / 1000).max(goal.updated_at);
                        }
                    }
                }
                vec![EngineOutput::UsageUpdated(usage)]
            }
            n::MODEL_REROUTED => {
                let Some(to) = params["toModel"]
                    .as_str()
                    .filter(|to| !to.trim().is_empty())
                else {
                    return Vec::new();
                };
                self.model = Some(to.to_owned());
                vec![self.session_record()]
            }
            n::THREAD_COMPACTED => self.compaction(None, now),
            n::ERROR => self.on_error(params, now),
            n::WARNING => words::warning(params)
                .map(|warning| self.book.warn(warning, now))
                .unwrap_or_default(),
            // Codex repeats these each time it starts.
            n::CONFIG_WARNING | n::DEPRECATION_NOTICE => words::warning(params)
                .filter(|warning| self.warned.insert(warning.clone()))
                .map(|warning| self.book.warn(warning, now))
                .unwrap_or_default(),
            n::HOOK_COMPLETED if !params["turnId"].is_null() => {
                let mut out = Vec::new();
                for said in words::hook_words(&params["run"]) {
                    out.extend(self.book.notice(NoticeLevel::Warning, &said, now));
                }
                out
            }
            n::MCP_SERVER_STARTUP_STATUS_UPDATED => {
                self.on_mcp_status(params).into_iter().collect()
            }
            n::SERVER_REQUEST_RESOLVED => {
                let native = id_key(&params["requestId"]);
                self.asking.remove(&native);
                self.cancel_native(&native, now)
            }
            n::TURN_COMPLETED => self.on_turn_completed(params, now),
            _ => Vec::new(),
        }
    }

    fn on_mcp_status(&mut self, params: &Value) -> Option<EngineOutput> {
        let name = params["name"].as_str().filter(|name| !name.is_empty())?;
        let status = match params["status"].as_str()? {
            "ready" => "connected",
            "starting" => "pending",
            _ if params["failureReason"].as_str() == Some("reauthenticationRequired") => {
                "needs-auth"
            }
            other => other,
        };
        let told = McpServerStatus {
            name: name.to_owned(),
            status: Some(status.to_owned()),
        };
        match self.mcp.iter_mut().find(|server| server.name == name) {
            Some(server) if *server == told => return None,
            Some(server) => *server = told,
            None => self.mcp.push(told),
        }
        Some(self.session_record())
    }

    /// Keeps the limits Codex was asked for, unless it told them by itself in the meantime.
    pub fn limits_read(&mut self, answer: &Value) {
        if self.limits.is_none() {
            let own = &answer["rateLimitsByLimitId"]["codex"];
            let told = if own.is_object() {
                own
            } else {
                &answer["rateLimits"]
            };
            self.limits = parse(told);
        }
    }

    /// Codex works on this turn of its own. One it started by itself, such as for a goal, goes on in the chat's last
    /// one. News of the turn that just ended opens nothing.
    fn go_on(&mut self, native: Option<&str>, now: i64) -> Vec<EngineOutput> {
        let mut out = Vec::new();
        if self.book.turn.is_none() {
            if native.is_some() && native == self.ended.as_deref() {
                return out;
            }
            let own = self.own();
            out.extend(self.book.go_on(own, now).map(|turn| turn.told()));
        }
        out.extend(native.and_then(|native| self.turn_started(native)));
        out
    }

    /// Text and output as they are written, in the chat's thread or a helper's.
    fn stream(
        &mut self,
        method: &str,
        params: &Value,
        parent: Option<&ItemId>,
        now: i64,
    ) -> Option<Vec<EngineOutput>> {
        use wire::notification as n;
        let item = params["itemId"].as_str().unwrap_or("");
        let part =
            |mark: &str, index: &Value| format!("{item}:{mark}{}", index.as_u64().unwrap_or(0));
        let said = || ItemBody::AssistantMessage {
            text: String::new(),
            streaming: true,
        };
        let thought = || ItemBody::Reasoning {
            text: String::new(),
            streaming: true,
        };
        let (body, field, native) = match method {
            n::ITEM_AGENT_MESSAGE_DELTA => (said(), DeltaField::Text, item.to_owned()),
            n::ITEM_REASONING_SUMMARY_TEXT_DELTA => (
                thought(),
                DeltaField::Reasoning,
                part("s", &params["summaryIndex"]),
            ),
            n::ITEM_REASONING_TEXT_DELTA => (
                thought(),
                DeltaField::Reasoning,
                part("c", &params["contentIndex"]),
            ),
            n::ITEM_PLAN_DELTA if self.plan_mode && parent.is_none() => (
                ItemBody::ProposedPlan {
                    plan_id: self.plan_id(),
                    markdown: String::new(),
                    streaming: true,
                    review: PlanReviewState::Draft,
                },
                DeltaField::PlanMarkdown,
                item.to_owned(),
            ),
            n::ITEM_PLAN_DELTA => (said(), DeltaField::Text, item.to_owned()),
            n::ITEM_COMMAND_EXECUTION_OUTPUT_DELTA => (
                ItemBody::Command {
                    command: String::new(),
                    cwd: None,
                    output: None,
                    output_truncated: false,
                    exit_code: None,
                    failed_output: false,
                },
                DeltaField::Output,
                item.to_owned(),
            ),
            _ => return None,
        };
        let mut out = Vec::new();
        let chunk = params["delta"].as_str().unwrap_or("");
        if item.is_empty() || chunk.is_empty() || self.book.turn.is_none() {
            return Some(out);
        }
        if parent.is_none() && field != DeltaField::Output {
            out.extend(self.end_retry(now));
        }
        let turn = self.book.turn.as_mut()?;
        if parent.is_none() {
            turn.own.prompt_pending = false;
        }
        let (id, upsert) =
            turn.store
                .begin(body, Some(NativeRef::Strong(native)), parent.cloned(), now);
        let next_part = upsert.is_some() && field == DeltaField::Reasoning;
        out.extend(upsert);
        out.extend(turn.store.delta(&id, field, chunk, now));
        if next_part {
            out.extend(self.end_reasoning(item, Some(&id), now));
        }
        Some(out)
    }

    fn plan_id(&self) -> String {
        format!(
            "codex/{}/plan",
            self.native_thread
                .as_deref()
                .unwrap_or(self.book.thread.as_str())
        )
    }

    fn on_plan_update(&mut self, params: &Value, now: i64) -> Vec<EngineOutput> {
        let Some(update) = parse::<wire::TurnPlanUpdatedNotification>(params) else {
            return Vec::new();
        };
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        let steps: Vec<TodoStep> = update
            .plan
            .iter()
            .enumerate()
            .filter(|(_, step)| !step.step.trim().is_empty())
            .map(|(index, step)| TodoStep {
                id: format!("step-{index}"),
                text: step.step.trim().to_owned(),
                status: todo_status(step.status),
                note: None,
                depth: 0,
            })
            .collect();
        let native = NativeRef::Weak("todo".into());
        let (id, upsert) = turn.store.begin(
            ItemBody::TodoList {
                steps: Vec::new(),
                explanation: None,
            },
            Some(native),
            None,
            now,
        );
        let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
        let done = steps
            .iter()
            .all(|step| step.status == TodoStatus::Completed);
        out.extend(turn.store.update(&id, now, |item| {
            item.body = ItemBody::TodoList {
                steps,
                explanation: update.explanation.clone(),
            };
            if done {
                item.finish(ItemStatus::Completed, now);
            }
        }));
        out
    }

    fn compaction(&mut self, native: Option<&str>, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        let (id, upsert) = turn.store.begin(
            ItemBody::Compaction {
                before_tokens: None,
                after_tokens: None,
                summary: None,
            },
            native.map(|native| NativeRef::Strong(native.to_owned())),
            None,
            now,
        );
        let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
        out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
        out
    }

    fn on_error(&mut self, params: &Value, now: i64) -> Vec<EngineOutput> {
        let Some(error) = parse::<wire::ErrorNotification>(params) else {
            return Vec::new();
        };
        let failure = failure_of(&error.error, self.limits.as_ref());
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        if !error.will_retry {
            turn.own.failure = Some(failure);
            return Vec::new();
        }
        turn.own.cut_off.extend(turn.own.finals.drain());
        let (attempt, max_attempts) = match retry_count(&error.error.message) {
            Some((attempt, most)) => (attempt, Some(most)),
            None => (turn.own.tries + 1, None),
        };
        let retry = Retry {
            attempt,
            max_attempts,
            at_ms: None,
        };
        self.show_retry(failure, retry, now).into_iter().collect()
    }

    fn show_retry(&mut self, failure: Failure, retry: Retry, now: i64) -> Option<EngineOutput> {
        self.book.turn.as_mut()?.own.tries = retry.attempt;
        let failure = Failure {
            retryable: Some(true),
            ..failure
        };
        self.book.retrying(failure, retry, now)
    }

    fn end_retry(&mut self, now: i64) -> Option<EngineOutput> {
        let over = self.book.end_retry(now)?;
        self.book.turn.as_mut()?.own.tries = 0;
        Some(over)
    }

    fn on_item(
        &mut self,
        item: &Value,
        completed: bool,
        parent: Option<ItemId>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(native) = item["id"].as_str().map(str::to_owned) else {
            return Vec::new();
        };
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        let main = parent.is_none();
        if main && item["type"].as_str() != Some("userMessage") {
            turn.own.prompt_pending = false;
        }
        let name = format!("codex:{}:{native}", self.book.thread);
        let folder = self.pictures.clone();
        let keep = folder.as_deref().map(|folder| (folder, name.as_str()));
        let mut out: Vec<EngineOutput> = Vec::new();
        let words_only = |body, finish| Shown {
            body,
            finish,
            title: None,
        };
        let Shown {
            body,
            finish,
            title,
        } = match parse::<wire::ThreadItem>(item) {
            Some(wire::ThreadItem::UserMessage {
                client_id, content, ..
            }) => {
                return if main {
                    self.on_heard(native, client_id, &content)
                } else {
                    Vec::new()
                };
            }
            Some(call @ wire::ThreadItem::CollabAgentToolCall { .. }) => {
                return self.on_collab(call, completed, parent, now);
            }
            Some(activity @ wire::ThreadItem::SubAgentActivity { .. }) => {
                return self.on_activity(activity, parent, now);
            }
            Some(wire::ThreadItem::Reasoning {
                summary, content, ..
            }) => {
                if completed {
                    let thought = [("s", summary), ("c", content)];
                    out.extend(self.on_reasoning(&native, thought, parent, now));
                }
                return out;
            }
            Some(wire::ThreadItem::AgentMessage {
                text,
                delivery,
                phase,
                questions,
                ..
            }) => {
                let asked = questions.filter(|asked| {
                    main && delivery == Some(wire::AgentMessageDelivery::Async) && !asked.is_empty()
                });
                if let Some(asked) = asked {
                    if completed {
                        out.extend(self.ask_and_go_on(&native, &asked, now));
                    }
                    return out;
                }
                if main {
                    out.extend(self.on_answer(
                        &native,
                        phase == Some(wire::MessagePhase::FinalAnswer),
                        completed.then_some(text.as_str()),
                        now,
                    ));
                }
                words_only(
                    ItemBody::AssistantMessage {
                        text: if completed { text } else { String::new() },
                        streaming: !completed,
                    },
                    ItemStatus::Completed,
                )
            }
            Some(wire::ThreadItem::Plan { text, .. }) => {
                let text = if completed { text } else { String::new() };
                words_only(
                    if self.plan_mode && main {
                        ItemBody::ProposedPlan {
                            plan_id: self.plan_id(),
                            markdown: text,
                            streaming: !completed,
                            review: PlanReviewState::Draft,
                        }
                    } else {
                        ItemBody::AssistantMessage {
                            text,
                            streaming: !completed,
                        }
                    },
                    ItemStatus::Completed,
                )
            }
            parsed => match shown(item, parsed, completed, keep) {
                Some(shown) => shown,
                None => return out,
            },
        };
        let is_plan = matches!(body, ItemBody::ProposedPlan { .. });
        let blank = match &body {
            ItemBody::AssistantMessage { text, .. } => text.trim().is_empty(),
            ItemBody::ProposedPlan { markdown, .. } => markdown.trim().is_empty(),
            _ => true,
        };
        // Anything Codex begins or says after an error means that trying again worked.
        if main && !(blank && completed) {
            out.extend(self.end_retry(now));
        }
        let started = match &body {
            ItemBody::AssistantMessage { .. } => ItemBody::AssistantMessage {
                text: String::new(),
                streaming: true,
            },
            ItemBody::ProposedPlan { plan_id, .. } => ItemBody::ProposedPlan {
                plan_id: plan_id.clone(),
                markdown: String::new(),
                streaming: true,
                review: PlanReviewState::Draft,
            },
            other => other.clone(),
        };
        let Some(turn) = self.book.turn.as_mut() else {
            return out;
        };
        let (id, upsert) = turn.store.begin(
            started,
            Some(NativeRef::Strong(native.clone())),
            parent,
            now,
        );
        out.extend(upsert);
        if main && matches!(body, ItemBody::Command { .. }) {
            self.commands.retain(|(kept, _)| *kept != id);
            if !completed {
                let process = item["processId"].as_str().map(str::to_owned);
                self.commands.push((id.clone(), process));
            }
        }
        if title.is_some() {
            out.extend(
                turn.store
                    .update(&id, now, |item| item.title = title.clone()),
            );
        }
        let text_item = matches!(
            body,
            ItemBody::AssistantMessage { .. } | ItemBody::ProposedPlan { .. }
        );
        if !completed && text_item {
            return out;
        }
        // Words that were written out stay when the finished item brings none.
        let keep_text = blank && matches!(body, ItemBody::AssistantMessage { .. });
        out.extend(turn.store.update(&id, now, |item| {
            if !keep_text {
                replace_body(item, body.clone());
            }
            if completed && !is_plan {
                item.finish(finish, now);
            }
        }));
        if !completed {
            return out;
        }
        let rich = main || !matches!(body, ItemBody::AssistantMessage { .. });
        if !is_plan && rich && finish == ItemStatus::Completed {
            out.extend(crate::engine::rich_items::emit_rich_items(
                &mut turn.store,
                &id,
                now,
            ));
        }
        if is_plan {
            out.extend(self.propose_plan(&id, &native, now));
        }
        out
    }

    /// Codex has a message of the person's: the prompt first, then what was added while it worked.
    fn on_heard(
        &mut self,
        native: String,
        client: Option<String>,
        content: &[wire::UserInput],
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        if !turn.own.heard.insert(native) {
            return Vec::new();
        }
        turn.own.prompt_pending = false;
        let at =
            turn.own.steers.iter().position(|steer| {
                match client.as_ref() {
            Some(client) => steer.client == *client,
            None => content.iter().any(
                |part| matches!(part, wire::UserInput::Text { text, .. } if *text == steer.text),
            ),
        }
            });
        match at {
            Some(at) => vec![EngineOutput::SteerUpdated {
                message_item: turn.own.steers.remove(at).item,
                status: SteerStatus::Completed,
            }],
            None => {
                turn.own.delivered.extend(client);
                Vec::new()
            }
        }
    }

    /// Keeps track of final answers. One that a retry cut off goes when the whole one is there.
    fn on_answer(
        &mut self,
        native: &str,
        last: bool,
        said: Option<&str>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        let Some(said) = said else {
            if last {
                turn.own.finals.insert(native.to_owned());
            }
            return Vec::new();
        };
        turn.own.finals.remove(native);
        turn.own.cut_off.remove(native);
        if !last || said.trim().is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for native in std::mem::take(&mut turn.own.cut_off) {
            let Some(id) = turn
                .store
                .id_for_native("assistant_message", &native)
                .cloned()
            else {
                continue;
            };
            out.extend(turn.store.update(&id, now, |item| {
                if let ItemBody::AssistantMessage { text, .. } = &mut item.body {
                    text.clear();
                }
                item.finish(ItemStatus::Cancelled, now);
            }));
        }
        out
    }

    /// One step per part, as Codex writes them.
    fn on_reasoning(
        &mut self,
        native: &str,
        thought: [(&str, Option<Vec<String>>); 2],
        parent: Option<ItemId>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let mut out = Vec::new();
        for (mark, parts) in thought {
            for (index, said) in parts.into_iter().flatten().enumerate() {
                if said.trim().is_empty() {
                    continue;
                }
                if parent.is_none() {
                    out.extend(self.end_retry(now));
                }
                let Some(turn) = self.book.turn.as_mut() else {
                    return out;
                };
                let (id, upsert) = turn.store.begin(
                    ItemBody::Reasoning {
                        text: String::new(),
                        streaming: true,
                    },
                    Some(NativeRef::Strong(format!("{native}:{mark}{index}"))),
                    parent.clone(),
                    now,
                );
                out.extend(upsert);
                out.extend(turn.store.update(&id, now, |item| {
                    if let ItemBody::Reasoning { text, .. } = &mut item.body {
                        *text = said;
                    }
                    item.finish(ItemStatus::Completed, now);
                }));
            }
        }
        out.extend(self.end_reasoning(native, None, now));
        out
    }

    fn end_reasoning(&mut self, native: &str, but: Option<&ItemId>, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.book.turn.as_mut() else {
            return Vec::new();
        };
        let open: Vec<ItemId> = turn
            .store
            .items()
            .iter()
            .filter(|item| {
                matches!(item.body, ItemBody::Reasoning { .. })
                    && !item.status.is_terminal()
                    && Some(&item.id) != but
                    && item
                        .native
                        .as_ref()
                        .and_then(|part| part.id().strip_prefix(native))
                        .is_some_and(|rest| rest.starts_with(':'))
            })
            .map(|item| item.id.clone())
            .collect();
        open.iter()
            .filter_map(|id| turn.store.complete(id, ItemStatus::Completed, now))
            .collect()
    }

    fn ask_and_go_on(
        &mut self,
        native: &str,
        asked: &[wire::AsyncUserInputQuestion],
        now: i64,
    ) -> Option<EngineOutput> {
        let questions = words::open_questions(asked);
        if questions.is_empty() {
            return None;
        }
        let (request, turn) = self.book.next_request(native)?;
        let (item, upsert) = turn.store.begin(
            ItemBody::InputRequest {
                request_id: request.clone(),
                questions: questions.clone(),
                answers: None,
                by_user: None,
            },
            Some(NativeRef::Strong(native.to_owned())),
            None,
            now,
        );
        if upsert.is_some() {
            self.pending.insert(
                request,
                Pending::Open {
                    item: item.clone(),
                    questions,
                },
            );
            // Codex goes on meanwhile, so nothing waits for the answer.
            return turn
                .store
                .update(&item, now, |item| item.status = ItemStatus::Running);
        }
        upsert
    }

    fn propose_plan(&mut self, item: &ItemId, native: &str, now: i64) -> Vec<EngineOutput> {
        let Some((request, turn)) = self.book.next_request(native) else {
            return Vec::new();
        };
        let mut out: Vec<EngineOutput> = turn
            .store
            .update(item, now, |item| {
                if let ItemBody::ProposedPlan {
                    review, streaming, ..
                } = &mut item.body
                {
                    *streaming = false;
                    *review = PlanReviewState::Waiting {
                        request_id: request.clone(),
                    };
                }
                item.status = ItemStatus::Waiting;
            })
            .into_iter()
            .collect();
        out.push(turn.waiting(&request));
        self.pending.insert(
            request,
            Pending::Plan {
                item: item.clone(),
                turn: turn.record.turn_id.clone(),
            },
        );
        out
    }

    fn resumed(&mut self) -> Option<EngineOutput> {
        let turn_id = self.book.turn_open()?;
        let open = self
            .pending
            .iter()
            .find(|(_, pending)| match pending {
                Pending::Plan { turn, .. } => turn == turn_id,
                Pending::Open { .. } => false,
                _ => true,
            })
            .map(|(id, _)| id.clone());
        self.book.resumed(open)
    }

    fn ask_context(&self, kind: RequestKind, rule: Option<String>) -> AskContext {
        AskContext {
            engine: EngineKind::Codex,
            thread: self.book.thread.clone(),
            kind,
            rule,
        }
    }

    fn target_of(&self, item_id: Option<&str>) -> Option<ItemId> {
        let native = item_id?;
        let turn = self.book.turn.as_ref()?;
        ["command", "file_change", "tool"]
            .iter()
            .find_map(|kind| turn.store.id_for_native(kind, native).cloned())
    }

    fn review_action(
        &self,
        kind: RequestKind,
        params: &Value,
        target: Option<&ItemId>,
    ) -> ApprovalAction {
        let item = target.and_then(|id| self.book.turn.as_ref()?.store.get(id));
        ApprovalAction::codex(kind, params, item.map(|item| &item.body))
    }

    fn on_request(&mut self, id: &Value, method: &str, params: &Value, now: i64) -> Vec<Effect> {
        use wire::server_request as r;
        let native = id_key(id);
        if method == r::ITEM_TOOL_REQUEST_USER_INPUT {
            return self.ask_question(id, &native, params, now);
        }
        if method == r::ITEM_TOOL_CALL {
            return vec![Effect::Reply {
                id: id.clone(),
                result: json!({ "contentItems": [], "success": false }),
            }];
        }
        let Some(kind) = request_kind_of(method) else {
            return vec![Effect::ReplyError {
                id: id.clone(),
                message: format!("Misty doesn't answer {method}."),
            }];
        };
        let item_id = params["itemId"].as_str();
        let target = self.target_of(item_id);
        let (asked, tool, input, rule, prompt, reason) = match kind {
            RequestKind::Command => {
                let parsed = parse::<wire::CommandExecutionRequestApprovalParams>(params)
                    .unwrap_or_default();
                let command = parsed.command.clone().unwrap_or_default();
                let headline = if command.is_empty() {
                    "Run a command".to_owned()
                } else {
                    format!("Run {command}")
                };
                (
                    Asked::Command,
                    "shell".to_owned(),
                    json!({ "command": command, "cwd": parsed.cwd, "reason": parsed.reason }),
                    command_rule(&parsed),
                    words::with_details(headline, words::command_details(&parsed)),
                    parsed.reason,
                )
            }
            RequestKind::FileChange => {
                let changes = item_id
                    .and_then(|native| {
                        let turn = self.book.turn.as_ref()?;
                        let id = turn.store.id_for_native("file_change", native)?;
                        turn.store.get(id)
                    })
                    .map(|item| match &item.body {
                        ItemBody::FileChange { changes, .. } => changes
                            .iter()
                            .map(|change| json!({ "path": change.path, "kind": change.kind, "moveTo": change.move_to }))
                            .collect::<Vec<_>>(),
                        _ => Vec::new(),
                    })
                    .unwrap_or_default();
                let paths: Vec<String> = changes
                    .iter()
                    .filter_map(|change| change["path"].as_str().map(str::to_owned))
                    .collect();
                let grant_root = params["grantRoot"].as_str().map(str::to_owned);
                let headline = match paths.as_slice() {
                    [] => "Change files".to_owned(),
                    [one] => format!("Change {one}"),
                    many => format!("Change {} files", many.len()),
                };
                let mut details = words::change_lines(&changes);
                details.extend(
                    grant_root
                        .as_deref()
                        .map(|root| format!("Change anything in {root} from now on")),
                );
                (
                    Asked::FileChange,
                    "apply_patch".to_owned(),
                    json!({ "changes": changes, "grantRoot": grant_root }),
                    (!paths.is_empty() && grant_root.is_none())
                        .then(|| format!("apply_patch({})", paths.join(", "))),
                    words::with_details(headline, details),
                    params["reason"].as_str().map(str::to_owned),
                )
            }
            RequestKind::Permission => {
                let wanted = parse::<wire::RequestPermissionProfile>(&params["permissions"])
                    .unwrap_or_default();
                (
                    Asked::Permissions,
                    "permissions".to_owned(),
                    json!({ "permissions": params["permissions"], "reason": params["reason"] }),
                    None,
                    words::with_details(
                        "Allow more access".to_owned(),
                        words::access_lines(wanted.file_system.as_ref(), wanted.network.as_ref()),
                    ),
                    params["reason"].as_str().map(str::to_owned),
                )
            }
            _ => {
                let mode = params["mode"].as_str();
                let consent = crate::engine::providers::claude::translate::consent_only(
                    params.get("requestedSchema"),
                    mode,
                );
                let server = params["serverName"]
                    .as_str()
                    .unwrap_or("MCP server")
                    .to_owned();
                let message = params["message"].as_str().unwrap_or("").to_owned();
                (
                    Asked::Elicitation,
                    server.clone(),
                    json!({ "message": message, "consentOnly": consent }),
                    None,
                    message,
                    Some(server),
                )
            }
        };
        let asking = Asking {
            id: id.clone(),
            asked,
            kind,
            params: params.clone(),
            rule: rule.clone(),
            action: self.review_action(kind, params, target.as_ref()),
            target,
            prompt,
            reason,
            wall: None,
        };
        // The guard asked about this very command a moment ago. A wider one is asked about again.
        let wider = ["reason", "additionalPermissions", "networkApprovalContext"]
            .iter()
            .any(|key| !params[*key].is_null());
        if kind == RequestKind::Command
            && item_id.is_some_and(|step| self.watched.allowed.remove(step))
            && !wider
        {
            return vec![Effect::Reply {
                id: id.clone(),
                result: approval_reply(&asking, &ApprovalDecision::AllowOnce),
            }];
        }
        let granted = self
            .grants
            .find(&self.ask_context(kind, rule.clone()))
            .is_some();
        if granted && crate::engine::guard::gate::may_skip(kind, &tool, &input) {
            return vec![Effect::Reply {
                id: id.clone(),
                result: approval_reply(&asking, &ApprovalDecision::AllowThread),
            }];
        }
        let Some(turn) = self.book.turn.as_ref() else {
            return vec![Effect::Reply {
                id: id.clone(),
                result: approval_reply(&asking, &ApprovalDecision::Deny),
            }];
        };
        let ask = GateAsk {
            engine: EngineKind::Codex,
            thread: self.book.thread.clone(),
            turn: turn.record.turn_id.clone(),
            kind,
            tool,
            input,
            rule,
            plan_approved: self.plan_approved,
        };
        self.asking.insert(native.clone(), asking);
        vec![Effect::Gate {
            native,
            ask,
            granted,
        }]
    }

    /// A command that ran and was never shown to the guard.
    fn step_done(&mut self, item: &Value, completed: bool, now: i64) -> Vec<EngineOutput> {
        if !completed || item["type"] != "commandExecution" {
            return Vec::new();
        }
        let shown = item["id"]
            .as_str()
            .is_some_and(|step| self.watched.seen.remove(step));
        // What the person runs in the chat themselves, and what is typed into an open command, has no step of its own.
        let typed = matches!(
            item["source"].as_str(),
            Some("userShell" | "unifiedExecInteraction")
        );
        if shown || typed || !self.watched.on || item["status"] == "declined" {
            return Vec::new();
        }
        self.unguarded(now)
    }

    fn ask_question(&mut self, id: &Value, native: &str, params: &Value, now: i64) -> Vec<Effect> {
        let parsed = parse::<wire::ToolRequestUserInputParams>(params).unwrap_or_default();
        let (questions, ids) = questions_of(&parsed);
        if questions.is_empty() {
            return vec![Effect::Reply {
                id: id.clone(),
                result: json!({ "answers": {} }),
            }];
        }
        let Some((request, turn)) = self.book.next_request(native) else {
            return vec![Effect::Reply {
                id: id.clone(),
                result: json!({ "answers": {} }),
            }];
        };
        let (item, out) = turn.ask(
            &request,
            ItemBody::InputRequest {
                request_id: request.clone(),
                questions,
                answers: None,
                by_user: None,
            },
            NativeRef::Strong(native.to_owned()),
            None,
            now,
        );
        self.pending.insert(
            request,
            Pending::Question {
                native: native.to_owned(),
                id: id.clone(),
                ids,
                item,
            },
        );
        out.into_iter().map(Effect::Out).collect()
    }

    pub fn gate_result(&mut self, native: &str, verdict: GateVerdict, now: i64) -> Vec<Effect> {
        let Some(mut asking) = self.asking.remove(native) else {
            return Vec::new();
        };
        if let GateVerdict::Hold(why) = &verdict {
            asking.wall = Some(why.clone());
        } else if verdict != GateVerdict::Ask {
            return vec![Effect::Reply {
                id: asking.id.clone(),
                result: gate_reply(&asking, &verdict),
            }];
        }
        let refused = vec![Effect::Reply {
            id: asking.id.clone(),
            result: approval_reply(&asking, &ApprovalDecision::Deny),
        }];
        match self.show_asking(native, asking, now) {
            Some(out) => out.into_iter().map(Effect::Out).collect(),
            None => refused,
        }
    }

    /// Codex shows every step to the guard first.
    pub fn watch_steps(&mut self) {
        self.watched = Watched {
            on: true,
            ..Watched::default()
        };
    }

    /// The guard isn't asked. The person hears it once.
    pub fn unguarded(&mut self, now: i64) -> Vec<EngineOutput> {
        if std::mem::replace(&mut self.watched.told, true) {
            return Vec::new();
        }
        self.book
            .warn(crate::engine::guard::NOT_ASKED.to_owned(), now)
    }

    /// Codex shows a step before it takes it. This is what the guard looks at.
    pub fn step_seen(&mut self, step: &str, tool: &str, input: Value) -> GateAsk {
        self.watched.seen.insert(step.to_owned());
        let turn = self.book.latest().cloned();
        GateAsk {
            engine: EngineKind::Codex,
            thread: self.book.thread.clone(),
            turn: turn.unwrap_or_else(|| TurnId::new("")),
            kind: RequestKind::Command,
            tool: tool.to_owned(),
            input,
            rule: None,
            plan_approved: self.plan_approved,
        }
    }

    /// Asks the person about a step the guard holds. Nothing comes back when there is no turn to ask in.
    pub fn hold_step(
        &mut self,
        step: &str,
        input: &Value,
        why: String,
        now: i64,
    ) -> Option<Vec<EngineOutput>> {
        let params = json!({ "command": input["command"], "cwd": input["cwd"] });
        let asking = Asking {
            id: Value::String(step.to_owned()),
            asked: Asked::Step,
            kind: RequestKind::Command,
            action: self.review_action(RequestKind::Command, &params, None),
            prompt: format!("Run {}", input["command"].as_str().unwrap_or("a command")),
            params,
            rule: None,
            target: None,
            reason: None,
            wall: Some(why),
        };
        self.show_asking(&step_key(step), asking, now)
    }

    /// Codex stopped waiting for the answer about this step.
    pub fn step_over(&mut self, step: &str, now: i64) -> Vec<EngineOutput> {
        self.cancel_native(&step_key(step), now)
    }

    fn show_asking(&mut self, native: &str, asking: Asking, now: i64) -> Option<Vec<EngineOutput>> {
        let (request, turn) = self.book.next_request(native)?;
        let (item, out) = turn.ask(
            &request,
            ItemBody::ApprovalRequest {
                request_id: request.clone(),
                kind: asking.kind,
                prompt: asking.prompt.clone(),
                reason: asking.wall.clone().or_else(|| asking.reason.clone()),
                options: match &asking.wall {
                    Some(_) => once_only_options(),
                    None => Vec::new(),
                },
                target_item: asking.target.clone(),
                action: Some(asking.action.clone()),
                answer: None,
            },
            NativeRef::Strong(native.to_owned()),
            None,
            now,
        );
        let native = native.to_owned();
        self.pending.insert(
            request,
            Pending::Approval {
                native,
                asking,
                item,
            },
        );
        Some(out)
    }

    fn cancel_native(&mut self, native: &str, now: i64) -> Vec<EngineOutput> {
        let named = self
            .pending
            .iter()
            .find(|(_, pending)| pending.is_named(native));
        let Some(request) = named.map(|(id, _)| id.clone()) else {
            return Vec::new();
        };
        let Some(pending) = self.pending.remove(&request) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(turn) = self.book.turn.as_mut() {
            out.extend(
                turn.store
                    .complete(pending.item(), ItemStatus::Cancelled, now),
            );
        }
        out.extend(self.resumed());
        out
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
            (Pending::Approval { asking, .. }, RequestAnswer::Approval(decision)) => {
                // Codex supplies file patches on a separate item. A later
                // upsert must not substitute a different patch after review.
                if decision.allows()
                    && asking.action
                        != self.review_action(asking.kind, &asking.params, asking.target.as_ref())
                {
                    return Err("the requested action changed");
                }
                if asking.wall.is_some() {
                    *decision = only_once(decision.clone());
                }
                let held = asking.asked == Asked::Step;
                out.push(match asking.id.as_str().filter(|_| held) {
                    Some(step) => {
                        if decision.allows() {
                            self.watched.allowed.insert(step.to_owned());
                        }
                        Effect::Step {
                            step: step.to_owned(),
                            no: (!decision.allows()).then(|| declined_message(decision.note())),
                            stop: *decision == ApprovalDecision::Cancel,
                        }
                    }
                    None => Effect::Reply {
                        id: asking.id.clone(),
                        result: approval_reply(asking, decision),
                    },
                });
                let context = self.ask_context(asking.kind, asking.rule.clone());
                let grant = self.grants.record(&context, decision, now);
                out.extend(grant.map(Effect::Granted));
                if *decision == ApprovalDecision::Cancel {
                    self.book.set_stop(Stop::Cancel);
                }
                let note = decision
                    .note()
                    .filter(|note| !held && !note.trim().is_empty());
                out.extend(note.map(|note| Effect::Steer {
                    text: declined_message(Some(note)),
                }));
            }
            (Pending::Question { id, ids, .. }, RequestAnswer::Input(given)) => {
                out.push(Effect::Reply {
                    id: id.clone(),
                    result: answer_map(ids, given)?,
                });
            }
            (Pending::Question { id, .. }, RequestAnswer::Approval(decision))
                if !decision.allows() =>
            {
                out.push(Effect::Reply {
                    id: id.clone(),
                    result: json!({ "answers": {} }),
                });
                if *decision == ApprovalDecision::Cancel {
                    self.book.set_stop(Stop::Cancel);
                }
            }
            (Pending::Open { questions, .. }, RequestAnswer::Input(given)) => {
                match words::answered(questions, given) {
                    Some(_) if self.native_turn().is_none() => {
                        return Err("Codex isn't working on this turn");
                    }
                    Some(text) => out.push(Effect::Steer { text }),
                    None => answer = RequestAnswer::Approval(ApprovalDecision::Deny),
                }
            }
            (Pending::Open { .. }, RequestAnswer::Approval(decision)) if !decision.allows() => {}
            (Pending::Plan { .. }, RequestAnswer::Plan(_)) => {}
            _ => return Err("mismatch"),
        }
        self.pending.remove(request);
        let mut kept = self.plan_turns.remove(request);
        let card = self
            .book
            .answered(pending.item(), &answer, by, now)
            .or_else(|| {
                // The turn of a plan can be over.
                let store = kept.as_mut()?;
                store.update(pending.item(), now, |item| {
                    write_answer(item, &answer, by, now);
                })
            });
        out.extend(card.map(Effect::Out));
        if let RequestAnswer::Plan(decision) = &answer {
            out.extend(self.after_plan(request, decision, now));
        }
        out.extend(self.resumed().map(Effect::Out));
        Ok(out)
    }

    /// Goes on with what the person said about a plan.
    fn after_plan(
        &mut self,
        request: &RequestId,
        decision: &PlanDecision,
        now: i64,
    ) -> Vec<Effect> {
        let text = match decision {
            PlanDecision::Approve => EXECUTE_PLAN_PROMPT,
            PlanDecision::KeepPlanning { note } => note
                .as_deref()
                .filter(|note| !note.trim().is_empty())
                .unwrap_or("Keep planning."),
        };
        let mut out = Vec::new();
        let waits = |turn: &&mut Turn| turn.own.held.as_ref() == Some(request);
        if let Some(turn) = self.book.turn.as_mut().filter(waits) {
            turn.own.held = None;
            turn.own.resume = true;
            turn.record.status = TurnStatus::Running;
            turn.record.waiting_on = None;
            let sender = turn.record.sender.clone();
            let (_, sent) = turn.message(text, &[], InputIntent::QueuedTurn, sender, None, now);
            out.extend(sent.into_iter().map(Effect::Out));
            out.push(Effect::Out(turn.told()));
        }
        out.push(Effect::PlanTurn {
            text: text.to_owned(),
            plan: *decision != PlanDecision::Approve,
        });
        out
    }

    fn on_turn_completed(&mut self, params: &Value, now: i64) -> Vec<EngineOutput> {
        let Some(mut turn) = self.book.turn.take() else {
            return Vec::new();
        };
        if let Some(native) = params["turn"]["id"].as_str() {
            turn.record.native.turn_id = Some(native.to_owned());
        }
        let status = parse::<wire::TurnStatus>(&params["turn"]["status"]);
        let error = parse::<wire::TurnError>(&params["turn"]["error"]);
        let has_prompt = params["turn"]["items"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|item| item["type"].as_str() == Some("userMessage"));
        turn.own.prompt_pending &= !has_prompt;
        let outcome = match (status, turn.stopped()) {
            (Some(wire::TurnStatus::Completed), _) => TerminalOutcome::Completed,
            (_, Some(stopped)) => stopped,
            (Some(wire::TurnStatus::Interrupted), None) => TerminalOutcome::Interrupted,
            _ => TerminalOutcome::Failed {
                failure: fuller(
                    turn.own.failure.clone(),
                    error
                        .as_ref()
                        .map(|error| failure_of(error, self.limits.as_ref())),
                )
                .unwrap_or_else(|| {
                    Failure::new(FailureClass::ProviderError, "Codex reported a failed turn.")
                }),
            },
        };
        if let TerminalOutcome::Failed { failure } = &outcome {
            if failure.code.as_deref() == Some(OVERLOADED)
                && turn.own.prompted
                && turn.own.overloads < MOST_OVERLOAD_TRIES
            {
                let failure = failure.clone();
                return self.wait_and_ask_again(turn, failure, now);
            }
        }
        let usage = turn.own.usage;
        if outcome == TerminalOutcome::Completed {
            let turn_id = turn.record.turn_id.clone();
            let plan = self
                .pending
                .iter()
                .find(|(_, pending)| matches!(pending, Pending::Plan { turn, .. } if *turn == turn_id))
                .map(|(id, pending)| (id.clone(), pending.item().clone()));
            if let Some((request, plan_item)) = plan {
                return self.hold_for_plan(turn, request, plan_item, usage, now);
            }
        }
        self.finish(turn, outcome, Disposition::Reusable, usage, now)
    }

    /// Codex was too busy. The turn stays open, and Codex goes on with what it already has after a wait.
    fn wait_and_ask_again(
        &mut self,
        mut turn: Turn,
        failure: Failure,
        now: i64,
    ) -> Vec<EngineOutput> {
        turn.own.overloads += 1;
        let attempt = turn.own.overloads;
        let after_ms = overload_wait_ms(attempt);
        self.ended = turn.record.native.turn_id.take();
        turn.own.waits = Some(attempt);
        turn.own.failure = None;
        turn.own.cut_off.extend(turn.own.finals.drain());
        self.again = Some(Effect::Again {
            turn: turn.record.turn_id.clone(),
            attempt,
            after_ms,
        });
        self.book.turn = Some(turn);
        let retry = Retry {
            attempt,
            max_attempts: Some(MOST_OVERLOAD_TRIES),
            at_ms: Some(now + after_ms),
        };
        let mut out: Vec<EngineOutput> = self.show_retry(failure, retry, now).into_iter().collect();
        let Some(turn) = self.book.turn.as_mut() else {
            return out;
        };
        let open: Vec<ItemId> = turn
            .store
            .items()
            .iter()
            .filter(|item| {
                !item.status.is_terminal()
                    && turn.retry.as_ref() != Some(&item.id)
                    && !matches!(item.body, ItemBody::Subagent { .. })
                    && !item.parent_id.as_ref().is_some_and(|parent| {
                        turn.store.get(parent).is_some_and(|parent| {
                            matches!(parent.body, ItemBody::Subagent { .. })
                        })
                    })
                    && !self.pending.values().any(|pending| {
                        matches!(pending, Pending::Open { item: asked, .. } if *asked == item.id)
                    })
            })
            .map(|item| item.id.clone())
            .collect();
        for id in &open {
            out.extend(turn.store.update(id, now, |item| {
                item.settle(ItemStatus::Interrupted, now);
            }));
        }
        let dropped: Vec<RequestId> = self
            .pending
            .iter()
            .filter(|(_, pending)| open.contains(pending.item()))
            .map(|(id, _)| id.clone())
            .collect();
        for id in dropped {
            self.pending.remove(&id);
        }
        self.asking.clear();
        out.extend(self.resumed());
        out
    }

    fn hold_for_plan(
        &mut self,
        mut turn: Turn,
        request: RequestId,
        plan_item: ItemId,
        usage: Option<TokenUsage>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let mut out = Vec::new();
        let open: Vec<ItemId> = turn
            .store
            .items()
            .iter()
            .filter(|item| {
                item.id != plan_item
                    && !item.status.is_terminal()
                    && !matches!(
                        item.body,
                        ItemBody::Subagent { .. } | ItemBody::Command { .. }
                    )
                    && !self.pending.values().any(|pending| {
                        matches!(pending, Pending::Open { item: asked, .. } if *asked == item.id)
                    })
            })
            .map(|item| item.id.clone())
            .collect();
        for id in open {
            out.extend(turn.store.update(&id, now, |item| {
                let status = left_as(&item.body, ItemStatus::Completed);
                item.settle(status, now);
            }));
        }
        self.asking.clear();
        if usage.is_some() {
            turn.record.usage = usage;
        }
        out.push(turn.waiting(&request));
        turn.own.held = Some(request);
        self.book.turn = Some(turn);
        out
    }

    fn finish(
        &mut self,
        mut turn: Turn,
        outcome: TerminalOutcome,
        disposition: Disposition,
        usage: Option<TokenUsage>,
        now: i64,
    ) -> Vec<EngineOutput> {
        let turn_id = turn.record.turn_id.clone();
        let kept_plan: Option<RequestId> = self
            .pending
            .iter()
            .find(|(_, pending)| {
                matches!(pending, Pending::Plan { turn, .. } if *turn == turn_id)
                    && outcome == TerminalOutcome::Completed
            })
            .map(|(id, _)| id.clone());
        let plan_item = kept_plan
            .as_ref()
            .and_then(|id| self.pending.get(id))
            .map(|pending| pending.item().clone());
        let mut out = Vec::new();
        if outcome == TerminalOutcome::Completed {
            out.extend(self.leave_questions(&mut turn.store, now));
        }
        self.keep_going(&mut turn.store, &outcome, disposition);
        let ids: Vec<ItemId> = turn
            .store
            .items()
            .iter()
            .filter(|item| {
                Some(&item.id) != plan_item.as_ref()
                    && !item.status.is_terminal()
                    && self.outlived.get(&item.id).is_none()
            })
            .map(|item| item.id.clone())
            .collect();
        for id in ids {
            out.extend(turn.store.update(&id, now, |item| {
                let status = left_as(&item.body, outcome.item_status());
                item.settle(status, now);
            }));
        }
        let steers = if outcome == TerminalOutcome::Completed {
            SteerStatus::Completed
        } else {
            SteerStatus::Cancelled
        };
        for steer in turn.own.steers.drain(..) {
            out.push(EngineOutput::SteerUpdated {
                message_item: steer.item,
                status: steers,
            });
        }
        let items: HashSet<ItemId> = turn
            .store
            .items()
            .iter()
            .map(|item| item.id.clone())
            .collect();
        let dropped: Vec<RequestId> = self
            .pending
            .iter()
            .filter(|(id, pending)| {
                items.contains(pending.item()) && Some(*id) != kept_plan.as_ref()
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in dropped {
            self.pending.remove(&id);
        }
        self.asking.clear();
        self.ended = turn.record.native.turn_id.clone().or(self.ended.take());
        out.extend(self.background());
        let prompt_dropped = turn.own.prompt_pending
            && matches!(
                outcome,
                TerminalOutcome::Interrupted | TerminalOutcome::Cancelled
            );
        if usage.is_some() {
            turn.record.usage = usage;
        }
        out.extend(turn.close(outcome, disposition, prompt_dropped, now));
        if let Some(request) = kept_plan {
            self.plan_turns.insert(request, turn.store);
        }
        out
    }

    /// Questions nobody answered stay in the chat as words, where the person can still answer them.
    fn leave_questions(&self, store: &mut ItemStore, now: i64) -> Vec<EngineOutput> {
        let mut left: Vec<(u32, String, String)> = self
            .pending
            .values()
            .filter_map(|pending| {
                let Pending::Open { item, questions } = pending else {
                    return None;
                };
                let asked = store.get(item)?;
                let native = asked.native.as_ref()?.id();
                Some((
                    asked.ordinal,
                    format!("{native}:left"),
                    words::left_open(questions),
                ))
            })
            .collect();
        left.sort();
        let mut out = Vec::new();
        for (_, native, words) in left {
            let (id, upsert) = store.begin(
                ItemBody::AssistantMessage {
                    text: words,
                    streaming: false,
                },
                Some(NativeRef::Weak(native)),
                None,
                now,
            );
            out.extend(upsert);
            out.extend(store.complete(&id, ItemStatus::Completed, now));
        }
        out
    }

    pub fn process_ended(&mut self, now: i64) -> Vec<EngineOutput> {
        self.asking.clear();
        let mut out = self.end_background(now);
        let Some(turn) = self.book.turn.take() else {
            return out;
        };
        let outcome = turn.stopped().unwrap_or_else(|| TerminalOutcome::Failed {
            failure: turn.own.failure.clone().unwrap_or_else(|| {
                Failure::new(FailureClass::TransportError, STOPPED_BEFORE_ANSWER)
            }),
        });
        out.extend(self.finish(turn, outcome, Disposition::Broken, None, now));
        out
    }

    pub fn failed_to_start(&mut self, message: &str, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.book.turn.take() else {
            return Vec::new();
        };
        let outcome = TerminalOutcome::Failed {
            failure: Failure::new(FailureClass::TransportError, message),
        };
        self.finish(turn, outcome, Disposition::Reusable, None, now)
    }
}

#[cfg(test)]
#[path = "translate_tests.rs"]
mod tests;
