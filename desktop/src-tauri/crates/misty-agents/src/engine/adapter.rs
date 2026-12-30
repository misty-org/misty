use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::engine::approvals::ApprovalDecision;
use crate::engine::capabilities::Capabilities;
use crate::engine::engine::EngineKind;
use crate::engine::ids::{RequestId, ThreadId, TurnId};
use crate::engine::items::{Attachment, InputIntent, Item};
use crate::engine::modes::{InteractionMode, MistyMode, ModeSupport, RuntimeMode};
use crate::engine::output::OutputSink;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeSession {
    pub session_id: String,
    pub last_turn: Option<String>,
    pub last_message: Option<String>,
    #[serde(default)]
    pub fork: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    pub model: Option<String>,
    pub effort: Option<String>,
    pub service_tier: Option<String>,
}

pub const DEFAULT_SENTINEL: &str = "Default";

fn real_choice(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case(DEFAULT_SENTINEL))
}

impl Selection {
    pub fn new(
        model: Option<String>,
        effort: Option<String>,
        service_tier: Option<String>,
    ) -> Self {
        Self {
            model: real_choice(model),
            effort: real_choice(effort),
            service_tier: real_choice(service_tier),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimePolicy {
    pub runtime: RuntimeMode,
    pub interaction: InteractionMode,
    pub sandboxed: bool,
}

impl RuntimePolicy {
    pub fn of(mode: MistyMode, sandboxed: bool) -> Self {
        Self {
            runtime: mode.runtime(),
            interaction: mode.interaction(),
            sandboxed,
        }
    }

    pub fn mode(&self) -> MistyMode {
        MistyMode::of(self.runtime, self.interaction)
    }
}

#[derive(Clone, Debug)]
pub struct OpenSession {
    pub thread: ThreadId,
    pub folder: PathBuf,
    pub extra_dirs: Vec<PathBuf>,
    pub binary: PathBuf,
    pub env: Vec<(OsString, OsString)>,
    pub resume: Option<NativeSession>,
    pub selection: Selection,
    pub policy: RuntimePolicy,
    pub mcp: Value,
    pub system: Option<String>,
    pub budget_usd: Option<f64>,
    pub args: Vec<OsString>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnInput {
    pub turn: TurnId,
    pub text: String,
    pub attachments: Vec<Attachment>,
    pub sender: String,
    pub intent: InputIntent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteerInput {
    pub turn: TurnId,
    pub text: String,
    pub attachments: Vec<Attachment>,
    pub sender: String,
    pub client_message_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "target",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum RollbackTarget {
    ThreadStart,
    BeforeTurn {
        turn: TurnId,
        native_turn: Option<String>,
        native_message: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForkInput {
    pub at: Option<TurnId>,
    pub native_turn: Option<String>,
    pub target_thread: ThreadId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_folder: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "plan", rename_all = "snake_case")]
pub enum PlanDecision {
    Approve,
    KeepPlanning { note: Option<String> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "answer", rename_all = "snake_case")]
pub enum RequestAnswer {
    Approval(ApprovalDecision),
    Input(Value),
    Plan(PlanDecision),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub native: Option<NativeSession>,
    pub native_turns: Vec<String>,
    pub items: Vec<Item>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Applied {
    Now,
    NextTurn,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdapterError {
    Unsupported(&'static str),
    ThreadInUse,
    SessionStopped,
    UnknownRequest(RequestId),
    TurnStart {
        refused_before_prompt: bool,
        message: String,
    },
    Rollback(String),
    Transport(String),
    Protocol(String),
}

impl fmt::Display for AdapterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(what) => write!(f, "This engine can't {what}."),
            Self::ThreadInUse => f.write_str("This thread already has a turn running."),
            Self::SessionStopped => f.write_str("The engine's session has stopped."),
            Self::UnknownRequest(id) => write!(f, "Nothing is waiting for an answer as {id}."),
            Self::TurnStart { message, .. } => write!(f, "The turn couldn't start: {message}"),
            Self::Rollback(message) => write!(f, "The thread couldn't be set back: {message}"),
            Self::Transport(message) => write!(f, "The engine stopped answering: {message}"),
            Self::Protocol(message) => write!(f, "The engine sent something unexpected: {message}"),
        }
    }
}

impl std::error::Error for AdapterError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SteerError {
    Unsupported,
    Declined(String),
    NotActive,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InterruptError {
    Timeout,
    NotActive,
    Transport(String),
}

pub trait EngineAdapter: Send + Sync {
    fn engine(&self) -> EngineKind;
    fn static_capabilities(&self) -> Capabilities;
    fn modes(&self, caps: &Capabilities, sandboxed: bool) -> ModeSupport;
    fn needs_own_turn(&self, text: &str) -> bool;
    fn open_session<'a>(
        &'a self,
        input: OpenSession,
        out: OutputSink,
    ) -> BoxFuture<'a, Result<Box<dyn EngineSession>, AdapterError>>;
}

pub trait EngineSession: Send {
    fn capabilities(&self) -> &Capabilities;
    fn start_turn(&mut self, input: TurnInput) -> BoxFuture<'_, Result<(), AdapterError>>;
    fn steer(&mut self, input: SteerInput) -> BoxFuture<'_, Result<(), SteerError>>;
    fn interrupt(&mut self, turn: TurnId) -> BoxFuture<'_, Result<(), InterruptError>>;
    fn force_stop(&mut self) -> BoxFuture<'_, ()>;
    fn answer(
        &mut self,
        request: RequestId,
        answer: RequestAnswer,
    ) -> BoxFuture<'_, Result<(), AdapterError>>;
    fn rollback(&mut self, target: RollbackTarget)
        -> BoxFuture<'_, Result<Snapshot, AdapterError>>;
    fn fork(&mut self, input: ForkInput) -> BoxFuture<'_, Result<NativeSession, AdapterError>>;
    fn read_snapshot(&mut self) -> BoxFuture<'_, Result<Snapshot, AdapterError>>;
    fn set_mode(&mut self, policy: RuntimePolicy) -> BoxFuture<'_, Result<Applied, AdapterError>>;
    fn set_selection(
        &mut self,
        selection: Selection,
    ) -> BoxFuture<'_, Result<Applied, AdapterError>>;
    fn background_pending(&self) -> u32;
    fn close(self: Box<Self>) -> BoxFuture<'static, ()>;
}

#[cfg(test)]
#[path = "adapter_tests.rs"]
mod tests;
