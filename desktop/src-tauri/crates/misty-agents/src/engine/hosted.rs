use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::engine::acp::{AcpAdapter, AcpSession};
use crate::engine::adapter::{
    EngineSession, ForkInput, NativeSession, OpenSession, RequestAnswer, RollbackTarget,
    RuntimePolicy, Selection, TurnInput,
};
use crate::engine::bot_lockdown::BotLockdownConfig;
use crate::engine::claude::{ClaudeAdapter, ClaudeSession};
use crate::engine::codex::protocol::CodexGoalStatus;
use crate::engine::codex::{CodexAdapter, CodexSession};
use crate::engine::engine::EngineKind;
use crate::engine::gate::SharedGate;
use crate::engine::ids::{RequestId, ThreadId, TurnId};
use crate::engine::jsonl::{JsonlAdapter, JsonlProtocol, JsonlSession};
use crate::engine::output::OutputSink;
use crate::engine::redact::{keep_tail, redact_secrets};
use crate::engine::transport::Spawner;
use crate::engine::turn_runner::{
    Caps, RunnerConfig, RunnerCore, SendOutcome, StopOutcome, TurnRunner, Waker,
};
use misty_core::clock::now_ms;

const OUTPUT_TAIL_CAP: usize = 8 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireProtocol {
    #[default]
    Auto,
    Acp,
    StreamJson,
    PiRpc,
    GenericJsonl,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostedSpec {
    pub engine: EngineKind,
    pub thread: ThreadId,
    pub folder: PathBuf,
    #[serde(default)]
    pub extra_dirs: Vec<PathBuf>,
    pub binary: PathBuf,
    #[serde(default)]
    pub env: Vec<(String, String)>,
    #[serde(default)]
    pub resume: Option<NativeSession>,
    #[serde(default)]
    pub selection: Selection,
    pub policy: RuntimePolicy,
    #[serde(default)]
    pub mcp: Value,
    #[serde(default)]
    pub system: Option<String>,
    #[serde(default)]
    pub budget_usd: Option<f64>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub reported_modes: Vec<String>,
    #[serde(default)]
    pub thread_config: Value,
    #[serde(default)]
    pub writable: Vec<PathBuf>,
    #[serde(default)]
    pub observe: Vec<String>,
    #[serde(default)]
    pub caps: Caps,
    #[serde(default)]
    pub interrupt_timeout_ms: Option<u64>,
}

impl HostedSpec {
    pub fn open_session(&self) -> OpenSession {
        OpenSession {
            thread: self.thread.clone(),
            folder: self.folder.clone(),
            extra_dirs: self.extra_dirs.clone(),
            binary: self.binary.clone(),
            env: self
                .env
                .iter()
                .map(|(key, value)| (OsString::from(key), OsString::from(value)))
                .collect(),
            resume: self.resume.clone(),
            selection: self.selection.clone(),
            policy: self.policy.clone(),
            mcp: self.mcp.clone(),
            system: self.system.clone(),
            budget_usd: self.budget_usd,
            args: self.args.iter().map(OsString::from).collect(),
        }
    }

    pub fn runner_config(&self) -> RunnerConfig {
        let mut config = RunnerConfig::new(self.thread.clone(), self.engine);
        config.caps = self.caps;
        config.same_owner_control = self.thread_config["same_owner_control"] == true
            || BotLockdownConfig::from_thread_config(&self.thread_config).is_some();
        config
    }

    fn interrupt_timeout(&self) -> Option<Duration> {
        self.interrupt_timeout_ms.map(Duration::from_millis)
    }

    pub fn wire_protocol(&self) -> WireProtocol {
        // Never bypass Gemini's supervised ACP handshake via a thread protocol hint.
        if self.engine == EngineKind::GEMINI {
            return WireProtocol::Acp;
        }
        // Pi speaks only its own protocol.
        if self.engine == EngineKind::PI {
            return WireProtocol::PiRpc;
        }
        if self.engine == EngineKind::AMP {
            return WireProtocol::StreamJson;
        }
        match self.thread_config["protocol"].as_str() {
            Some("acp") => WireProtocol::Acp,
            Some("stream_json") | Some("stream-json") => WireProtocol::StreamJson,
            Some("pi_rpc") | Some("pi-rpc") => WireProtocol::PiRpc,
            Some("generic_jsonl") | Some("generic-jsonl") | Some("jsonl") => {
                WireProtocol::GenericJsonl
            }
            _ => WireProtocol::Auto,
        }
    }

    pub fn resolved_jsonl_protocol(&self) -> Option<JsonlProtocol> {
        match self.wire_protocol() {
            WireProtocol::StreamJson => Some(JsonlProtocol::StreamJson),
            WireProtocol::PiRpc => Some(JsonlProtocol::PiRpc),
            WireProtocol::GenericJsonl => Some(JsonlProtocol::GenericJsonl),
            WireProtocol::Acp => None,
            WireProtocol::Auto => {
                let has_stream_json = self
                    .args
                    .windows(2)
                    .any(|w| w[0] == "--output-format" && w[1] == "stream-json")
                    || self.args.iter().any(|a| a == "--output-format=stream-json");
                if has_stream_json {
                    return Some(JsonlProtocol::StreamJson);
                }
                let has_pi_rpc = self
                    .args
                    .windows(2)
                    .any(|w| w[0] == "--mode" && w[1] == "rpc")
                    || self.args.iter().any(|a| a == "--mode=rpc");
                if has_pi_rpc {
                    return Some(JsonlProtocol::PiRpc);
                }
                None
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "call",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum Call {
    ContextUsage,
    StopTask {
        task: String,
    },
    Running,
    Background,
    Rollback {
        target: RollbackTarget,
    },
    Fork {
        input: ForkInput,
    },
    CodexGoalGet {
        #[serde(default)]
        refresh: bool,
    },
    CodexGoalSet {
        objective: String,
        #[serde(default)]
        token_budget: Option<u64>,
        #[serde(default)]
        status: Option<String>,
    },
    CodexGoalPause,
    CodexGoalResume,
    CodexGoalClear,
    BackgroundSnapshot,
    StopBackground {
        id: String,
        #[serde(default)]
        kind: Option<String>,
    },
    StopAllBackground,
    CancelScheduledJob {
        id: String,
    },
    SubagentSession {
        subagent_id: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackedBackgroundTask {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<String>,
    /// `"command"`, `"monitor"`, `"subagent"`, or `"task"`.
    pub kind: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// `"running"`, `"completed"`, `"failed"`, or `"stopped"`.
    pub status: String,
    #[serde(default)]
    pub output_tail: String,
    pub started_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_session_id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackedScheduledJob {
    pub id: String,
    pub cron: String,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub recurring: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    pub created_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run_at_ms: Option<i64>,
    /// `"active"` or `"cancelled"`.
    pub status: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackedSubagentSession {
    pub subagent_id: String,
    pub session_id: String,
    pub engine: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostedBackgroundSnapshot {
    pub engine: String,
    pub tasks: Vec<TrackedBackgroundTask>,
    pub scheduled_jobs: Vec<TrackedScheduledJob>,
    pub subagent_sessions: HashMap<String, TrackedSubagentSession>,
}

pub fn frame_keys(frame: &Value) -> Vec<String> {
    let mut keys = Vec::new();
    if let Some(kind) = frame["type"].as_str() {
        keys.push(kind.to_owned());
        if let Some(subtype) = frame["subtype"].as_str() {
            keys.push(format!("{kind}/{subtype}"));
        }
    }
    if let Some(method) = frame["method"].as_str() {
        keys.push(method.to_owned());
        let params = &frame["params"];
        let update = params.get("update").unwrap_or(params);
        if let Some(kind) = update["sessionUpdate"].as_str() {
            keys.push(format!("{method}:{kind}"));
        }
    }
    keys
}

pub fn observes(wanted: &[String], frame: &Value) -> bool {
    !wanted.is_empty()
        && frame_keys(frame)
            .iter()
            .any(|key| wanted.iter().any(|want| want == key))
}

pub fn skills_wanted(text: &str) -> Vec<&str> {
    text.split(char::is_whitespace)
        .filter_map(|word| word.strip_prefix('$'))
        .map(|word| word.trim_end_matches([',', '.', ';', ')', '!', '?']))
        .filter(|word| !word.is_empty())
        .collect()
}

pub type FrameSink = Arc<dyn Fn(&Value) + Send + Sync>;

pub struct Hooks {
    pub spawner: Arc<dyn Spawner>,
    pub gate: SharedGate,
    pub frames: Option<FrameSink>,
    pub out: OutputSink,
    pub waker: Option<Waker>,
}

pub trait Driver: Send + Sync {
    fn send(
        &self,
        input: TurnInput,
        client_message_id: String,
    ) -> BoxFuture<'static, Result<SendOutcome, String>>;
    fn stop(&self, by: String, escalate: bool) -> BoxFuture<'static, StopOutcome>;
    fn force_stop(&self, by: String) -> BoxFuture<'static, StopOutcome>;
    fn answer(
        &self,
        request: RequestId,
        answer: RequestAnswer,
        by: String,
    ) -> BoxFuture<'static, Result<(), String>>;
    fn call(&self, call: Call) -> BoxFuture<'static, Result<Value, String>>;
    fn close(&self) -> BoxFuture<'static, ()>;
    fn open_turn(&self) -> Option<TurnId>;
    fn native_session(&self) -> Option<String>;
    fn set_skills(&self, skills: Vec<(String, String)>);
    fn set_waker(&self, waker: Option<Waker>);
    fn core(&self) -> Arc<RunnerCore>;
}

trait Session: EngineSession + Clone + Sync + 'static {
    fn open_turn(&self) -> Option<TurnId>;
    fn native_session(&self) -> Option<String>;
    fn answer_by(
        &self,
        request: RequestId,
        answer: RequestAnswer,
        by: String,
    ) -> BoxFuture<'static, Result<(), String>>;
    fn call(&self, call: Call) -> BoxFuture<'static, Result<Value, String>>;
}

impl Session for ClaudeSession {
    fn open_turn(&self) -> Option<TurnId> {
        ClaudeSession::open_turn(self)
    }

    fn native_session(&self) -> Option<String> {
        ClaudeSession::native_session(self)
    }

    fn answer_by(
        &self,
        request: RequestId,
        answer: RequestAnswer,
        by: String,
    ) -> BoxFuture<'static, Result<(), String>> {
        let session = self.clone();
        Box::pin(async move {
            session
                .answer_by(request, answer, &by)
                .await
                .map_err(|error| error.to_string())
        })
    }

    fn call(&self, call: Call) -> BoxFuture<'static, Result<Value, String>> {
        let mut session = self.clone();
        Box::pin(async move {
            match call {
                Call::ContextUsage => Ok(session.context_usage().await.unwrap_or(Value::Null)),
                Call::StopTask { task } => session.stop_task(&task).await.map(|()| Value::Null),
                Call::Running => Ok(Value::Bool(session.running().await)),
                Call::Background => Ok(Value::from(session.background_pending())),
                Call::Rollback { target } => {
                    let snapshot = session
                        .rollback(target)
                        .await
                        .map_err(|error| error.to_string())?;
                    serde_json::to_value(snapshot).map_err(|error| error.to_string())
                }
                Call::Fork { input } => {
                    let native = session
                        .fork(input)
                        .await
                        .map_err(|error| error.to_string())?;
                    serde_json::to_value(native).map_err(|error| error.to_string())
                }
                Call::StopBackground { id, .. } => {
                    session.stop_task(&id).await.map(|()| Value::Null)
                }
                Call::BackgroundSnapshot => Ok(Value::Null),
                Call::StopAllBackground => Ok(Value::Null),
                Call::CancelScheduledJob { id } => {
                    let _ = session.stop_task(&id).await;
                    Ok(json!({ "cancelled": true }))
                }
                Call::SubagentSession { .. } => Ok(Value::Null),
                Call::CodexGoalGet { .. }
                | Call::CodexGoalSet { .. }
                | Call::CodexGoalPause
                | Call::CodexGoalResume
                | Call::CodexGoalClear => Err("Goals are only supported in Codex chats.".into()),
            }
        })
    }
}

impl Session for CodexSession {
    fn open_turn(&self) -> Option<TurnId> {
        CodexSession::open_turn(self)
    }

    fn native_session(&self) -> Option<String> {
        CodexSession::native_session(self)
    }

    fn answer_by(
        &self,
        request: RequestId,
        answer: RequestAnswer,
        by: String,
    ) -> BoxFuture<'static, Result<(), String>> {
        let session = self.clone();
        Box::pin(async move {
            session
                .answer_by(request, answer, &by)
                .await
                .map_err(|error| error.to_string())
        })
    }

    fn call(&self, call: Call) -> BoxFuture<'static, Result<Value, String>> {
        let mut session = self.clone();
        Box::pin(async move {
            match call {
                Call::Rollback { target } => {
                    let snapshot = session
                        .rollback(target)
                        .await
                        .map_err(|error| error.to_string())?;
                    serde_json::to_value(snapshot).map_err(|error| error.to_string())
                }
                Call::Fork { input } => {
                    let native = session
                        .fork(input)
                        .await
                        .map_err(|error| error.to_string())?;
                    serde_json::to_value(native).map_err(|error| error.to_string())
                }
                Call::CodexGoalGet { refresh } => {
                    let goal = session.goal_get(refresh).await?;
                    serde_json::to_value(goal).map_err(|error| error.to_string())
                }
                Call::CodexGoalSet {
                    objective,
                    token_budget,
                    status,
                } => {
                    let parsed_status = status.as_deref().and_then(CodexGoalStatus::from_wire);
                    let goal = session
                        .goal_set(objective, token_budget, parsed_status)
                        .await?;
                    serde_json::to_value(goal).map_err(|error| error.to_string())
                }
                Call::CodexGoalPause => {
                    let goal = session.goal_pause().await?;
                    serde_json::to_value(goal).map_err(|error| error.to_string())
                }
                Call::CodexGoalResume => {
                    let goal = session.goal_resume().await?;
                    serde_json::to_value(goal).map_err(|error| error.to_string())
                }
                Call::CodexGoalClear => {
                    session.goal_clear().await?;
                    Ok(Value::Null)
                }
                Call::BackgroundSnapshot => {
                    let terminals = session.list_background_terminals().await;
                    let subagent_threads = session.all_subagent_threads();
                    Ok(json!({
                        "terminals": terminals,
                        "subagentThreads": subagent_threads,
                    }))
                }
                Call::StopBackground { id, .. } => {
                    session.terminate_background_terminal(&id).await?;
                    Ok(Value::Null)
                }
                Call::StopAllBackground => {
                    session.clean_background_terminals().await?;
                    Ok(Value::Null)
                }
                Call::SubagentSession { subagent_id } => {
                    let found = session.subagent_thread_id(&subagent_id).map(|session_id| {
                        TrackedSubagentSession {
                            subagent_id,
                            session_id,
                            engine: "codex".into(),
                            prompt: None,
                            summary: None,
                        }
                    });
                    serde_json::to_value(found).map_err(|error| error.to_string())
                }
                other => generic_call(other, session.running().await, session.background_pending()),
            }
        })
    }
}

impl Session for AcpSession {
    fn open_turn(&self) -> Option<TurnId> {
        AcpSession::open_turn(self)
    }

    fn native_session(&self) -> Option<String> {
        AcpSession::native_session(self)
    }

    fn answer_by(
        &self,
        request: RequestId,
        answer: RequestAnswer,
        by: String,
    ) -> BoxFuture<'static, Result<(), String>> {
        let session = self.clone();
        Box::pin(async move {
            session
                .answer_by(request, answer, &by)
                .await
                .map_err(|error| error.to_string())
        })
    }

    fn call(&self, call: Call) -> BoxFuture<'static, Result<Value, String>> {
        let mut session = self.clone();
        Box::pin(async move {
            match call {
                Call::Rollback { target } => {
                    let snapshot = session
                        .rollback(target)
                        .await
                        .map_err(|error| error.to_string())?;
                    serde_json::to_value(snapshot).map_err(|error| error.to_string())
                }
                Call::Fork { input } => {
                    let native = session
                        .fork(input)
                        .await
                        .map_err(|error| error.to_string())?;
                    serde_json::to_value(native).map_err(|error| error.to_string())
                }
                other => generic_call(other, session.running().await, session.background_pending()),
            }
        })
    }
}

impl Session for JsonlSession {
    fn open_turn(&self) -> Option<TurnId> {
        JsonlSession::open_turn(self)
    }

    fn native_session(&self) -> Option<String> {
        JsonlSession::native_session(self)
    }

    fn answer_by(
        &self,
        request: RequestId,
        _answer: RequestAnswer,
        _by: String,
    ) -> BoxFuture<'static, Result<(), String>> {
        Box::pin(async move { Err(format!("Nothing is waiting for an answer as {request}.")) })
    }

    fn call(&self, call: Call) -> BoxFuture<'static, Result<Value, String>> {
        let mut session = self.clone();
        Box::pin(async move {
            match call {
                Call::Rollback { target } => {
                    let snapshot = session
                        .rollback(target)
                        .await
                        .map_err(|error| error.to_string())?;
                    serde_json::to_value(snapshot).map_err(|error| error.to_string())
                }
                Call::Fork { input } => {
                    let native = session
                        .fork(input)
                        .await
                        .map_err(|error| error.to_string())?;
                    serde_json::to_value(native).map_err(|error| error.to_string())
                }
                other => generic_call(other, session.running().await, session.background_pending()),
            }
        })
    }
}

fn generic_call(call: Call, running: bool, background: u32) -> Result<Value, String> {
    match call {
        Call::ContextUsage => Ok(Value::Null),
        Call::StopTask { .. } | Call::StopBackground { .. } => {
            Err("This engine can't stop a background task.".into())
        }
        Call::Running => Ok(Value::Bool(running)),
        Call::Background => Ok(Value::from(background)),
        Call::Rollback { .. } => Err("This engine can't set its conversation back.".into()),
        Call::Fork { .. } => Err("This engine can't fork a thread.".into()),
        Call::CodexGoalGet { .. }
        | Call::CodexGoalSet { .. }
        | Call::CodexGoalPause
        | Call::CodexGoalResume
        | Call::CodexGoalClear => Err("Goals are only supported in Codex chats.".into()),
        Call::BackgroundSnapshot
        | Call::StopAllBackground
        | Call::CancelScheduledJob { .. }
        | Call::SubagentSession { .. } => Ok(Value::Null),
    }
}

#[derive(Default)]
struct TrackedBackground {
    engine: String,
    parent_session_id: Option<String>,
    tasks: Vec<TrackedBackgroundTask>,
    scheduled_jobs: Vec<TrackedScheduledJob>,
    subagent_sessions: HashMap<String, TrackedSubagentSession>,
    tool_inputs: HashMap<String, (String, Value)>,
    task_to_tool: HashMap<String, String>,
    tool_to_task: HashMap<String, String>,
    child_said: HashMap<String, String>,
}

fn str_field(value: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(text) = value
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            return Some(text.to_owned());
        }
    }
    None
}

fn append_tail(buf: &mut String, chunk: &str) {
    let cleaned = redact_secrets(chunk);
    if cleaned.is_empty() {
        return;
    }
    if !buf.is_empty() && !buf.ends_with('\n') && !cleaned.starts_with('\n') {
        buf.push('\n');
    }
    buf.push_str(&cleaned);
    let (tail, cut) = keep_tail(buf, OUTPUT_TAIL_CAP);
    if cut {
        *buf = tail.to_owned();
    }
}

fn classify_claude_task_kind(task_type: &str, tool_name: Option<&str>) -> &'static str {
    let lower = task_type.to_ascii_lowercase();
    if lower.contains("monitor") || lower.contains("watch") {
        return "monitor";
    }
    if lower.contains("agent") || lower.contains("subagent") {
        return "subagent";
    }
    if lower.contains("bash") || lower.contains("shell") || lower.contains("command") {
        return "command";
    }
    match tool_name {
        Some("Agent" | "Task") => "subagent",
        Some("Bash") => "command",
        Some(name) if name.to_ascii_lowercase().contains("monitor") => "monitor",
        _ => "task",
    }
}

fn extract_child_session_id(value: &Value, parent_session_id: Option<&str>) -> Option<String> {
    // Explicit subagent/agent ID fields always name the child session.
    if let Some(explicit) = str_field(
        value,
        &[
            "subagent_session_id",
            "subagentSessionId",
            "agent_id",
            "agentId",
            "child_session_id",
            "childSessionId",
            "resume",
        ],
    ) {
        if Some(explicit.as_str()) != parent_session_id {
            return Some(explicit);
        }
    }
    // Generic session_id only counts when distinct from the parent session.
    if let Some(session) = str_field(value, &["session_id", "sessionId"]) {
        if let Some(parent) = parent_session_id {
            if session != parent {
                return Some(session);
            }
        }
    }
    None
}

fn extract_id_from_text(text: &str, prefixes: &[&str]) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        for prefix in prefixes {
            if let Some(rest) = trimmed.strip_prefix(prefix) {
                let candidate = rest
                    .trim()
                    .trim_matches(|ch: char| matches!(ch, '"' | '\'' | '`' | ',' | ';'));
                let token = candidate
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_matches(|ch: char| {
                        matches!(ch, '"' | '\'' | '`' | ',' | ';' | ')' | ']')
                    });
                if !token.is_empty() && token.len() <= 128 {
                    return Some(token.to_owned());
                }
            }
        }
    }
    None
}

fn tool_result_text(block: &Value) -> String {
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

#[cfg(feature = "daemon")]
fn compute_next_cron_ms(cron: &str, timezone: Option<&str>, after_ms: i64) -> Option<i64> {
    let after = u64::try_from(after_ms.max(0)).ok()?;
    let tz = timezone
        .map(str::trim)
        .filter(|tz| !tz.is_empty())
        .unwrap_or("UTC");
    crate::host::bots::cron::next_time(cron, tz, after).and_then(|next| i64::try_from(next).ok())
}

#[cfg(not(feature = "daemon"))]
fn compute_next_cron_ms(cron: &str, _timezone: Option<&str>, after_ms: i64) -> Option<i64> {
    use chrono::{Datelike, Duration as ChronoDuration, TimeZone, Timelike, Utc};
    let expanded = match cron.trim() {
        "@hourly" => "0 * * * *",
        "@daily" | "@midnight" => "0 0 * * *",
        "@weekly" => "0 0 * * 0",
        "@monthly" => "0 0 1 * *",
        other => other,
    };
    let fields: Vec<&str> = expanded.split_whitespace().collect();
    if fields.len() != 5 {
        return None;
    }
    let parse_set = |field: &str, min: u32, max: u32| -> Option<Vec<bool>> {
        let mut allowed = vec![false; (max + 1) as usize];
        for part in field.split(',') {
            let part = part.trim();
            let (range, step) = match part.split_once('/') {
                Some((r, s)) => {
                    let step = s.parse::<u32>().ok()?;
                    if step == 0 {
                        return None;
                    }
                    (r.trim(), step)
                }
                None => (part, 1),
            };
            let (start, end) = if range == "*" {
                (min, max)
            } else if let Some((a, b)) = range.split_once('-') {
                let a = a.parse::<u32>().ok()?;
                let b = b.parse::<u32>().ok()?;
                if a < min || b > max || a > b {
                    return None;
                }
                (a, b)
            } else {
                let v = range.parse::<u32>().ok()?;
                if v < min || v > max {
                    return None;
                }
                (v, if step > 1 { max } else { v })
            };
            let mut cur = start;
            while cur <= end {
                allowed[cur as usize] = true;
                cur = cur.checked_add(step)?;
            }
        }
        Some(allowed)
    };
    let minutes = parse_set(fields[0], 0, 59)?;
    let hours = parse_set(fields[1], 0, 23)?;
    let days = parse_set(fields[2], 1, 31)?;
    let months = parse_set(fields[3], 1, 12)?;
    let weekdays_raw = parse_set(fields[4], 0, 7)?;
    let mut weekdays = [false; 7];
    for (idx, &flag) in weekdays_raw.iter().enumerate() {
        if flag {
            weekdays[if idx == 7 { 0 } else { idx }] = true;
        }
    }
    let dom_wild = fields[2].trim() == "*";
    let dow_wild = fields[4].trim() == "*";

    let start_secs = (after_ms / 1000) - ((after_ms / 1000).rem_euclid(60)) + 60;
    let mut dt = Utc.timestamp_opt(start_secs, 0).single()?;
    // Scan up to 366 days of minutes (527,040 steps max, fast-forwarding days that don't match).
    for _ in 0..366 * 24 * 60 {
        let mo = dt.month() as usize;
        let dom = dt.day() as usize;
        let dow = dt.weekday().num_days_from_sunday() as usize;
        let date_ok = months[mo]
            && if !dom_wild && !dow_wild {
                days[dom] || weekdays[dow]
            } else {
                days[dom] && weekdays[dow]
            };
        if !date_ok {
            let next_day = (dt.date_naive() + ChronoDuration::days(1)).and_hms_opt(0, 0, 0)?;
            dt = Utc.from_utc_datetime(&next_day);
            continue;
        }
        let hr = dt.hour() as usize;
        if !hours[hr] {
            dt += ChronoDuration::minutes(60 - i64::from(dt.minute()));
            continue;
        }
        let min = dt.minute() as usize;
        if minutes[min] {
            return Some(dt.timestamp_millis());
        }
        dt += ChronoDuration::minutes(1);
    }
    None
}

impl TrackedBackground {
    fn new(engine: EngineKind) -> Self {
        Self {
            engine: engine.id().to_owned(),
            ..Self::default()
        }
    }

    fn find_task_mut(&mut self, id: &str) -> Option<&mut TrackedBackgroundTask> {
        self.tasks
            .iter_mut()
            .find(|task| task.id == id || task.tool_use_id.as_deref() == Some(id))
    }

    fn record_subagent_session(
        &mut self,
        subagent_id: &str,
        session_id: String,
        prompt: Option<String>,
        summary: Option<String>,
    ) {
        if subagent_id.is_empty() || session_id.is_empty() {
            return;
        }
        let entry = self
            .subagent_sessions
            .entry(subagent_id.to_owned())
            .or_insert_with(|| TrackedSubagentSession {
                subagent_id: subagent_id.to_owned(),
                session_id: session_id.clone(),
                engine: self.engine.clone(),
                prompt: None,
                summary: None,
            });
        entry.session_id = session_id;
        if prompt.is_some() {
            entry.prompt = prompt;
        }
        if summary.is_some() {
            entry.summary = summary;
        }
    }

    fn observe(&mut self, engine: EngineKind, frame: &Value) {
        match engine {
            EngineKind::Claude => self.observe_claude(frame),
            EngineKind::Codex => self.observe_codex(frame),
            EngineKind::Acp(_) => {}
        }
    }

    fn observe_claude(&mut self, frame: &Value) {
        let now = now_ms();
        match frame["type"].as_str() {
            Some("system") => match frame["subtype"].as_str() {
                Some("init") => {
                    if let Some(session) = str_field(frame, &["session_id", "sessionId"]) {
                        self.parent_session_id = Some(session);
                    }
                }
                Some("background_tasks_changed") => {
                    let listed = frame["tasks"].as_array().cloned().unwrap_or_default();
                    let mut live_ids = Vec::with_capacity(listed.len());
                    for item in &listed {
                        let Some(task_id) = str_field(item, &["task_id", "id"]) else {
                            continue;
                        };
                        live_ids.push(task_id.clone());
                        let tool_use_id = str_field(item, &["tool_use_id", "toolUseId"])
                            .or_else(|| self.task_to_tool.get(&task_id).cloned());
                        if let Some(tu) = tool_use_id.as_ref() {
                            self.task_to_tool.insert(task_id.clone(), tu.clone());
                            self.tool_to_task.insert(tu.clone(), task_id.clone());
                        }
                        let (tool_name, tool_input) = tool_use_id
                            .as_deref()
                            .and_then(|tu| self.tool_inputs.get(tu))
                            .map(|(n, i)| (Some(n.as_str()), Some(i)))
                            .unwrap_or((None, None));
                        let task_type = str_field(item, &["task_type", "type"]).unwrap_or_default();
                        let kind = classify_claude_task_kind(&task_type, tool_name).to_owned();
                        let command = str_field(item, &["command"])
                            .or_else(|| tool_input.and_then(|i| str_field(i, &["command"])));
                        let label = str_field(item, &["description", "title"])
                            .or_else(|| command.clone())
                            .unwrap_or_else(|| task_id.clone());
                        let pid = item
                            .get("pid")
                            .and_then(Value::as_u64)
                            .and_then(|p| u32::try_from(p).ok());
                        let agent_type = str_field(item, &["subagent_type", "agent_type"]);
                        let child_session =
                            extract_child_session_id(item, self.parent_session_id.as_deref());
                        if let Some(existing) = self.find_task_mut(&task_id) {
                            existing.id = task_id.clone();
                            if existing.tool_use_id.is_none() {
                                existing.tool_use_id = tool_use_id;
                            }
                            if !label.is_empty() {
                                existing.label = label;
                            }
                            if command.is_some() {
                                existing.command = command;
                            }
                            if pid.is_some() {
                                existing.pid = pid;
                            }
                            if agent_type.is_some() {
                                existing.agent_type = agent_type;
                            }
                            if child_session.is_some() {
                                existing.child_session_id = child_session;
                            }
                            if existing.status != "stopped" {
                                existing.status = "running".into();
                            }
                        } else {
                            self.tasks.push(TrackedBackgroundTask {
                                id: task_id,
                                tool_use_id,
                                kind,
                                label,
                                command,
                                pid,
                                status: "running".into(),
                                output_tail: String::new(),
                                started_at_ms: now,
                                ended_at_ms: None,
                                agent_type,
                                child_session_id: child_session,
                            });
                        }
                    }
                    for task in &mut self.tasks {
                        if task.status == "running" && !live_ids.iter().any(|id| id == &task.id) {
                            task.status = "completed".into();
                            task.ended_at_ms.get_or_insert(now);
                        }
                    }
                }
                Some("task_started") => {
                    let Some(task_id) = str_field(frame, &["task_id", "id"]) else {
                        return;
                    };
                    let tool_use_id = str_field(frame, &["tool_use_id", "toolUseId"]);
                    if let Some(tu) = tool_use_id.as_ref() {
                        self.task_to_tool.insert(task_id.clone(), tu.clone());
                        self.tool_to_task.insert(tu.clone(), task_id.clone());
                    }
                    let (tool_name, tool_input) = tool_use_id
                        .as_deref()
                        .and_then(|tu| self.tool_inputs.get(tu))
                        .map(|(n, i)| (Some(n.as_str()), Some(i)))
                        .unwrap_or((None, None));
                    let task_type = str_field(frame, &["task_type", "type"]).unwrap_or_default();
                    let kind = classify_claude_task_kind(&task_type, tool_name).to_owned();
                    let command = str_field(frame, &["command"])
                        .or_else(|| tool_input.and_then(|i| str_field(i, &["command"])));
                    let label = str_field(frame, &["description", "prompt"])
                        .or_else(|| command.clone())
                        .unwrap_or_else(|| task_id.clone());
                    let pid = frame
                        .get("pid")
                        .and_then(Value::as_u64)
                        .and_then(|p| u32::try_from(p).ok());
                    let agent_type = str_field(frame, &["subagent_type", "agent_type"]);
                    let child_session =
                        extract_child_session_id(frame, self.parent_session_id.as_deref());
                    if let Some(child_id) = child_session.clone() {
                        let prompt = tool_input.and_then(|i| str_field(i, &["prompt"]));
                        self.record_subagent_session(
                            &task_id,
                            child_id.clone(),
                            prompt.clone(),
                            None,
                        );
                        if let Some(tu) = tool_use_id.as_deref() {
                            self.record_subagent_session(tu, child_id, prompt, None);
                        }
                    }
                    if let Some(existing) = self.find_task_mut(&task_id) {
                        existing.id = task_id;
                        if tool_use_id.is_some() {
                            existing.tool_use_id = tool_use_id;
                        }
                        existing.kind = kind;
                        if !label.is_empty() {
                            existing.label = label;
                        }
                        if command.is_some() {
                            existing.command = command;
                        }
                        if pid.is_some() {
                            existing.pid = pid;
                        }
                        if agent_type.is_some() {
                            existing.agent_type = agent_type;
                        }
                        if child_session.is_some() {
                            existing.child_session_id = child_session;
                        }
                    } else {
                        self.tasks.push(TrackedBackgroundTask {
                            id: task_id,
                            tool_use_id,
                            kind,
                            label,
                            command,
                            pid,
                            status: "running".into(),
                            output_tail: String::new(),
                            started_at_ms: now,
                            ended_at_ms: None,
                            agent_type,
                            child_session_id: child_session,
                        });
                    }
                }
                Some("task_progress") => {
                    let Some(task_id) = str_field(frame, &["task_id", "tool_use_id"]) else {
                        return;
                    };
                    let chunk = str_field(frame, &["output", "stdout", "stderr", "description"]);
                    if let (Some(task), Some(chunk)) = (self.find_task_mut(&task_id), chunk) {
                        append_tail(&mut task.output_tail, &chunk);
                    }
                }
                Some("task_updated") => {
                    let Some(task_id) = str_field(frame, &["task_id", "tool_use_id"]) else {
                        return;
                    };
                    let patch = &frame["patch"];
                    let status = str_field(patch, &["status"]);
                    let output = str_field(patch, &["output", "stdout", "stderr", "summary"]);
                    let child_session =
                        extract_child_session_id(patch, self.parent_session_id.as_deref()).or_else(
                            || extract_child_session_id(frame, self.parent_session_id.as_deref()),
                        );
                    let tool_use_id = self.task_to_tool.get(&task_id).cloned();
                    if let Some(child_id) = child_session.clone() {
                        self.record_subagent_session(
                            &task_id,
                            child_id.clone(),
                            None,
                            output.clone(),
                        );
                        if let Some(tu) = tool_use_id.as_deref() {
                            self.record_subagent_session(tu, child_id, None, output.clone());
                        }
                    }
                    if let Some(task) = self.find_task_mut(&task_id) {
                        if let Some(status) = status {
                            let normalized = match status.as_str() {
                                "killed" | "cancelled" | "stopped" => "stopped",
                                "failed" | "error" => "failed",
                                "completed" | "done" => "completed",
                                _ => "running",
                            };
                            task.status = normalized.into();
                            if normalized != "running" {
                                task.ended_at_ms.get_or_insert(now);
                            }
                        }
                        if let Some(output) = output {
                            append_tail(&mut task.output_tail, &output);
                        }
                        if child_session.is_some() {
                            task.child_session_id = child_session;
                        }
                    }
                }
                Some("task_notification") => {
                    let Some(task_id) = str_field(frame, &["task_id", "tool_use_id"]) else {
                        return;
                    };
                    let tool_use_id = str_field(frame, &["tool_use_id", "toolUseId"])
                        .or_else(|| self.task_to_tool.get(&task_id).cloned());
                    let summary = str_field(frame, &["summary", "output", "result"]);
                    let raw_status = str_field(frame, &["status"]).unwrap_or_default();
                    let status = match raw_status.as_str() {
                        "failed" | "error" => "failed",
                        "stopped" | "killed" | "cancelled" => "stopped",
                        _ => "completed",
                    };
                    let child_session =
                        extract_child_session_id(frame, self.parent_session_id.as_deref());
                    if let Some(child_id) = child_session.clone() {
                        self.record_subagent_session(
                            &task_id,
                            child_id.clone(),
                            None,
                            summary.clone(),
                        );
                        if let Some(tu) = tool_use_id.as_deref() {
                            self.record_subagent_session(tu, child_id, None, summary.clone());
                        }
                    }
                    if let Some(task) = self.find_task_mut(&task_id) {
                        task.status = status.into();
                        task.ended_at_ms.get_or_insert(now);
                        if let Some(summary) = summary {
                            append_tail(&mut task.output_tail, &summary);
                        }
                        if child_session.is_some() {
                            task.child_session_id = child_session;
                        }
                    }
                }
                _ => {}
            },
            Some("assistant") => {
                for block in frame["message"]["content"].as_array().into_iter().flatten() {
                    if block["type"].as_str() != Some("tool_use") {
                        continue;
                    }
                    let Some(tool_id) = str_field(block, &["id"]) else {
                        continue;
                    };
                    let name = str_field(block, &["name"]).unwrap_or_default();
                    let input = block.get("input").cloned().unwrap_or(Value::Null);
                    self.tool_inputs
                        .insert(tool_id.clone(), (name.clone(), input.clone()));
                    match name.as_str() {
                        "CronCreate" | "cron_create" | "ScheduleWakeup" | "schedule_wakeup" => {
                            let is_wakeup =
                                matches!(name.as_str(), "ScheduleWakeup" | "schedule_wakeup");
                            let delay_secs = input
                                .get("delaySeconds")
                                .or_else(|| input.get("delay_seconds"))
                                .and_then(Value::as_u64);
                            let cron = str_field(&input, &["cron", "schedule", "expression"])
                                .unwrap_or_else(|| match delay_secs {
                                    Some(secs) => format!("in {secs}s"),
                                    None => "scheduled".into(),
                                });
                            let prompt =
                                str_field(&input, &["prompt", "message", "task", "reason"])
                                    .unwrap_or_default();
                            let description = str_field(&input, &["description", "label", "name"]);
                            let recurring = input
                                .get("recurring")
                                .and_then(Value::as_bool)
                                .unwrap_or(!is_wakeup);
                            let timezone = str_field(&input, &["timezone", "tz"]);
                            let next_run_at_ms = match delay_secs {
                                Some(secs) => Some(now + (secs as i64) * 1000),
                                None => compute_next_cron_ms(&cron, timezone.as_deref(), now),
                            };
                            if !self.scheduled_jobs.iter().any(|job| job.id == tool_id) {
                                self.scheduled_jobs.push(TrackedScheduledJob {
                                    id: tool_id,
                                    cron,
                                    prompt,
                                    description,
                                    recurring,
                                    timezone,
                                    created_at_ms: now,
                                    next_run_at_ms,
                                    status: "active".into(),
                                });
                            }
                        }
                        "CronDelete" | "cron_delete" | "CancelSchedule" => {
                            if let Some(target_id) =
                                str_field(&input, &["id", "job_id", "jobId", "cron_id"])
                            {
                                for job in &mut self.scheduled_jobs {
                                    if job.id == target_id {
                                        job.status = "cancelled".into();
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            Some("user") => {
                for block in frame["message"]["content"].as_array().into_iter().flatten() {
                    if block["type"].as_str() != Some("tool_result") {
                        continue;
                    }
                    let Some(tool_id) = str_field(block, &["tool_use_id", "toolUseId"]) else {
                        continue;
                    };
                    let failed = block["is_error"].as_bool().unwrap_or(false);
                    let text = tool_result_text(block);
                    let Some((tool_name, tool_input)) = self.tool_inputs.get(&tool_id).cloned()
                    else {
                        continue;
                    };
                    if matches!(tool_name.as_str(), "Agent" | "Task") {
                        let child_id = frame
                            .get("toolUseResult")
                            .and_then(|res| {
                                extract_child_session_id(res, self.parent_session_id.as_deref())
                            })
                            .or_else(|| {
                                extract_child_session_id(block, self.parent_session_id.as_deref())
                            })
                            .or_else(|| {
                                extract_id_from_text(
                                    &text,
                                    &["agentId:", "agent_id:", "subagent_session_id:"],
                                )
                            });
                        if let Some(child_id) = child_id {
                            let prompt = str_field(&tool_input, &["prompt"]);
                            let summary = (!text.trim().is_empty()).then_some(text.clone());
                            self.record_subagent_session(
                                &tool_id,
                                child_id.clone(),
                                prompt.clone(),
                                summary.clone(),
                            );
                            if let Some(task_id) = self.tool_to_task.get(&tool_id).cloned() {
                                self.record_subagent_session(
                                    &task_id,
                                    child_id.clone(),
                                    prompt,
                                    summary,
                                );
                            }
                            if let Some(task) = self.find_task_mut(&tool_id) {
                                task.child_session_id = Some(child_id);
                            }
                        }
                    } else if matches!(
                        tool_name.as_str(),
                        "CronCreate" | "cron_create" | "ScheduleWakeup" | "schedule_wakeup"
                    ) {
                        if failed {
                            self.scheduled_jobs.retain(|job| job.id != tool_id);
                        } else {
                            let returned_id = frame
                                .get("toolUseResult")
                                .and_then(|res| {
                                    str_field(res, &["id", "job_id", "jobId", "cron_id"])
                                })
                                .or_else(|| {
                                    serde_json::from_str::<Value>(&text)
                                        .ok()
                                        .and_then(|parsed| {
                                            str_field(
                                                &parsed,
                                                &["id", "job_id", "jobId", "cron_id"],
                                            )
                                        })
                                })
                                .or_else(|| {
                                    extract_id_from_text(
                                        &text,
                                        &["id:", "job_id:", "jobId:", "cron_id:", "Job ID:"],
                                    )
                                });
                            if let Some(returned_id) = returned_id {
                                if let Some(job) =
                                    self.scheduled_jobs.iter_mut().find(|j| j.id == tool_id)
                                {
                                    job.id = returned_id;
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn observe_codex(&mut self, frame: &Value) {
        let Some(method) = frame["method"].as_str() else {
            return;
        };
        let params = &frame["params"];
        let now = now_ms();
        match method {
            "item/started" | "item/completed" => {
                let item = &params["item"];
                let thread_id = str_field(params, &["threadId"]);
                if method == "item/completed" && item["type"].as_str() == Some("agentMessage") {
                    if let (Some(tid), Some(text)) = (thread_id, str_field(item, &["text"])) {
                        self.child_said.insert(tid, text);
                    }
                    return;
                }
                if item["type"].as_str() == Some("collabAgentToolCall")
                    && item["tool"].as_str() == Some("spawnAgent")
                {
                    let Some(id) = str_field(item, &["id"]) else {
                        return;
                    };
                    let prompt = str_field(item, &["prompt"]);
                    let first_child = item["receiverThreadIds"]
                        .as_array()
                        .and_then(|arr| arr.first())
                        .and_then(Value::as_str)
                        .filter(|tid| !tid.is_empty())
                        .map(str::to_owned);
                    if let Some(child_tid) = first_child.clone() {
                        self.record_subagent_session(&id, child_tid, prompt.clone(), None);
                    }
                    let label = prompt
                        .as_deref()
                        .and_then(|p| p.lines().find(|l| !l.trim().is_empty()))
                        .unwrap_or("Codex subagent")
                        .to_owned();
                    let failed = item["status"].as_str() == Some("failed");
                    if let Some(task) = self.find_task_mut(&id) {
                        if first_child.is_some() {
                            task.child_session_id = first_child;
                        }
                        if failed {
                            task.status = "failed".into();
                            task.ended_at_ms.get_or_insert(now);
                        }
                    } else {
                        self.tasks.push(TrackedBackgroundTask {
                            id,
                            tool_use_id: None,
                            kind: "subagent".into(),
                            label,
                            command: None,
                            pid: None,
                            status: if failed { "failed" } else { "running" }.into(),
                            output_tail: String::new(),
                            started_at_ms: now,
                            ended_at_ms: failed.then_some(now),
                            agent_type: Some("codex".into()),
                            child_session_id: first_child,
                        });
                    }
                }
            }
            "turn/completed" => {
                let Some(tid) = str_field(params, &["threadId"]) else {
                    return;
                };
                let failed = params["turn"]["status"].as_str() == Some("failed");
                let said = self.child_said.remove(&tid);
                for task in &mut self.tasks {
                    if task.child_session_id.as_deref() == Some(tid.as_str()) {
                        task.status = if failed { "failed" } else { "completed" }.into();
                        task.ended_at_ms.get_or_insert(now);
                        if let Some(ref summary) = said {
                            append_tail(&mut task.output_tail, summary);
                        }
                    }
                }
                for entry in self.subagent_sessions.values_mut() {
                    if entry.session_id == tid && said.is_some() {
                        entry.summary = said.clone();
                    }
                }
            }
            "process/outputDelta" | "command/exec/outputDelta" => {
                let Some(id) = str_field(params, &["processId", "terminalId", "id", "itemId"])
                else {
                    return;
                };
                let chunk = str_field(params, &["delta", "output", "chunk"]).unwrap_or_default();
                let pid = params
                    .get("pid")
                    .and_then(Value::as_u64)
                    .and_then(|p| u32::try_from(p).ok());
                if let Some(task) = self.find_task_mut(&id) {
                    if pid.is_some() {
                        task.pid = pid;
                    }
                    append_tail(&mut task.output_tail, &chunk);
                } else {
                    let mut output_tail = String::new();
                    append_tail(&mut output_tail, &chunk);
                    let label =
                        str_field(params, &["command", "label"]).unwrap_or_else(|| id.clone());
                    self.tasks.push(TrackedBackgroundTask {
                        id,
                        tool_use_id: None,
                        kind: "command".into(),
                        label: label.clone(),
                        command: str_field(params, &["command"]),
                        pid,
                        status: "running".into(),
                        output_tail,
                        started_at_ms: now,
                        ended_at_ms: None,
                        agent_type: None,
                        child_session_id: None,
                    });
                }
            }
            "process/exited" => {
                let Some(id) = str_field(params, &["processId", "terminalId", "id"]) else {
                    return;
                };
                let exit_code = params.get("exitCode").and_then(Value::as_i64).unwrap_or(0);
                if let Some(task) = self.find_task_mut(&id) {
                    task.status = if exit_code == 0 {
                        "completed"
                    } else {
                        "failed"
                    }
                    .into();
                    task.ended_at_ms.get_or_insert(now);
                }
            }
            _ => {}
        }
    }

    fn snapshot(&mut self) -> HostedBackgroundSnapshot {
        let now = now_ms();
        for job in &mut self.scheduled_jobs {
            if job.status == "active" && !job.cron.starts_with("in ") {
                job.next_run_at_ms = compute_next_cron_ms(&job.cron, job.timezone.as_deref(), now);
            }
        }
        HostedBackgroundSnapshot {
            engine: self.engine.clone(),
            tasks: self.tasks.clone(),
            scheduled_jobs: self
                .scheduled_jobs
                .iter()
                .filter(|job| job.status == "active")
                .cloned()
                .collect(),
            subagent_sessions: self.subagent_sessions.clone(),
        }
    }

    fn merge_codex_extra(&mut self, extra: &Value, snapshot: &mut HostedBackgroundSnapshot) {
        let now = now_ms();
        if let Some(threads) = extra.get("subagentThreads").and_then(Value::as_object) {
            for (sub_id, child_tid) in threads {
                if let Some(child_tid) = child_tid.as_str().filter(|s| !s.is_empty()) {
                    snapshot
                        .subagent_sessions
                        .entry(sub_id.clone())
                        .or_insert_with(|| TrackedSubagentSession {
                            subagent_id: sub_id.clone(),
                            session_id: child_tid.to_owned(),
                            engine: "codex".into(),
                            prompt: None,
                            summary: None,
                        });
                }
            }
        }
        if let Some(terminals) = extra.get("terminals").and_then(Value::as_array) {
            for term in terminals {
                let Some(id) = str_field(term, &["terminalId", "processId", "id"]) else {
                    continue;
                };
                let command = str_field(term, &["command", "cmd"]);
                let label = str_field(term, &["label", "description", "title"])
                    .or_else(|| command.clone())
                    .unwrap_or_else(|| format!("Background terminal {id}"));
                let pid = term
                    .get("pid")
                    .and_then(Value::as_u64)
                    .and_then(|p| u32::try_from(p).ok());
                let status = str_field(term, &["status"]).unwrap_or_else(|| "running".into());
                let output = str_field(term, &["output", "tail", "stdout"]).unwrap_or_default();
                if let Some(existing) = snapshot.tasks.iter_mut().find(|t| t.id == id) {
                    if pid.is_some() {
                        existing.pid = pid;
                    }
                    if command.is_some() && existing.command.is_none() {
                        existing.command = command;
                    }
                    if !output.is_empty() && existing.output_tail.is_empty() {
                        append_tail(&mut existing.output_tail, &output);
                    }
                } else {
                    let mut tail = String::new();
                    append_tail(&mut tail, &output);
                    snapshot.tasks.push(TrackedBackgroundTask {
                        id,
                        tool_use_id: None,
                        kind: "command".into(),
                        label,
                        command,
                        pid,
                        status,
                        output_tail: tail,
                        started_at_ms: now,
                        ended_at_ms: None,
                        agent_type: None,
                        child_session_id: None,
                    });
                }
            }
        }
    }

    fn resolve_task_id(&self, id: &str) -> String {
        self.tool_to_task
            .get(id)
            .cloned()
            .unwrap_or_else(|| id.to_owned())
    }

    fn mark_stopped(&mut self, id: &str) {
        let now = now_ms();
        for task in &mut self.tasks {
            if task.id == id || task.tool_use_id.as_deref() == Some(id) {
                task.status = "stopped".into();
                task.ended_at_ms.get_or_insert(now);
            }
        }
    }

    fn mark_all_stopped(&mut self) -> Vec<String> {
        let now = now_ms();
        let mut running = Vec::new();
        for task in &mut self.tasks {
            if task.status == "running" {
                running.push(task.id.clone());
                task.status = "stopped".into();
                task.ended_at_ms.get_or_insert(now);
            }
        }
        running
    }

    fn cancel_job(&mut self, id: &str) -> bool {
        let mut found = false;
        for job in &mut self.scheduled_jobs {
            if job.id == id && job.status == "active" {
                job.status = "cancelled".into();
                found = true;
            }
        }
        found
    }
}

struct Hosted<S> {
    runner: TurnRunner<S>,
    skills: Arc<Mutex<Vec<(String, String)>>>,
    tracker: Arc<Mutex<TrackedBackground>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl<S: Session> Driver for Hosted<S> {
    fn send(
        &self,
        input: TurnInput,
        client_message_id: String,
    ) -> BoxFuture<'static, Result<SendOutcome, String>> {
        let runner = self.runner.clone();
        Box::pin(async move {
            runner
                .send(input, &client_message_id)
                .await
                .map_err(|error| error.to_string())
        })
    }

    fn stop(&self, by: String, escalate: bool) -> BoxFuture<'static, StopOutcome> {
        let runner = self.runner.clone();
        Box::pin(async move { runner.stop_with_escalation(&by, escalate).await })
    }

    fn force_stop(&self, by: String) -> BoxFuture<'static, StopOutcome> {
        let runner = self.runner.clone();
        Box::pin(async move { runner.force_stop(&by).await })
    }

    fn answer(
        &self,
        request: RequestId,
        answer: RequestAnswer,
        by: String,
    ) -> BoxFuture<'static, Result<(), String>> {
        self.runner.session().answer_by(request, answer, by)
    }

    fn call(&self, call: Call) -> BoxFuture<'static, Result<Value, String>> {
        let session = self.runner.session().clone();
        let tracker = Arc::clone(&self.tracker);
        Box::pin(async move {
            match call {
                Call::BackgroundSnapshot => {
                    let extra = session
                        .call(Call::BackgroundSnapshot)
                        .await
                        .unwrap_or(Value::Null);
                    let snapshot = {
                        let mut guard = lock(&tracker);
                        let mut snapshot = guard.snapshot();
                        if extra.is_object() {
                            guard.merge_codex_extra(&extra, &mut snapshot);
                        }
                        snapshot
                    };
                    serde_json::to_value(snapshot).map_err(|error| error.to_string())
                }
                Call::StopBackground { id, kind } => {
                    let resolved = lock(&tracker).resolve_task_id(&id);
                    let result = session
                        .call(Call::StopBackground {
                            id: resolved.clone(),
                            kind,
                        })
                        .await;
                    lock(&tracker).mark_stopped(&id);
                    lock(&tracker).mark_stopped(&resolved);
                    result
                }
                Call::StopAllBackground => {
                    let running_ids = lock(&tracker).mark_all_stopped();
                    let mut stopped = 0usize;
                    let _ = session.call(Call::StopAllBackground).await;
                    for id in &running_ids {
                        if session
                            .call(Call::StopBackground {
                                id: id.clone(),
                                kind: None,
                            })
                            .await
                            .is_ok()
                        {
                            stopped += 1;
                        }
                    }
                    Ok(json!({ "stopped": stopped.max(running_ids.len()) }))
                }
                Call::CancelScheduledJob { id } => {
                    let _ = session
                        .call(Call::CancelScheduledJob { id: id.clone() })
                        .await;
                    let cancelled = lock(&tracker).cancel_job(&id);
                    Ok(json!({ "cancelled": cancelled }))
                }
                Call::SubagentSession { subagent_id } => {
                    if let Some(found) = lock(&tracker).subagent_sessions.get(&subagent_id).cloned()
                    {
                        return serde_json::to_value(found).map_err(|error| error.to_string());
                    }
                    session.call(Call::SubagentSession { subagent_id }).await
                }
                other => session.call(other).await,
            }
        })
    }

    fn close(&self) -> BoxFuture<'static, ()> {
        let runner = self.runner.clone();
        Box::pin(async move { runner.close().await })
    }

    fn open_turn(&self) -> Option<TurnId> {
        self.runner.session().open_turn()
    }

    fn native_session(&self) -> Option<String> {
        self.runner.session().native_session()
    }

    fn set_skills(&self, skills: Vec<(String, String)>) {
        *lock(&self.skills) = skills;
    }

    fn set_waker(&self, waker: Option<Waker>) {
        self.runner.core().set_waker(waker);
    }

    fn core(&self) -> Arc<RunnerCore> {
        Arc::clone(self.runner.core())
    }
}

fn observer_of(
    spec: &HostedSpec,
    frames: Option<FrameSink>,
    tracker: Arc<Mutex<TrackedBackground>>,
) -> Option<FrameSink> {
    let engine = spec.engine;
    let wanted = spec.observe.clone();
    Some(Arc::new(move |frame: &Value| {
        lock(&tracker).observe(engine, frame);
        if let Some(frames) = frames.as_ref() {
            if observes(&wanted, frame) {
                frames(frame);
            }
        }
    }))
}

pub fn open(spec: &HostedSpec, hooks: Hooks) -> Arc<dyn Driver> {
    let Hooks {
        spawner,
        gate,
        frames,
        out,
        waker,
    } = hooks;
    let gate = crate::engine::memory_folder::gate(gate, &spec.extra_dirs);
    // Every agent starts here, whoever or whatever started the turn. In a chat with its own computer none of the CLI's
    // own tools for this one stay on.
    let held = crate::engine::own_computer::hold(spec, &spawner, &gate);
    let (spec, spawner, gate) = match &held {
        Some(held) => (
            &held.spec,
            Arc::clone(&held.spawner),
            Arc::clone(&held.gate),
        ),
        None => (spec, spawner, gate),
    };
    let core = RunnerCore::new(spec.runner_config(), out);
    core.set_waker(waker);
    let tracker = Arc::new(Mutex::new(TrackedBackground::new(spec.engine)));
    let observer = observer_of(spec, frames, Arc::clone(&tracker));
    let observer = match &held {
        Some(held) => held.watch(observer),
        None => observer,
    };
    let skills: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
    let open = spec.open_session();
    let lockdown = BotLockdownConfig::from_thread_config(&spec.thread_config);
    match spec.engine {
        EngineKind::Claude => {
            let mut adapter =
                ClaudeAdapter::new(spawner, gate).with_reported_modes(spec.reported_modes.clone());
            if let Some(lockdown) = lockdown {
                adapter = adapter.with_bot_lockdown(lockdown);
            }
            if let Some(observer) = observer {
                adapter = adapter.with_observer(observer);
            }
            if let Some(timeout) = spec.interrupt_timeout() {
                adapter = adapter.with_interrupt_timeout(timeout);
            }
            let session = adapter.open(open, core.sink());
            Arc::new(Hosted {
                runner: TurnRunner::new(core, session),
                skills,
                tracker,
            })
        }
        EngineKind::Codex => {
            let kept = Arc::clone(&skills);
            let mut adapter = CodexAdapter::new(spawner, gate)
                .with_thread_config(spec.thread_config.clone())
                .with_skills(Arc::new(move |text: &str| {
                    let wanted = skills_wanted(text);
                    lock(&kept)
                        .iter()
                        .filter(|(name, _)| wanted.contains(&name.as_str()))
                        .cloned()
                        .collect()
                }));
            if let Some(lockdown) = lockdown {
                adapter = adapter.with_bot_lockdown(lockdown);
            }
            if let Some(observer) = observer {
                adapter = adapter.with_observer(observer);
            }
            if let Some(timeout) = spec.interrupt_timeout() {
                adapter = adapter.with_interrupt_timeout(timeout);
            }
            let session = adapter.open(open, core.sink());
            Arc::new(Hosted {
                runner: TurnRunner::new(core, session),
                skills,
                tracker,
            })
        }
        EngineKind::Acp(flavor) => {
            if let Some(jsonl_protocol) = spec.resolved_jsonl_protocol() {
                let mut adapter = JsonlAdapter::new(spec.engine, jsonl_protocol, spawner)
                    .with_gate(gate, spec.writable.clone());
                if let Some(observer) = observer {
                    adapter = adapter.with_observer(observer);
                }
                if let Some(timeout) = spec.interrupt_timeout() {
                    adapter = adapter.with_interrupt_timeout(timeout);
                }
                let session = adapter.open(open, core.sink());
                return Arc::new(Hosted {
                    runner: TurnRunner::new(core, session),
                    skills,
                    tracker,
                });
            }
            let mut adapter =
                AcpAdapter::new(flavor, spawner, gate).with_writable(spec.writable.clone());
            if let Some(observer) = observer {
                adapter = adapter.with_observer(observer);
            }
            if let Some(timeout) = spec.interrupt_timeout() {
                adapter = adapter.with_interrupt_timeout(timeout);
            }
            let session = adapter.open(open, core.sink());
            Arc::new(Hosted {
                runner: TurnRunner::new(core, session),
                skills,
                tracker,
            })
        }
    }
}

#[cfg(test)]
#[path = "hosted_tests.rs"]
mod tests;
