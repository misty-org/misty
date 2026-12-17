// Adapted from T3 Code (MIT, Copyright (c) 2026 T3 Tools Inc.), packages/contracts/src/orchestrationV2.ts. Changed by Misty.
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::approvals::{ApprovalAnswer, ApprovalOption, RequestKind};
use crate::ids::{ItemId, NativeRef, RequestId, ThreadId, TurnId};
use crate::output::{Failure, Retry};
use crate::redact::keep_tail;

pub const COMMAND_OUTPUT_CAP: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    Pending,
    Running,
    Waiting,
    Completed,
    Failed,
    Cancelled,
    Interrupted,
}

impl ItemStatus {
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Failed | Self::Cancelled | Self::Interrupted
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputIntent {
    TurnStart,
    QueuedTurn,
    Steer,
    PromotedQueuedToSteer,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub name: String,
    pub mime: Option<String>,
    pub path: Option<String>,
    #[serde(skip)]
    pub data: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PlanReviewState {
    Draft,
    Waiting {
        #[serde(rename = "requestId", alias = "request_id")]
        request_id: RequestId,
    },
    Approved {
        #[serde(rename = "byUser", alias = "by_user")]
        by_user: Option<String>,
    },
    KeepPlanning {
        note: Option<String>,
        #[serde(rename = "byUser", alias = "by_user")]
        by_user: Option<String>,
    },
    Superseded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TodoStatus {
    Pending,
    Running,
    Waiting,
    Completed,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TodoStep {
    pub id: String,
    pub text: String,
    pub status: TodoStatus,
    pub note: Option<String>,
    pub depth: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileChangeKind {
    Add,
    Update,
    Delete,
    Move,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChangeDetail {
    pub path: String,
    pub kind: FileChangeKind,
    pub move_to: Option<String>,
    pub diff: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchKind {
    Files,
    Web,
    Grep,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub title: Option<String>,
    pub location: String,
    pub snippet: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionOption {
    pub id: Option<String>,
    pub label: String,
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub id: String,
    pub header: Option<String>,
    pub question: String,
    pub options: Vec<QuestionOption>,
    pub multiple: bool,
    pub free_text: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckpointFile {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeLevel {
    Info,
    Warning,
    Error,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum ItemBody {
    UserMessage {
        text: String,
        attachments: Vec<Attachment>,
        intent: InputIntent,
        sender: Option<String>,
    },
    AssistantMessage {
        text: String,
        streaming: bool,
    },
    Reasoning {
        text: String,
        streaming: bool,
    },
    ProposedPlan {
        plan_id: String,
        markdown: String,
        streaming: bool,
        review: PlanReviewState,
    },
    TodoList {
        steps: Vec<TodoStep>,
        explanation: Option<String>,
    },
    Command {
        command: String,
        cwd: Option<String>,
        output: Option<String>,
        output_truncated: bool,
        exit_code: Option<i32>,
        failed_output: bool,
    },
    FileChange {
        path: String,
        changes: Vec<FileChangeDetail>,
        additions: Option<u32>,
        deletions: Option<u32>,
        diff: Option<String>,
    },
    FileRead {
        path: String,
        range: Option<(u32, u32)>,
    },
    Search {
        kind: SearchKind,
        queries: Vec<String>,
        results: Vec<SearchResult>,
    },
    Tool {
        name: String,
        server: Option<String>,
        input: Value,
        output: Option<Value>,
        pictures: Vec<String>,
    },
    ApprovalRequest {
        request_id: RequestId,
        kind: RequestKind,
        prompt: String,
        reason: Option<String>,
        options: Vec<ApprovalOption>,
        target_item: Option<ItemId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action: Option<crate::approval_action::ApprovalAction>,
        answer: Option<ApprovalAnswer>,
    },
    InputRequest {
        request_id: RequestId,
        questions: Vec<Question>,
        answers: Option<Value>,
        by_user: Option<String>,
    },
    Checkpoint {
        checkpoint_id: String,
        files: Vec<CheckpointFile>,
    },
    Compaction {
        before_tokens: Option<u64>,
        after_tokens: Option<u64>,
        summary: Option<String>,
    },
    Subagent {
        subagent_id: String,
        prompt: String,
        progress: Option<String>,
        result: Option<String>,
    },
    InterruptRequest {
        by_user: String,
        unresponsive_at_ms: Option<i64>,
    },
    InterruptResult {
        message: String,
    },
    Notice {
        level: NoticeLevel,
        message: String,
    },
    Error {
        failure: Failure,
        retry: Option<Retry>,
    },
    HtmlRender {
        html: String,
        title: Option<String>,
        height: Option<u32>,
    },
    McpApp {
        server: String,
        app_uri: String,
        tool_name: String,
        state: Value,
    },
    SecretCard {
        reference: String,
        provider: String,
        label: String,
        redacted: bool,
    },
    Citation {
        source_id: String,
        quote: String,
        location: Option<String>,
    },
    Handoff {
        from_engine: String,
        to_engine: String,
        summary: String,
        context_tokens: Option<u64>,
    },
}

impl ItemBody {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::UserMessage { .. } => "user_message",
            Self::AssistantMessage { .. } => "assistant_message",
            Self::Reasoning { .. } => "reasoning",
            Self::ProposedPlan { .. } => "proposed_plan",
            Self::TodoList { .. } => "todo_list",
            Self::Command { .. } => "command",
            Self::FileChange { .. } => "file_change",
            Self::FileRead { .. } => "file_read",
            Self::Search { .. } => "search",
            Self::Tool { .. } => "tool",
            Self::ApprovalRequest { .. } => "approval_request",
            Self::InputRequest { .. } => "input_request",
            Self::Checkpoint { .. } => "checkpoint",
            Self::Compaction { .. } => "compaction",
            Self::Subagent { .. } => "subagent",
            Self::InterruptRequest { .. } => "interrupt_request",
            Self::InterruptResult { .. } => "interrupt_result",
            Self::Notice { .. } => "notice",
            Self::Error { .. } => "error",
            Self::HtmlRender { .. } => "html_render",
            Self::McpApp { .. } => "mcp_app",
            Self::SecretCard { .. } => "secret_card",
            Self::Citation { .. } => "citation",
            Self::Handoff { .. } => "handoff",
        }
    }

    pub fn is_request(&self) -> bool {
        matches!(
            self,
            Self::ApprovalRequest { .. } | Self::InputRequest { .. }
        )
    }

    pub fn request_id(&self) -> Option<&RequestId> {
        match self {
            Self::ApprovalRequest { request_id, .. } | Self::InputRequest { request_id, .. } => {
                Some(request_id)
            }
            _ => None,
        }
    }

    fn stop_streaming(&mut self) {
        match self {
            Self::AssistantMessage { streaming, .. }
            | Self::Reasoning { streaming, .. }
            | Self::ProposedPlan { streaming, .. } => *streaming = false,
            _ => {}
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: ItemId,
    pub thread_id: ThreadId,
    pub turn_id: TurnId,
    pub parent_id: Option<ItemId>,
    pub ordinal: u32,
    pub status: ItemStatus,
    pub title: Option<String>,
    pub started_at_ms: Option<i64>,
    pub completed_at_ms: Option<i64>,
    pub native: Option<NativeRef>,
    #[serde(flatten)]
    pub body: ItemBody,
}

impl Item {
    pub fn new(
        id: ItemId,
        thread_id: ThreadId,
        turn_id: TurnId,
        ordinal: u32,
        body: ItemBody,
    ) -> Self {
        let status = if body.is_request() {
            ItemStatus::Waiting
        } else {
            ItemStatus::Running
        };
        Self {
            id,
            thread_id,
            turn_id,
            parent_id: None,
            ordinal,
            status,
            title: None,
            started_at_ms: None,
            completed_at_ms: None,
            native: None,
            body,
        }
    }

    pub fn kind(&self) -> &'static str {
        self.body.kind()
    }

    pub fn finish(&mut self, status: ItemStatus, now_ms: i64) {
        self.status = status;
        if status.is_terminal() {
            self.body.stop_streaming();
            self.completed_at_ms.get_or_insert(now_ms);
        }
    }

    pub fn settle(&mut self, outcome: ItemStatus, now_ms: i64) -> bool {
        if self.status.is_terminal() {
            return false;
        }
        let status = if self.body.is_request() {
            ItemStatus::Cancelled
        } else {
            outcome
        };
        self.finish(status, now_ms);
        true
    }

    pub fn push_output(&mut self, chunk: &str) {
        if let ItemBody::Command {
            output,
            output_truncated,
            ..
        } = &mut self.body
        {
            let mut text = output.take().unwrap_or_default();
            text.push_str(chunk);
            let (tail, cut) = keep_tail(&text, COMMAND_OUTPUT_CAP);
            *output_truncated |= cut;
            *output = Some(tail.to_owned());
        }
    }

    pub fn push_text(&mut self, chunk: &str) {
        match &mut self.body {
            ItemBody::AssistantMessage { text, .. } | ItemBody::Reasoning { text, .. } => {
                text.push_str(chunk)
            }
            ItemBody::ProposedPlan { markdown, .. } => markdown.push_str(chunk),
            ItemBody::Command { .. } => self.push_output(chunk),
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "items_tests.rs"]
mod tests;
