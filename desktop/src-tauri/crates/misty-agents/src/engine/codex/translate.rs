use std::collections::{HashMap, HashSet};

use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::engine::adapter::{PlanDecision, RequestAnswer, TurnInput};
use crate::engine::approval_action::ApprovalAction;
use crate::engine::approvals::{
    declined_message, ApprovalAnswer, ApprovalDecision, AskContext, Grant, Grants, RequestKind,
};
use crate::engine::engine::EngineKind;
use crate::engine::gate::{GateAsk, GateVerdict};
use crate::engine::ids::{derive_request_id, ItemId, NativeRef, RequestId, ThreadId, TurnId};
use crate::engine::item_store::ItemStore;
use crate::engine::items::{
    FileChangeDetail, FileChangeKind, InputIntent, ItemBody, ItemStatus, NoticeLevel,
    PlanReviewState, Question, QuestionOption, SearchKind, TodoStatus, TodoStep,
};
use crate::engine::output::{
    DeltaField, Disposition, EngineOutput, Failure, FailureClass, Retry, SessionRecord,
    StartupPhase, SteerStatus, TerminalOutcome, TurnRecord, TurnStatus, TurnTerminal,
};
use crate::engine::usage::{
    LimitWindow, TokenUsage, KIND_MONTHLY, KIND_OTHER, KIND_SESSION, KIND_WEEKLY,
};

use super::protocol as wire;

pub const STOPPED_BEFORE_ANSWER: &str = "Codex stopped before it answered.";
pub const UNSUPPORTED_REQUEST: i64 = -32601;
pub const EXECUTE_PLAN_PROMPT: &str = "The plan has been reviewed and approved. Leave plan mode and implement it exactly as approved: do not rewrite the plan, start executing now.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Interrupt,
    Cancel,
    Force,
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    Out(EngineOutput),
    Reply { id: Value, result: Value },
    ReplyError { id: Value, message: String },
    Gate { native: String, ask: GateAsk },
    Granted(Grant),
    Steer { text: String },
    PlanTurn { text: String, plan: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    Command,
    FileChange,
    Permissions,
    Elicitation,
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
}

#[derive(Clone, Debug)]
enum Pending {
    Approval {
        asking: Asking,
        item: ItemId,
    },
    Question {
        id: Value,
        ids: HashMap<String, String>,
        item: ItemId,
    },
    Plan {
        item: ItemId,
        turn: TurnId,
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

struct Turn {
    record: TurnRecord,
    store: ItemStore,
    streamed: HashSet<String>,
    stop: Option<Stop>,
    failure: Option<Failure>,
    usage: Option<TokenUsage>,
    held: Option<RequestId>,
    resume: bool,
}

pub struct State {
    thread: ThreadId,
    native_thread: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    turn: Option<Turn>,
    last: Option<(TurnId, Option<String>)>,
    more: u32,
    pending: HashMap<RequestId, Pending>,
    natives: HashMap<String, RequestId>,
    asking: HashMap<String, Asking>,
    grants: Grants,
    children: HashMap<String, ItemId>,
    child_threads: HashMap<String, String>,
    child_said: HashMap<String, String>,
    goal: Option<wire::ThreadGoal>,
    plan_mode: bool,
    plan_approved: bool,
    plan_turns: HashMap<RequestId, ItemStore>,
    limits: Option<wire::RateLimitSnapshot>,
    request_ordinal: u32,
}

fn parse<T: DeserializeOwned>(value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}

fn native_key(id: &Value) -> String {
    match id {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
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
                diff: Some(change.diff.clone()).filter(|diff| !diff.is_empty()),
            }
        })
        .collect();
    let diff = changes
        .iter()
        .map(|change| change.diff.as_str())
        .filter(|diff| !diff.is_empty())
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

fn collab_name(tool: wire::CollabAgentTool) -> &'static str {
    match tool {
        wire::CollabAgentTool::SpawnAgent => "spawn_agent",
        wire::CollabAgentTool::SendInput => "send_input",
        wire::CollabAgentTool::ResumeAgent => "resume_agent",
        wire::CollabAgentTool::Wait => "wait_agent",
        wire::CollabAgentTool::CloseAgent => "close_agent",
        wire::CollabAgentTool::SendMessage => "send_message",
        wire::CollabAgentTool::FollowupTask => "followup_task",
        wire::CollabAgentTool::InterruptAgent => "interrupt_agent",
        wire::CollabAgentTool::ListAgents => "list_agents",
        wire::CollabAgentTool::Unknown => "agent",
    }
}

fn todo_status(status: wire::TurnPlanStepStatus) -> TodoStatus {
    match status {
        wire::TurnPlanStepStatus::Completed => TodoStatus::Completed,
        wire::TurnPlanStepStatus::InProgress => TodoStatus::Running,
        _ => TodoStatus::Pending,
    }
}

fn usage_of(usage: &wire::ThreadTokenUsage) -> TokenUsage {
    let last = &usage.last;
    let count = |value: i64| value.max(0) as u64;
    let cached = count(last.cached_input_tokens);
    let input = count(last.input_tokens);
    let mut tokens = TokenUsage::from_buckets(
        input.saturating_sub(cached),
        cached,
        count(last.cache_write_input_tokens.unwrap_or(0)),
        count(last.output_tokens),
        count(last.reasoning_output_tokens),
    );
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

fn reset_of(snapshot: Option<&wire::RateLimitSnapshot>) -> Option<i64> {
    let snapshot = snapshot?;
    [snapshot.primary.as_ref(), snapshot.secondary.as_ref()]
        .into_iter()
        .flatten()
        .filter(|window| window.used_percent >= 100)
        .filter_map(|window| window.resets_at)
        .max()
        .or_else(|| {
            [snapshot.primary.as_ref(), snapshot.secondary.as_ref()]
                .into_iter()
                .flatten()
                .filter_map(|window| window.resets_at)
                .min()
        })
        .map(|seconds| seconds * 1000)
}

fn error_name(error: &wire::TurnError) -> Option<wire::CodexErrorInfoName> {
    match error.codex_error_info.as_ref()? {
        wire::CodexErrorInfo::Named(name) => Some(*name),
        _ => None,
    }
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
        Asked::Elicitation => match decision {
            ApprovalDecision::Cancel => json!({ "action": "cancel" }),
            decision if decision.allows() => json!({ "action": "accept", "content": {} }),
            _ => json!({ "action": "decline" }),
        },
    }
}

fn gate_reply(asking: &Asking, verdict: &GateVerdict) -> Value {
    match verdict {
        GateVerdict::Allow => approval_reply(asking, &ApprovalDecision::AllowOnce),
        _ => approval_reply(asking, &ApprovalDecision::Deny),
    }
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
            thread,
            native_thread,
            model: None,
            effort: None,
            turn: None,
            last: None,
            more: 0,
            pending: HashMap::new(),
            natives: HashMap::new(),
            asking: HashMap::new(),
            grants: Grants::default(),
            children: HashMap::new(),
            child_threads: HashMap::new(),
            child_said: HashMap::new(),
            goal: None,
            plan_mode,
            plan_approved: false,
            plan_turns: HashMap::new(),
            limits: None,
            request_ordinal: 0,
        }
    }

    pub fn goal(&self) -> Option<wire::ThreadGoal> {
        self.goal.clone()
    }

    pub fn set_goal(&mut self, goal: Option<wire::ThreadGoal>) {
        self.goal = goal;
    }

    pub fn child_thread_for(&self, subagent_id: &str) -> Option<&str> {
        self.child_threads.get(subagent_id).map(String::as_str)
    }

    pub fn child_threads(&self) -> HashMap<String, String> {
        self.child_threads.clone()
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

    pub fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }

    pub fn effort(&self) -> Option<&str> {
        self.effort.as_deref()
    }

    pub fn turn_open(&self) -> Option<&TurnId> {
        self.turn.as_ref().map(|turn| &turn.record.turn_id)
    }

    pub fn native_turn(&self) -> Option<&str> {
        let turn = self.turn.as_ref()?;
        if turn.held.is_some() {
            return None;
        }
        turn.record.native.turn_id.as_deref()
    }

    pub fn holds_plan(&self) -> bool {
        self.turn.as_ref().is_some_and(|turn| turn.held.is_some())
    }

    pub fn take_resume(&mut self) -> bool {
        match self.turn.as_mut() {
            Some(turn) if turn.resume => {
                turn.resume = false;
                true
            }
            _ => false,
        }
    }

    pub fn end_held(&mut self, now: i64) -> Vec<EngineOutput> {
        let Some(mut turn) = self.turn.take_if(|turn| turn.held.is_some()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if let Some(request) = turn.held.take() {
            if let Some(pending) = self.pending.remove(&request) {
                out.extend(
                    turn.store
                        .complete(pending.item(), ItemStatus::Cancelled, now),
                );
            }
            self.natives.retain(|_, kept| *kept != request);
        }
        let outcome = match turn.stop {
            Some(Stop::Cancel) => TerminalOutcome::Cancelled,
            _ => TerminalOutcome::Interrupted,
        };
        let usage = turn.usage;
        out.extend(self.finish(turn, outcome, Disposition::Reusable, usage, now));
        out
    }

    pub fn turn_sender(&self) -> Option<&str> {
        self.turn.as_ref()?.record.sender.as_deref()
    }

    pub fn last_sender(&self) -> Option<&str> {
        self.last.as_ref()?.1.as_deref()
    }

    pub fn set_stop(&mut self, stop: Stop) {
        if let Some(turn) = self.turn.as_mut() {
            if turn.stop != Some(Stop::Force) {
                turn.stop = Some(stop);
            }
        }
    }

    pub fn has_request(&self, request: &RequestId) -> bool {
        self.pending.contains_key(request)
    }

    pub fn grants(&self) -> &Grants {
        &self.grants
    }

    fn session_record(&self) -> EngineOutput {
        EngineOutput::SessionUpdated(SessionRecord {
            thread_id: self.thread.clone(),
            native_session_id: self.native_thread.clone(),
            model: self.model.clone(),
            effort: self.effort.clone(),
            phase: StartupPhase::Ready,
            runtime: None,
            interaction: None,
            mcp: None,
        })
    }

    pub fn opened(
        &mut self,
        thread: &str,
        model: Option<String>,
        effort: Option<String>,
    ) -> Vec<EngineOutput> {
        self.native_thread = Some(thread.to_owned());
        if model.is_some() {
            self.model = model;
        }
        if effort.is_some() {
            self.effort = effort;
        }
        vec![self.session_record()]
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
            streamed: HashSet::new(),
            stop: None,
            failure: None,
            usage: None,
            held: None,
            resume: false,
        });
        EngineOutput::TurnUpdated(record)
    }

    pub fn begin_turn(&mut self, input: &TurnInput, now: i64) -> Vec<EngineOutput> {
        let mut out = vec![self.open(input.turn.clone(), Some(input.sender.clone()), now)];
        if let Some(turn) = self.turn.as_mut() {
            let (id, upsert) = turn.store.begin(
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
            out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
        }
        self.last = Some((input.turn.clone(), Some(input.sender.clone())));
        self.more = 0;
        out
    }

    pub fn continue_turn(&mut self, text: &str, now: i64) -> Vec<EngineOutput> {
        if self.turn.is_some() {
            return Vec::new();
        }
        let Some((last, sender)) = self.last.clone() else {
            return Vec::new();
        };
        self.more += 1;
        let id = TurnId(format!("{last}+{}", self.more));
        let mut out = vec![self.open(id, sender.clone(), now)];
        if let Some(turn) = self.turn.as_mut() {
            let (item, upsert) = turn.store.begin(
                ItemBody::UserMessage {
                    text: text.to_owned(),
                    attachments: Vec::new(),
                    intent: InputIntent::QueuedTurn,
                    sender,
                },
                None,
                None,
                now,
            );
            out.extend(upsert);
            out.extend(turn.store.complete(&item, ItemStatus::Completed, now));
        }
        out
    }

    pub fn turn_started(&mut self, native_turn: &str) -> Option<EngineOutput> {
        let turn = self.turn.as_mut()?;
        if turn.record.native.turn_id.as_deref() == Some(native_turn) {
            return None;
        }
        turn.record.native.turn_id = Some(native_turn.to_owned());
        self.turn_record()
    }

    pub fn steered(&mut self, text: &str, sender: &str, now: i64) -> Vec<EngineOutput> {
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
            None,
            None,
            now,
        );
        let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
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

    pub fn notice(&mut self, level: NoticeLevel, message: &str, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let (id, upsert) = turn.store.begin(
            ItemBody::Notice {
                level,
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
            None => self
                .on_notification(method, &params, now)
                .into_iter()
                .map(Effect::Out)
                .collect(),
        }
    }

    fn on_notification(&mut self, method: &str, params: &Value, now: i64) -> Vec<EngineOutput> {
        use wire::notification as n;
        let thread = params["threadId"].as_str();
        if method == n::THREAD_STARTED {
            if let Some(started) = parse::<wire::ThreadStartedNotification>(params) {
                if matches!(started.thread.source, wire::SessionSource::SubAgent { .. }) {
                    if let Some(parent) = started
                        .thread
                        .parent_thread_id
                        .as_ref()
                        .and_then(|parent| self.children.get(parent).cloned())
                    {
                        self.children.insert(started.thread.id, parent);
                    }
                }
            }
            return Vec::new();
        }
        if method == n::ACCOUNT_RATE_LIMITS_UPDATED {
            let Some(update) = parse::<wire::AccountRateLimitsUpdatedNotification>(params) else {
                return Vec::new();
            };
            let windows = limit_windows(&update.rate_limits);
            self.limits = Some(update.rate_limits);
            return if windows.is_empty() {
                Vec::new()
            } else {
                vec![EngineOutput::LimitsUpdated(windows)]
            };
        }
        if self.is_child(thread) {
            return self.on_child(method, params, thread.unwrap_or(""), now);
        }
        match method {
            n::TURN_STARTED => params["turn"]["id"]
                .as_str()
                .and_then(|id| self.turn_started(id))
                .into_iter()
                .collect(),
            n::ITEM_STARTED | n::ITEM_COMPLETED => {
                let mut out = Vec::new();
                if self.turn.is_none() {
                    out.extend(self.reopen(now));
                }
                out.extend(self.on_item(&params["item"], method == n::ITEM_COMPLETED, None, now));
                out
            }
            n::ITEM_AGENT_MESSAGE_DELTA => {
                self.delta(params, "agentMessage", DeltaField::Text, now)
            }
            n::ITEM_REASONING_SUMMARY_TEXT_DELTA | n::ITEM_REASONING_TEXT_DELTA => {
                self.delta(params, "reasoning", DeltaField::Reasoning, now)
            }
            n::ITEM_PLAN_DELTA => self.delta(params, "plan", DeltaField::PlanMarkdown, now),
            n::ITEM_COMMAND_EXECUTION_OUTPUT_DELTA => {
                self.delta(params, "commandExecution", DeltaField::Output, now)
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
                if let Some(turn) = self.turn.as_mut() {
                    turn.usage = Some(usage);
                }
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
            n::WARNING | n::CONFIG_WARNING | n::DEPRECATION_NOTICE => params["message"]
                .as_str()
                .map(|message| self.notice(NoticeLevel::Warning, message, now))
                .unwrap_or_default(),
            n::SERVER_REQUEST_RESOLVED => {
                let native = native_key(&params["requestId"]);
                self.asking.remove(&native);
                self.cancel_native(&native, now)
            }
            n::TURN_COMPLETED => self.on_turn_completed(params, now),
            _ => Vec::new(),
        }
    }

    fn reopen(&mut self, now: i64) -> Vec<EngineOutput> {
        let Some((last, sender)) = self.last.clone() else {
            return Vec::new();
        };
        self.more += 1;
        vec![self.open(TurnId(format!("{last}+{}", self.more)), sender, now)]
    }

    fn delta(
        &mut self,
        params: &Value,
        kind: &str,
        field: DeltaField,
        now: i64,
    ) -> Vec<EngineOutput> {
        let (Some(native), Some(chunk)) = (params["itemId"].as_str(), params["delta"].as_str())
        else {
            return Vec::new();
        };
        if chunk.is_empty() || self.turn.is_none() {
            return Vec::new();
        }
        let body = match kind {
            "agentMessage" => ItemBody::AssistantMessage {
                text: String::new(),
                streaming: true,
            },
            "reasoning" => ItemBody::Reasoning {
                text: String::new(),
                streaming: true,
            },
            "plan" => {
                if !self.plan_mode {
                    return Vec::new();
                }
                ItemBody::ProposedPlan {
                    plan_id: self.plan_id(),
                    markdown: String::new(),
                    streaming: true,
                    review: PlanReviewState::Draft,
                }
            }
            _ => ItemBody::Command {
                command: String::new(),
                cwd: None,
                output: None,
                output_truncated: false,
                exit_code: None,
                failed_output: false,
            },
        };
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let (id, upsert) =
            turn.store
                .begin(body, Some(NativeRef::Strong(native.to_owned())), None, now);
        let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
        turn.streamed.insert(native.to_owned());
        out.extend(turn.store.delta(&id, field, chunk, now));
        out
    }

    fn plan_id(&self) -> String {
        format!(
            "codex/{}/plan",
            self.native_thread
                .as_deref()
                .unwrap_or(self.thread.as_str())
        )
    }

    fn on_plan_update(&mut self, params: &Value, now: i64) -> Vec<EngineOutput> {
        let Some(update) = parse::<wire::TurnPlanUpdatedNotification>(params) else {
            return Vec::new();
        };
        let Some(turn) = self.turn.as_mut() else {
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
        let Some(turn) = self.turn.as_mut() else {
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
        let failure = self.failure_of(&error.error);
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        if !error.will_retry {
            turn.failure = Some(failure);
            return Vec::new();
        }
        let (id, upsert) = turn.store.begin(
            ItemBody::Error {
                failure: Failure {
                    retryable: Some(true),
                    ..failure
                },
                retry: Some(Retry {
                    attempt: 0,
                    max_attempts: None,
                    at_ms: None,
                }),
            },
            None,
            None,
            now,
        );
        let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
        out.extend(turn.store.complete(&id, ItemStatus::Completed, now));
        out
    }

    fn failure_of(&self, error: &wire::TurnError) -> Failure {
        let message = Some(error.message.trim())
            .filter(|message| !message.is_empty())
            .unwrap_or("Codex reported a failed turn.");
        match error_name(error) {
            Some(wire::CodexErrorInfoName::UsageLimitExceeded) => {
                Failure::usage_limit(message, reset_of(self.limits.as_ref()))
                    .with_code("usageLimitExceeded")
            }
            Some(wire::CodexErrorInfoName::Unauthorized) => {
                Failure::new(FailureClass::SignInNeeded, message).with_code("unauthorized")
            }
            Some(name) => Failure::new(FailureClass::ProviderError, message).with_code(
                serde_json::to_value(name)
                    .ok()
                    .and_then(|value| value.as_str().map(str::to_owned))
                    .unwrap_or_default(),
            ),
            None => Failure::new(FailureClass::ProviderError, message),
        }
    }

    fn on_child(
        &mut self,
        method: &str,
        params: &Value,
        thread: &str,
        now: i64,
    ) -> Vec<EngineOutput> {
        use wire::notification as n;
        let Some(parent) = self.children.get(thread).cloned() else {
            return Vec::new();
        };
        match method {
            n::ITEM_STARTED | n::ITEM_COMPLETED => {
                let item = &params["item"];
                if method == n::ITEM_COMPLETED && item["type"].as_str() == Some("agentMessage") {
                    if let Some(said) = item["text"].as_str().filter(|said| !said.trim().is_empty())
                    {
                        self.child_said.insert(thread.to_owned(), said.to_owned());
                    }
                }
                if matches!(
                    item["type"].as_str(),
                    Some("agentMessage" | "reasoning" | "plan" | "userMessage") | None
                ) {
                    return Vec::new();
                }
                self.on_item(item, method == n::ITEM_COMPLETED, Some(parent), now)
            }
            n::TURN_COMPLETED => {
                let said = self.child_said.remove(thread);
                let failed = params["turn"]["status"].as_str() == Some("failed");
                let Some(turn) = self.turn.as_mut() else {
                    return Vec::new();
                };
                turn.store
                    .update(&parent, now, |item| {
                        if let ItemBody::Subagent { result, .. } = &mut item.body {
                            if said.is_some() {
                                *result = said.clone();
                            }
                        }
                        item.finish(
                            if failed {
                                ItemStatus::Failed
                            } else {
                                ItemStatus::Completed
                            },
                            now,
                        );
                    })
                    .into_iter()
                    .collect()
            }
            _ => Vec::new(),
        }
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
        let parsed = parse::<wire::ThreadItem>(item);
        let plan_mode = self.plan_mode;
        let plan_id = self.plan_id();
        let mut spawned: Vec<String> = Vec::new();
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let streamed = turn.streamed.contains(&native);
        let mut finish = ItemStatus::Completed;
        let mut title = None;
        let body = match parsed {
            Some(wire::ThreadItem::UserMessage { .. })
            | Some(wire::ThreadItem::HookPrompt { .. })
            | Some(wire::ThreadItem::FunctionCallOutput { .. })
            | Some(wire::ThreadItem::Sleep { .. })
            | Some(wire::ThreadItem::SubAgentActivity { .. })
            | Some(wire::ThreadItem::EnteredReviewMode { .. })
            | Some(wire::ThreadItem::ExitedReviewMode { .. }) => return Vec::new(),
            Some(wire::ThreadItem::AgentMessage { text, .. }) => ItemBody::AssistantMessage {
                text: if completed { text } else { String::new() },
                streaming: !completed,
            },
            Some(wire::ThreadItem::Reasoning {
                summary, content, ..
            }) => {
                let text = summary
                    .into_iter()
                    .flatten()
                    .chain(content.into_iter().flatten())
                    .filter(|part| !part.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                ItemBody::Reasoning {
                    text: if completed { text } else { String::new() },
                    streaming: !completed,
                }
            }
            Some(wire::ThreadItem::Plan { text, .. }) => {
                if !plan_mode {
                    return Vec::new();
                }
                ItemBody::ProposedPlan {
                    plan_id: plan_id.clone(),
                    markdown: if completed { text } else { String::new() },
                    streaming: !completed,
                    review: PlanReviewState::Draft,
                }
            }
            Some(wire::ThreadItem::CommandExecution {
                command,
                command_actions,
                cwd,
                aggregated_output,
                exit_code,
                status,
                ..
            }) => {
                if matches!(
                    status,
                    wire::CommandExecutionStatus::Failed | wire::CommandExecutionStatus::Declined
                ) {
                    finish = ItemStatus::Failed;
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
                if matches!(
                    status,
                    wire::PatchApplyStatus::Failed | wire::PatchApplyStatus::Declined
                ) {
                    finish = ItemStatus::Failed;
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
                ..
            }) => {
                if status == wire::McpToolCallStatus::Failed || error.is_some() {
                    finish = ItemStatus::Failed;
                }
                ItemBody::Tool {
                    name: tool,
                    server: Some(server),
                    input: arguments,
                    output: match (result, error) {
                        (_, Some(error)) => Some(json!({ "error": error.message })),
                        (Some(result), None) => serde_json::to_value(result).ok(),
                        (None, None) => None,
                    },
                    pictures: Vec::new(),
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
                if success == Some(false) {
                    finish = ItemStatus::Failed;
                }
                ItemBody::Tool {
                    name: tool,
                    server: namespace,
                    input: arguments,
                    output: content_items.and_then(|items| serde_json::to_value(items).ok()),
                    pictures: Vec::new(),
                }
            }
            Some(wire::ThreadItem::CollabAgentToolCall {
                tool,
                prompt,
                receiver_thread_ids,
                agents_states,
                status,
                ..
            }) => {
                if matches!(status, wire::CollabAgentToolCallStatus::Failed) {
                    finish = ItemStatus::Failed;
                }
                if tool == wire::CollabAgentTool::SpawnAgent {
                    spawned = receiver_thread_ids.clone();
                    title = prompt
                        .as_deref()
                        .and_then(|prompt| prompt.lines().find(|line| !line.trim().is_empty()))
                        .map(str::to_owned);
                    if completed && finish == ItemStatus::Completed {
                        finish = ItemStatus::Running;
                    }
                    ItemBody::Subagent {
                        subagent_id: native.clone(),
                        prompt: prompt.unwrap_or_default(),
                        progress: agents_states
                            .values()
                            .find_map(|state| state.message.clone()),
                        result: None,
                    }
                } else {
                    ItemBody::Tool {
                        name: collab_name(tool).to_owned(),
                        server: None,
                        input: json!({ "prompt": prompt, "receiverThreadIds": receiver_thread_ids }),
                        output: serde_json::to_value(agents_states).ok(),
                        pictures: Vec::new(),
                    }
                }
            }
            Some(wire::ThreadItem::WebSearch { query, action, .. }) => {
                let mut queries = vec![query];
                if let Some(wire::WebSearchAction::Search { queries: more, .. }) = action {
                    queries.extend(more.into_iter().flatten());
                }
                queries.retain(|query| !query.trim().is_empty());
                queries.dedup();
                ItemBody::Search {
                    kind: SearchKind::Web,
                    queries,
                    results: Vec::new(),
                }
            }
            Some(wire::ThreadItem::ImageView { path, .. }) => {
                ItemBody::FileRead { path, range: None }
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
            Some(wire::ThreadItem::Unknown) | None => {
                let Some(kind) = item["type"].as_str() else {
                    return Vec::new();
                };
                ItemBody::Tool {
                    name: kind.to_owned(),
                    server: None,
                    input: item.clone(),
                    output: None,
                    pictures: Vec::new(),
                }
            }
        };
        let is_plan = matches!(body, ItemBody::ProposedPlan { .. });
        let started = match &body {
            ItemBody::AssistantMessage { .. } => ItemBody::AssistantMessage {
                text: String::new(),
                streaming: true,
            },
            ItemBody::Reasoning { .. } => ItemBody::Reasoning {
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
        let (id, upsert) = turn.store.begin(
            started,
            Some(NativeRef::Strong(native.clone())),
            parent,
            now,
        );
        let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
        if let Some(first_child) = spawned.first().filter(|child| !child.is_empty()) {
            self.child_threads
                .insert(native.clone(), first_child.clone());
        }
        for child in spawned {
            self.children.insert(child, id.clone());
        }
        let Some(turn) = self.turn.as_mut() else {
            return out;
        };
        if title.is_some() {
            out.extend(
                turn.store
                    .update(&id, now, |item| item.title = title.clone()),
            );
        }
        let text_item = matches!(
            body,
            ItemBody::AssistantMessage { .. }
                | ItemBody::Reasoning { .. }
                | ItemBody::ProposedPlan { .. }
        );
        if !completed && text_item {
            return out;
        }
        let keep_text =
            streamed && matches!(body, ItemBody::Reasoning { ref text, .. } if text.is_empty());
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
        if !is_plan && finish == ItemStatus::Completed {
            out.extend(crate::engine::rich_items::emit_rich_items(
                &mut turn.store,
                &id,
                now,
                "codex",
            ));
        }
        if is_plan {
            out.extend(self.propose_plan(&id, &native, now));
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

    fn propose_plan(&mut self, item: &ItemId, native: &str, now: i64) -> Vec<EngineOutput> {
        let Some(request) = self.next_request(native) else {
            return Vec::new();
        };
        let Some(turn) = self.turn.as_mut() else {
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
        self.pending.insert(
            request.clone(),
            Pending::Plan {
                item: item.clone(),
                turn: turn.record.turn_id.clone(),
            },
        );
        out.extend(self.waiting(&request));
        out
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
        let turn_id = turn.record.turn_id.clone();
        let open = self
            .pending
            .iter()
            .find(|(_, pending)| !matches!(pending, Pending::Plan { turn, .. } if *turn != turn_id))
            .map(|(id, _)| id.clone());
        turn.record.waiting_on = open.clone();
        if open.is_none() {
            turn.record.status = TurnStatus::Running;
        }
        self.turn_record()
    }

    fn ask_context(&self, kind: RequestKind, rule: Option<String>) -> AskContext {
        AskContext {
            engine: EngineKind::Codex,
            thread: self.thread.clone(),
            channel: String::new(),
            member: String::new(),
            kind,
            rule,
            misty_tool: false,
        }
    }

    fn target_of(&self, item_id: Option<&str>) -> Option<ItemId> {
        let native = item_id?;
        let turn = self.turn.as_ref()?;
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
        let item = target.and_then(|id| self.turn.as_ref()?.store.get(id));
        ApprovalAction::codex(kind, params, item.map(|item| &item.body))
    }

    fn on_request(&mut self, id: &Value, method: &str, params: &Value, now: i64) -> Vec<Effect> {
        use wire::server_request as r;
        let native = native_key(id);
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
                (
                    Asked::Command,
                    "shell".to_owned(),
                    json!({ "command": command, "cwd": parsed.cwd, "reason": parsed.reason }),
                    command_rule(&parsed),
                    if command.is_empty() {
                        "Run a command".to_owned()
                    } else {
                        format!("Run {command}")
                    },
                    parsed.reason,
                )
            }
            RequestKind::FileChange => {
                let changes = item_id
                    .and_then(|native| {
                        let turn = self.turn.as_ref()?;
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
                (
                    Asked::FileChange,
                    "apply_patch".to_owned(),
                    json!({ "changes": changes, "grantRoot": grant_root }),
                    (!paths.is_empty() && grant_root.is_none())
                        .then(|| format!("apply_patch({})", paths.join(", "))),
                    match paths.as_slice() {
                        [] => "Change files".to_owned(),
                        [one] => format!("Change {one}"),
                        many => format!("Change {} files", many.len()),
                    },
                    params["reason"].as_str().map(str::to_owned),
                )
            }
            RequestKind::Permission => (
                Asked::Permissions,
                "permissions".to_owned(),
                json!({ "permissions": params["permissions"], "reason": params["reason"] }),
                None,
                "Allow more access".to_owned(),
                params["reason"].as_str().map(str::to_owned),
            ),
            _ => {
                let mode = params["mode"].as_str();
                let consent = crate::engine::claude::translate::consent_only(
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
        };
        if self
            .grants
            .find(&self.ask_context(kind, rule.clone()))
            .is_some()
        {
            return vec![Effect::Reply {
                id: id.clone(),
                result: approval_reply(&asking, &ApprovalDecision::AllowThread),
            }];
        }
        let Some(turn) = self.turn.as_ref() else {
            return vec![Effect::Reply {
                id: id.clone(),
                result: approval_reply(&asking, &ApprovalDecision::Deny),
            }];
        };
        let ask = GateAsk {
            engine: EngineKind::Codex,
            thread: self.thread.clone(),
            turn: turn.record.turn_id.clone(),
            kind,
            tool,
            input,
            rule,
            plan_approved: self.plan_approved,
        };
        self.asking.insert(native.clone(), asking);
        vec![Effect::Gate { native, ask }]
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
        let Some(request) = self.next_request(native) else {
            return vec![Effect::Reply {
                id: id.clone(),
                result: json!({ "answers": {} }),
            }];
        };
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let (item, upsert) = turn.store.begin(
            ItemBody::InputRequest {
                request_id: request.clone(),
                questions,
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
                id: id.clone(),
                ids,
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
        if verdict != GateVerdict::Ask {
            return vec![Effect::Reply {
                id: asking.id.clone(),
                result: gate_reply(&asking, &verdict),
            }];
        }
        let Some(request) = self.next_request(native) else {
            return vec![Effect::Reply {
                id: asking.id.clone(),
                result: approval_reply(&asking, &ApprovalDecision::Deny),
            }];
        };
        let Some(turn) = self.turn.as_mut() else {
            return Vec::new();
        };
        let (item, upsert) = turn.store.begin(
            ItemBody::ApprovalRequest {
                request_id: request.clone(),
                kind: asking.kind,
                prompt: asking.prompt.clone(),
                reason: asking.reason.clone(),
                options: Vec::new(),
                target_item: asking.target.clone(),
                action: Some(asking.action.clone()),
                answer: None,
            },
            Some(NativeRef::Strong(native.to_owned())),
            None,
            now,
        );
        let mut out: Vec<EngineOutput> = upsert.into_iter().collect();
        self.pending
            .insert(request.clone(), Pending::Approval { asking, item });
        self.natives.insert(native.to_owned(), request.clone());
        out.extend(self.waiting(&request));
        out.into_iter().map(Effect::Out).collect()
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
            (Pending::Approval { asking, item }, RequestAnswer::Approval(decision)) => {
                // Codex supplies file patches on a separate item. A later
                // upsert must not substitute a different patch after review.
                if decision.allows()
                    && asking.action
                        != self.review_action(asking.kind, &asking.params, asking.target.as_ref())
                {
                    return Err("the requested action changed");
                }
                out.push(Effect::Reply {
                    id: asking.id.clone(),
                    result: approval_reply(asking, &decision),
                });
                if let Some(grant) = self.grants.record(
                    &self.ask_context(asking.kind, asking.rule.clone()),
                    &decision,
                    now,
                ) {
                    if decision == ApprovalDecision::AllowAlways {
                        out.push(Effect::Granted(grant));
                    }
                }
                if decision == ApprovalDecision::Cancel {
                    self.set_stop(Stop::Cancel);
                }
                if let Some(note) = decision.note().filter(|note| !note.trim().is_empty()) {
                    out.push(Effect::Steer {
                        text: declined_message(Some(note)),
                    });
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
            (Pending::Question { id, ids, item }, RequestAnswer::Input(answers_value)) => {
                let result = answer_map(ids, &answers_value)?;
                out.push(Effect::Reply {
                    id: id.clone(),
                    result,
                });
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
            (Pending::Question { id, item, .. }, RequestAnswer::Approval(decision))
                if !decision.allows() =>
            {
                out.push(Effect::Reply {
                    id: id.clone(),
                    result: json!({ "answers": {} }),
                });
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
            (Pending::Plan { item, .. }, RequestAnswer::Plan(decision)) => {
                let review = match &decision {
                    PlanDecision::Approve => PlanReviewState::Approved {
                        by_user: Some(by.to_owned()),
                    },
                    PlanDecision::KeepPlanning { note } => PlanReviewState::KeepPlanning {
                        note: note.clone(),
                        by_user: Some(by.to_owned()),
                    },
                };
                let update = |store: &mut ItemStore| {
                    store.update(item, now, |item| {
                        if let ItemBody::ProposedPlan { review: kept, .. } = &mut item.body {
                            *kept = review.clone();
                        }
                        item.finish(ItemStatus::Completed, now);
                    })
                };
                let upsert = match self.turn.as_mut() {
                    Some(turn) if turn.store.get(item).is_some() => update(&mut turn.store),
                    _ => self.plan_turns.get_mut(request).and_then(update),
                };
                out.extend(upsert.map(Effect::Out));
                self.plan_turns.remove(request);
                let text = match &decision {
                    PlanDecision::Approve => EXECUTE_PLAN_PROMPT.to_owned(),
                    PlanDecision::KeepPlanning { note } => note
                        .clone()
                        .filter(|note| !note.trim().is_empty())
                        .unwrap_or_else(|| "Keep planning.".to_owned()),
                };
                if let Some(turn) = self
                    .turn
                    .as_mut()
                    .filter(|turn| turn.held.as_ref() == Some(request))
                {
                    turn.held = None;
                    turn.resume = true;
                    turn.record.status = TurnStatus::Running;
                    turn.record.waiting_on = None;
                    let sender = turn.record.sender.clone();
                    let (message, upsert) = turn.store.begin(
                        ItemBody::UserMessage {
                            text: text.clone(),
                            attachments: Vec::new(),
                            intent: InputIntent::QueuedTurn,
                            sender,
                        },
                        None,
                        None,
                        now,
                    );
                    out.extend(upsert.map(Effect::Out));
                    out.extend(
                        turn.store
                            .complete(&message, ItemStatus::Completed, now)
                            .map(Effect::Out),
                    );
                    out.push(Effect::Out(EngineOutput::TurnUpdated(turn.record.clone())));
                }
                out.push(Effect::PlanTurn {
                    text,
                    plan: decision != PlanDecision::Approve,
                });
            }
            _ => return Err("mismatch"),
        }
        self.pending.remove(request);
        self.natives.retain(|_, kept| kept != request);
        out.extend(self.resumed().map(Effect::Out));
        Ok(out)
    }

    fn on_turn_completed(&mut self, params: &Value, now: i64) -> Vec<EngineOutput> {
        let Some(mut turn) = self.turn.take() else {
            return Vec::new();
        };
        if let Some(native) = params["turn"]["id"].as_str() {
            turn.record.native.turn_id = Some(native.to_owned());
        }
        let status = parse::<wire::TurnStatus>(&params["turn"]["status"]);
        let error = parse::<wire::TurnError>(&params["turn"]["error"]);
        let outcome = match (status, turn.stop) {
            (Some(wire::TurnStatus::Completed), _) => TerminalOutcome::Completed,
            (_, Some(Stop::Cancel)) => TerminalOutcome::Cancelled,
            (_, Some(Stop::Interrupt | Stop::Force)) => TerminalOutcome::Interrupted,
            (Some(wire::TurnStatus::Interrupted), None) => TerminalOutcome::Interrupted,
            _ => TerminalOutcome::Failed {
                failure: error
                    .as_ref()
                    .map(|error| self.failure_of(error))
                    .or_else(|| turn.failure.clone())
                    .unwrap_or_else(|| {
                        Failure::new(FailureClass::ProviderError, "Codex reported a failed turn.")
                    }),
            },
        };
        let usage = turn.usage;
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
            .filter(|item| item.id != plan_item && !item.status.is_terminal())
            .map(|item| item.id.clone())
            .collect();
        for id in open {
            out.extend(turn.store.update(&id, now, |item| {
                item.settle(ItemStatus::Completed, now);
            }));
        }
        self.asking.clear();
        if usage.is_some() {
            turn.record.usage = usage;
        }
        turn.held = Some(request.clone());
        turn.record.status = TurnStatus::Waiting;
        turn.record.waiting_on = Some(request);
        out.push(EngineOutput::TurnUpdated(turn.record.clone()));
        self.turn = Some(turn);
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
        let ids: Vec<ItemId> = turn
            .store
            .items()
            .iter()
            .filter(|item| Some(&item.id) != plan_item.as_ref() && !item.status.is_terminal())
            .map(|item| item.id.clone())
            .collect();
        for id in ids {
            let status = outcome.item_status();
            out.extend(turn.store.update(&id, now, |item| {
                item.settle(status, now);
            }));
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
            self.natives.retain(|_, kept| *kept != id);
        }
        self.asking.clear();
        turn.record.status = outcome.turn_status();
        turn.record.ended_at_ms = Some(now);
        turn.record.waiting_on = None;
        if usage.is_some() {
            turn.record.usage = usage;
        }
        out.push(EngineOutput::TurnUpdated(turn.record.clone()));
        out.push(EngineOutput::Terminal(TurnTerminal {
            thread_id: self.thread.clone(),
            turn_id,
            outcome,
            disposition,
            prompt_dropped: false,
        }));
        if let Some(request) = kept_plan {
            self.plan_turns.insert(request, turn.store);
        }
        out
    }

    pub fn process_ended(&mut self, now: i64) -> Vec<EngineOutput> {
        self.asking.clear();
        let Some(turn) = self.turn.take() else {
            return Vec::new();
        };
        let outcome = match turn.stop {
            Some(Stop::Cancel) => TerminalOutcome::Cancelled,
            Some(Stop::Interrupt | Stop::Force) => TerminalOutcome::Interrupted,
            None => TerminalOutcome::Failed {
                failure: turn.failure.clone().unwrap_or_else(|| {
                    Failure::new(FailureClass::TransportError, STOPPED_BEFORE_ANSWER)
                }),
            },
        };
        self.finish(turn, outcome, Disposition::Broken, None, now)
    }

    pub fn failed_to_start(&mut self, message: &str, now: i64) -> Vec<EngineOutput> {
        let Some(turn) = self.turn.take() else {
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
