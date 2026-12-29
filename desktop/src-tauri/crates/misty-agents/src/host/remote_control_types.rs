//! Shared types, argument parsers, normalization helpers, and payload formatters
//! for `remote_control`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use misty_core::protocol::{HostEvent, Reply};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::host::bot_card::VerifiedBotCard;

use super::{app_requests, remote_projects};

pub(super) const AUDIT_FILE: &str = "remote_control_audit.jsonl";
pub(super) const LEDGER_FILE: &str = "remote_turn_ledger.json";
pub(super) const MAX_LEDGER_ENTRIES: usize = 512;
pub(crate) const REMOTE_ENGINE_CLIENT: u64 = 0;
pub(super) const AUDIT_KEEP_MS: u64 = 90 * 24 * 60 * 60 * 1000;
pub(super) const MAX_SEEN_JTIS: usize = 512;
pub(super) const MAX_READ_BYTES: usize = 256 * 1024;
pub(super) const MAX_LIST_ENTRIES: usize = 500;
pub(super) const MAX_DIFF_BYTES: usize = 128 * 1024;
pub(super) const VIRTUAL_CLIENT_BASE: u64 = 1 << 62;

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

pub(crate) fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(crate::host::computer::host_name)
        .unwrap_or_else(|| {
            if cfg!(target_os = "macos") {
                "Mac".to_owned()
            } else if cfg!(target_os = "linux") {
                "Linux".to_owned()
            } else {
                "Windows PC".to_owned()
            }
        })
}

pub(super) fn host_platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "windows"
    }
}

/// A file as a Bot's thread names it. Only this computer has the file itself.
pub(super) fn shown_file(path: &Path) -> Value {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let name = name.split_once('-').map_or(&*name, |(_, name)| name);
    json!({
        "name": name,
        "mime": mime_of(name),
        "size": std::fs::metadata(path).map_or(0, |file| file.len()),
    })
}

fn mime_of(name: &str) -> &'static str {
    match name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "pdf" => "application/pdf",
        "txt" | "md" | "log" | "csv" => "text/plain",
        _ => "application/octet-stream",
    }
}

/// Follows one turn to its end: how it ended, what the agent last said and why it failed.
pub(crate) async fn turn_end(
    run_id: &str,
    events: &mut tokio::sync::mpsc::UnboundedReceiver<HostEvent>,
) -> (&'static str, String, Option<String>) {
    use crate::engine::items::ItemBody;
    use crate::engine::output::{EngineOutput, TerminalOutcome};
    let mut reply = String::new();
    while let Some(event) = events.recv().await {
        let HostEvent::EngineOutput { output, .. } = event else {
            break;
        };
        match serde_json::from_str::<EngineOutput>(&output) {
            Ok(EngineOutput::ItemUpserted(item)) if item.turn_id.as_str() == run_id => {
                if let ItemBody::AssistantMessage { text, .. } = &item.body {
                    reply.clone_from(text);
                }
            }
            Ok(EngineOutput::Terminal(end)) if end.turn_id.as_str() == run_id => {
                return match end.outcome {
                    TerminalOutcome::Completed => ("completed", reply, None),
                    TerminalOutcome::Interrupted | TerminalOutcome::Cancelled => {
                        ("canceled", reply, None)
                    }
                    TerminalOutcome::Failed { failure } => ("failed", reply, Some(failure.message)),
                };
            }
            _ => {}
        }
    }
    (
        "failed",
        reply,
        Some("The agent closed before it finished.".to_owned()),
    )
}

pub(crate) fn random_id(prefix: &str) -> String {
    let mut bytes = [0_u8; 16];
    let _ = getrandom::fill(&mut bytes);
    let mut out = String::with_capacity(prefix.len() + 32);
    out.push_str(prefix);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

#[derive(Deserialize)]
pub(super) struct IncomingRequest {
    pub(super) request_id: String,
    pub(super) from_device_id: String,
    #[serde(default)]
    pub(super) from_jkt: String,
    pub(super) op: String,
    #[serde(default)]
    pub(super) args: Value,
    #[serde(default)]
    pub(super) proof: String,
    #[serde(default)]
    pub(super) two_factor_verified: bool,
}

pub(super) fn requires_two_factor(op: &str) -> bool {
    if app_requests::is_app_op(op) || remote_projects::is_project_op(op) {
        return true;
    }
    matches!(
        op,
        "terminal.list"
            | "terminal.open"
            | "terminal.attach"
            | "terminal.input"
            | "terminal.resize"
            | "terminal.close"
            | "folder.list"
            | "folder.read"
            | "changes.get"
            | "turn.steer"
            | "environment.apply"
            | "remote.turn.start"
            | "remote.turn.answer"
            | "bot.delegation.dispatch"
            | "bot.delegation.event"
            | "bot.delegation.answer"
            | "bot.delegation.cancel"
            | "bot.schedule.upsert"
            | "bot.schedule.set_enabled"
            | "bot.schedule.delete"
            | "bot.schedule.run"
            | "bot.folder.set"
            | "bot.change.get"
            | "bot.change.push"
            | "bot.change.discard"
    )
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RequestLedgerEntry {
    pub request_id: String,
    pub session: String,
    pub run_id: String,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Value>,
    pub created_at_ms: u64,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct StoredLedger {
    pub(super) entries: HashMap<String, RequestLedgerEntry>,
}

pub(crate) struct RemoteTurnStartParams {
    pub session: String,
    pub run_id: String,
    pub request_id: String,
    pub client_message_id: String,
    pub provider: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub location: Option<String>,
    pub instructions: Option<String>,
    pub approval_policy: Option<String>,
    pub prompt: String,
    /// Optional marked seed/history prefix prepended when starting a fresh session
    /// without altering the raw prompt stored in the idempotency ledger.
    pub prompt_prefix: Option<String>,
    pub attachments: Vec<crate::engine::items::Attachment>,
    pub files: Vec<PathBuf>,
    pub sender: String,
    pub owner_client: u64,
    pub host_label: String,
    pub project: bool,
    /// The owner approved this exact work on this computer, so it runs in the agent's own sandbox and the limit for
    /// requests from other devices doesn't apply. Set only by `bot_helpers`.
    pub approved_here: bool,
    pub verified_card: Option<VerifiedBotCard>,
    pub bot_id: Option<String>,
    pub origin_kind: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct DelegateReplyTarget {
    pub exchange_id: String,
    pub from_bot_id: String,
    pub from_job_id: String,
    pub from_session_id: String,
    pub from_device_id: String,
    pub family_id: String,
    pub to_bot_id: String,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct BotTurnExtra {
    /// Additional taint carried in from wake events or a delegating parent Bot.
    pub initial_sources: Option<crate::host::wakes::WakeSources>,
    /// Stricter permission mode ceiling (e.g. Bot-to-Bot delegation mode intersection).
    pub mode_ceiling: Option<crate::tools::PermissionMode>,
    pub parent_job_id: String,
    pub family_id: String,
    pub depth: u32,
    pub delegate_reply: Option<DelegateReplyTarget>,
    /// The earlier run whose job this turn goes on with.
    pub continues_run_id: String,
    /// The run of the automation that started this job.
    pub automation_run_id: String,
    /// What was said before in the group of Bots this message comes from.
    pub said_in_group: Option<String>,
}

pub(crate) enum RemoteTurnStartResult {
    Replayed(RequestLedgerEntry),
    Dispatched {
        session: String,
        run_id: String,
        request_id: String,
        fut: futures_util::future::BoxFuture<'static, Result<Reply, misty_core::protocol::HostError>>,
    },
}

pub(crate) fn normalize_and_cap_approval_policy(
    requested: Option<&str>,
    max_policy: &str,
) -> Result<crate::engine::modes::MistyMode, String> {
    let raw = requested
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("supervised");
    let snake = match raw.to_ascii_lowercase().as_str() {
        "plan" => "plan",
        "supervised" | "ask" => "supervised",
        "accept_edits" | "accept-edits" | "approved_ahead" | "approved-ahead" => "accept_edits",
        "auto" => "auto",
        "full_access" | "full-access" | "bypass" => "full_access",
        other => {
            return Err(format!(
                "Invalid approval_policy `{other}`; expected plan, supervised, accept_edits, auto, or full_access."
            ));
        }
    };
    let req_rank = crate::host::environment::approval_policy_rank(snake).unwrap_or(1);
    let max_snake = match max_policy.trim().to_ascii_lowercase().as_str() {
        "plan" => "plan",
        "supervised" => "supervised",
        "accept_edits" | "accept-edits" => "accept_edits",
        "auto" => "auto",
        "full_access" | "full-access" => "full_access",
        _ => "supervised",
    };
    let max_rank = crate::host::environment::approval_policy_rank(max_snake).unwrap_or(1);
    let effective_snake = if req_rank > max_rank {
        max_snake
    } else {
        snake
    };
    let kebab = match effective_snake {
        "plan" => "plan",
        "supervised" => "supervised",
        "accept_edits" => "accept-edits",
        "auto" => "auto",
        "full_access" => "full-access",
        _ => "supervised",
    };
    crate::engine::modes::MistyMode::from_id(kebab)
        .ok_or_else(|| format!("Unsupported approval policy `{effective_snake}`."))
}

pub(crate) fn normalize_request_answer(
    raw: &Value,
) -> Result<crate::engine::adapter::RequestAnswer, String> {
    if let Value::String(text) = raw {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err("Answer cannot be empty.".into());
        }
        if trimmed.starts_with('{') {
            let parsed: Value = serde_json::from_str(trimmed)
                .map_err(|err| format!("Invalid answer JSON: {err}"))?;
            return normalize_request_answer(&parsed);
        }
        let decision = match trimmed {
            "allow_once" => crate::engine::approvals::ApprovalDecision::AllowOnce,
            "allow_thread" => crate::engine::approvals::ApprovalDecision::AllowThread,
            "allow_always" => crate::engine::approvals::ApprovalDecision::AllowAlways,
            "deny" => crate::engine::approvals::ApprovalDecision::Deny,
            "cancel" => crate::engine::approvals::ApprovalDecision::Cancel,
            other => {
                return Err(format!(
                    "Invalid answer `{other}`; expected canonical RequestAnswer or approval decision."
                ));
            }
        };
        return Ok(crate::engine::adapter::RequestAnswer::Approval(decision));
    }
    if let Ok(answer) = serde_json::from_value::<crate::engine::adapter::RequestAnswer>(raw.clone()) {
        return Ok(answer);
    }
    if let Ok(decision) = serde_json::from_value::<crate::engine::approvals::ApprovalDecision>(raw.clone())
    {
        return Ok(crate::engine::adapter::RequestAnswer::Approval(decision));
    }
    if let Ok(plan) = serde_json::from_value::<crate::engine::adapter::PlanDecision>(raw.clone()) {
        return Ok(crate::engine::adapter::RequestAnswer::Plan(plan));
    }
    Err("Invalid RequestAnswer payload.".into())
}

pub(crate) fn extract_outcome(raw: &str) -> (Value, String) {
    let parsed = serde_json::from_str::<Value>(raw).unwrap_or(Value::Null);
    if let Some(outcome) = parsed.get("outcome").and_then(Value::as_str) {
        (Value::String(outcome.to_owned()), outcome.to_owned())
    } else if !parsed.is_null() {
        let text = parsed.to_string();
        (parsed, text)
    } else {
        (Value::String("started".to_owned()), "started".to_owned())
    }
}

pub(super) enum StreamKind {
    Terminal { terminal_id: String },
    HostEvents,
    Run,
    Reply,
}

pub(super) struct ActiveStream {
    pub(super) virtual_client: u64,
    pub(super) kind: StreamKind,
}

pub(super) enum DispatchOutcome {
    Now(Value),
    Stream {
        result: Value,
        stream_id: String,
        flush: Box<dyn FnOnce() + Send>,
    },
    Async,
}

pub(super) fn terminal_payload(event: HostEvent) -> Option<(Value, bool)> {
    Some(match event {
        HostEvent::TerminalSnapshot { id, seq, ansi } => (
            json!({
                "event": "snapshot",
                "id": id,
                "terminal_seq": seq,
                "data": base64::engine::general_purpose::STANDARD.encode(ansi),
            }),
            false,
        ),
        HostEvent::TerminalOutput { id, seq, bytes } => (
            json!({
                "event": "output",
                "id": id,
                "terminal_seq": seq,
                "data": base64::engine::general_purpose::STANDARD.encode(bytes),
            }),
            false,
        ),
        HostEvent::TerminalState {
            id,
            agent,
            state,
            title,
            cwd,
            custom_label,
            resume_command,
        } => (
            json!({
                "event": "state",
                "id": id,
                "agent": agent,
                "state": format!("{state:?}").to_lowercase(),
                "title": title,
                "custom_label": custom_label,
                "resume_command": resume_command,
                "cwd": cwd.map(|p| p.to_string_lossy().into_owned()),
            }),
            false,
        ),
        HostEvent::TerminalClosed { id, code } => (
            json!({
                "event": "closed",
                "id": id,
                "code": code,
            }),
            true,
        ),
        _ => return None,
    })
}

pub(super) struct BufferedStreamState {
    pub(super) ready: bool,
    pub(super) closed: bool,
    pub(super) buffered: Vec<Value>,
}

pub(super) fn compact_args(args: &Value) -> Vec<u8> {
    if args.is_null() {
        return b"{}".to_vec();
    }
    serde_json::to_vec(args).unwrap_or_else(|_| b"{}".to_vec())
}

pub(super) fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, (&'static str, String)> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ("invalid", format!("Missing {key}.")))
}

pub(super) fn u16_arg(args: &Value, key: &str) -> Result<u16, (&'static str, String)> {
    args.get(key)
        .and_then(Value::as_u64)
        .and_then(|value| u16::try_from(value).ok())
        .filter(|&value| value > 0)
        .ok_or_else(|| ("invalid", format!("Invalid {key}.")))
}

pub(super) fn subject_of(op: &str, args: &Value) -> String {
    match op {
        "terminal.input" => {
            let bytes = args.get("data").and_then(Value::as_str).map_or(0, str::len);
            let id = args.get("id").and_then(Value::as_str).unwrap_or("");
            format!("{id}: input, {bytes} bytes")
        }
        "terminal.resize" | "terminal.close" | "terminal.attach" => args
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        "terminal.open" => args
            .get("folder")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        op if app_requests::is_app_op(op) => app_requests::subject(args),
        op if remote_projects::is_project_op(op) => remote_projects::subject(args),
        "folder.list" | "folder.read" | "changes.get" => args
            .get("root")
            .or_else(|| args.get("path"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        "approval.answer" | "turn.steer" | "turn.stop" | "remote.turn.start"
        | "remote.turn.answer" => args
            .get("session")
            .or_else(|| args.get("run_id"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        "bot.state.get"
        | "bot.stop_all"
        | "bot.delegation.dispatch"
        | "bot.delegation.event"
        | "bot.delegation.answer"
        | "bot.delegation.cancel"
        | "bot.schedule.upsert"
        | "bot.schedule.set_enabled"
        | "bot.schedule.delete"
        | "bot.schedule.evaluate"
        | "bot.change.get"
        | "bot.change.push"
        | "bot.change.discard" => args
            .get("run_id")
            .or_else(|| args.get("delegation_id"))
            .or_else(|| args.get("schedule_id"))
            .or_else(|| args.get("bot_id"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        _ => String::new(),
    }
}
