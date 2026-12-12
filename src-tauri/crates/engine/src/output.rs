// Adapted from T3 Code (MIT, Copyright (c) 2026 T3 Tools Inc.), packages/provider-core/src/server/ProviderAdapter.ts and packages/contracts/src/orchestrationV2.ts. Changed by Misty.
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::ids::{ItemId, RequestId, ThreadId, TurnId};
use crate::items::Item;
use crate::modes::{InteractionMode, RuntimeMode};
use crate::redact::{clip, redact_secrets};
use crate::usage::{LimitWindow, TokenUsage};

pub const FAILURE_MESSAGE_CAP: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureClass {
    UsageLimit,
    CapReached,
    ProviderError,
    TransportError,
    PermissionError,
    ValidationError,
    SignInNeeded,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Failure {
    pub class: FailureClass,
    pub message: String,
    pub code: Option<String>,
    pub retryable: Option<bool>,
    pub reset_at_ms: Option<i64>,
}

impl Failure {
    pub fn new(class: FailureClass, message: &str) -> Self {
        Self {
            class,
            message: clip(&redact_secrets(message), FAILURE_MESSAGE_CAP),
            code: None,
            retryable: None,
            reset_at_ms: None,
        }
    }

    pub fn usage_limit(message: &str, reset_at_ms: Option<i64>) -> Self {
        Self {
            retryable: Some(true),
            reset_at_ms,
            ..Self::new(FailureClass::UsageLimit, message)
        }
    }

    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Retry {
    pub attempt: u32,
    pub max_attempts: Option<u32>,
    pub at_ms: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeltaField {
    Text,
    Reasoning,
    Output,
    PlanMarkdown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDelta {
    pub item_id: ItemId,
    pub field: DeltaField,
    pub chunk: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupPhase {
    Starting,
    Ready,
    Closed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRecord {
    pub thread_id: ThreadId,
    pub native_session_id: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub phase: StartupPhase,
    pub runtime: Option<RuntimeMode>,
    pub interaction: Option<InteractionMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp: Option<McpReport>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerStatus {
    pub name: String,
    pub status: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpReport {
    pub servers: Vec<McpServerStatus>,
    pub tools: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnStatus {
    Starting,
    Running,
    Waiting,
    Completed,
    Interrupted,
    Cancelled,
    Failed,
}

impl TurnStatus {
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Interrupted | Self::Cancelled | Self::Failed
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeTurn {
    pub turn_id: Option<String>,
    pub message_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnRecord {
    pub thread_id: ThreadId,
    pub turn_id: TurnId,
    pub status: TurnStatus,
    pub sender: Option<String>,
    pub native: NativeTurn,
    pub started_at_ms: Option<i64>,
    pub ended_at_ms: Option<i64>,
    pub waiting_on: Option<RequestId>,
    pub usage: Option<TokenUsage>,
}

impl TurnRecord {
    pub fn new(thread_id: ThreadId, turn_id: TurnId, sender: Option<String>) -> Self {
        Self {
            thread_id,
            turn_id,
            status: TurnStatus::Starting,
            sender,
            native: NativeTurn::default(),
            started_at_ms: None,
            ended_at_ms: None,
            waiting_on: None,
            usage: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SteerStatus {
    Pending,
    Completed,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    Reusable,
    Broken,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum TerminalOutcome {
    Completed,
    Interrupted,
    Cancelled,
    Failed { failure: Failure },
}

impl TerminalOutcome {
    pub fn turn_status(&self) -> TurnStatus {
        match self {
            Self::Completed => TurnStatus::Completed,
            Self::Interrupted => TurnStatus::Interrupted,
            Self::Cancelled => TurnStatus::Cancelled,
            Self::Failed { .. } => TurnStatus::Failed,
        }
    }

    pub fn item_status(&self) -> crate::items::ItemStatus {
        use crate::items::ItemStatus;
        match self {
            Self::Completed => ItemStatus::Completed,
            Self::Interrupted => ItemStatus::Interrupted,
            Self::Cancelled => ItemStatus::Cancelled,
            Self::Failed { .. } => ItemStatus::Failed,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnTerminal {
    pub thread_id: ThreadId,
    pub turn_id: TurnId,
    #[serde(flatten)]
    pub outcome: TerminalOutcome,
    pub disposition: Disposition,
    pub prompt_dropped: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum EngineOutput {
    SessionUpdated(SessionRecord),
    TurnUpdated(TurnRecord),
    ItemUpserted(Box<Item>),
    ItemDelta(ItemDelta),
    SteerUpdated {
        #[serde(rename = "messageItem")]
        message_item: ItemId,
        status: SteerStatus,
    },
    UsageUpdated(TokenUsage),
    LimitsUpdated(Vec<LimitWindow>),
    BackgroundWork {
        pending: u32,
    },
    Terminal(TurnTerminal),
}

impl EngineOutput {
    pub fn upserted(item: &Item) -> Self {
        Self::ItemUpserted(Box::new(item.clone()))
    }

    pub fn item(&self) -> Option<&Item> {
        match self {
            Self::ItemUpserted(item) => Some(item),
            _ => None,
        }
    }
}

pub type OutputSink = Arc<dyn Fn(EngineOutput) + Send + Sync>;

#[cfg(test)]
#[path = "output_tests.rs"]
mod tests;
