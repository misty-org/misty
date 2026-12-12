// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong), src-tauri/src/engine/qoder_session.rs.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::host::process::{Child, ChildStdin, ChildStdout};
use serde_json::{json, Value};
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::Mutex as TokioMutex;
use tokio::time::{timeout, Instant};

#[path = "acp_framing.rs"]
mod framing;
pub(crate) use framing::{
    encode_ndjson, jsonrpc_error_response, jsonrpc_id_key, jsonrpc_notification, jsonrpc_request,
    jsonrpc_result_response, parse_acp_line, AcpLine, LineRouter,
};

const ACP_PROTOCOL_VERSION: u32 = 1;
pub(crate) const RPC_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
pub(crate) const SESSION_NEW_TIMEOUT: Duration = Duration::from_secs(90);
pub(crate) const SESSION_RESUME_TIMEOUT: Duration = Duration::from_secs(30);
const PROMPT_TRAILING_IDLE: Duration = Duration::from_millis(400);
const PROMPT_TRAILING_CAP: Duration = Duration::from_secs(2);
const CANCEL_SETTLE_TIMEOUT: Duration = Duration::from_secs(2);
pub(crate) const KILL_POLL: Duration = Duration::from_millis(150);
const POST_TERMINAL_DRAIN: Duration = Duration::from_millis(250);

pub(crate) const JSONRPC_METHOD_NOT_FOUND: i64 = -32601;
pub(crate) const JSONRPC_INVALID_PARAMS: i64 = -32602;
pub(crate) const JSONRPC_INTERNAL_ERROR: i64 = -32603;
pub(crate) const CANCELLED: &str = "ACP turn cancelled";

pub(crate) fn confine_path_to_workspace(
    workspace_root: &Path,
    requested: &str,
) -> Result<PathBuf, String> {
    let requested = requested.trim();
    if requested.is_empty() {
        return Err("empty path".to_string());
    }
    let root = if workspace_root.is_absolute() {
        workspace_root.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(workspace_root)
    };
    let root = super::gate_policy::real_path(&root).unwrap_or(root);
    let candidate = PathBuf::from(requested);
    let absolute = if candidate.is_absolute() {
        candidate
    } else {
        root.join(candidate)
    };
    let escapes = || {
        format!(
            "path '{}' escapes workspace root '{}'",
            requested,
            root.display()
        )
    };
    let resolved = super::gate_policy::real_path(&absolute).ok_or_else(escapes)?;
    if crate::files::agent_authorize::inside(&resolved, &root) {
        Ok(resolved)
    } else {
        Err(escapes())
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "serves the ACP agent's file requests inside the run's own folder, which need not be linked"
)]
pub(crate) fn handle_fs_read(workspace_root: &Path, params: &Value) -> Result<Value, String> {
    let path = params
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| "fs/read_text_file missing path".to_string())?;
    let confined = confine_path_to_workspace(workspace_root, path)?;
    let content = std::fs::read_to_string(&confined).map_err(|error| error.to_string())?;
    Ok(json!({ "content": content }))
}

#[allow(
    clippy::disallowed_methods,
    reason = "serves the ACP agent's file requests inside the run's own folder, which need not be linked"
)]
pub(crate) fn handle_fs_write(workspace_root: &Path, params: &Value) -> Result<Value, String> {
    let path = params
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| "fs/write_text_file missing path".to_string())?;
    let content = params
        .get("content")
        .and_then(Value::as_str)
        .ok_or_else(|| "fs/write_text_file missing content".to_string())?;
    let confined = confine_path_to_workspace(workspace_root, path)?;
    if let Some(parent) = confined.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(&confined, content).map_err(|error| error.to_string())?;
    Ok(json!({}))
}

pub(crate) fn answer_agent_request(
    workspace_root: &Path,
    id: &Value,
    method: &str,
    params: &Value,
) -> Value {
    match method {
        "session/request_permission" => jsonrpc_result_response(id, permission_declined(params)),
        "fs/read_text_file" => match handle_fs_read(workspace_root, params) {
            Ok(result) => jsonrpc_result_response(id, result),
            Err(message) => jsonrpc_error_response(id, JSONRPC_INVALID_PARAMS, &message),
        },
        "fs/write_text_file" => match handle_fs_write(workspace_root, params) {
            Ok(result) => jsonrpc_result_response(id, result),
            Err(message) => jsonrpc_error_response(id, JSONRPC_INVALID_PARAMS, &message),
        },
        _ => jsonrpc_error_response(id, JSONRPC_METHOD_NOT_FOUND, "Method not found"),
    }
}

pub(crate) fn permission_declined(params: &Value) -> Value {
    let reject = params
        .get("options")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|option| option.get("kind").and_then(Value::as_str) == Some("reject_once"))
        .and_then(|option| option.get("optionId").and_then(Value::as_str));
    match reject {
        Some(option) => json!({ "outcome": { "outcome": "selected", "optionId": option } }),
        None => json!({ "outcome": { "outcome": "cancelled" } }),
    }
}

pub(crate) fn initialize_params() -> Value {
    json!({
        "protocolVersion": ACP_PROTOCOL_VERSION,
        "clientCapabilities": {
            "fs": {
                "readTextFile": true,
                "writeTextFile": true,
            }
        }
    })
}

pub(crate) struct AcpProcess {
    pub(crate) stdin: Arc<TokioMutex<Option<ChildStdin>>>,
    reader: BufReader<ChildStdout>,
    line_buf: Vec<u8>,
    next_id: u64,
    pub(crate) reports_as: Option<String>,
    pub(crate) reports_in: Option<std::path::PathBuf>,
}

impl AcpProcess {
    pub(crate) fn new(stdin: Arc<TokioMutex<Option<ChildStdin>>>, stdout: ChildStdout) -> Self {
        Self {
            stdin,
            reader: BufReader::new(stdout),
            line_buf: Vec::new(),
            next_id: 1,
            reports_as: None,
            reports_in: None,
        }
    }

    pub(crate) async fn write_line(&mut self, value: &Value) -> Result<(), String> {
        let bytes = encode_ndjson(value)?;
        let mut stdin = self.stdin.lock().await;
        let handle = stdin
            .as_mut()
            .ok_or_else(|| "the ACP session's stdin is already closed".to_string())?;
        handle
            .write_all(&bytes)
            .await
            .map_err(|error| format!("failed to write ACP request: {error}"))?;
        handle
            .flush()
            .await
            .map_err(|error| format!("failed to flush ACP request: {error}"))?;
        Ok(())
    }

    pub(crate) async fn routed(
        &mut self,
        method: &str,
        params: Value,
        timeout_dur: impl Into<Option<Duration>>,
        killed: &AtomicBool,
        cancel_session_id: Option<&str>,
        router: &mut LineRouter<'_>,
    ) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let expected_key = id.to_string();
        self.write_line(&jsonrpc_request(id, method, params))
            .await?;
        let deadline = timeout_dur.into().map(|limit| Instant::now() + limit);
        let drain_trailing = method == "session/prompt";
        let mut settled: Option<Value> = None;
        let mut drain_deadline: Option<Instant> = None;
        let mut cancel_sent_at: Option<Instant> = None;
        loop {
            if killed.load(Ordering::SeqCst) {
                match (cancel_sent_at, cancel_session_id) {
                    (None, Some(session_id)) => {
                        let _ = self
                            .notify("session/cancel", json!({ "sessionId": session_id }))
                            .await;
                        cancel_sent_at = Some(Instant::now());
                    }
                    (None, None) => return Err(CANCELLED.to_string()),
                    (Some(sent), _) if sent.elapsed() > CANCEL_SETTLE_TIMEOUT => {
                        return Err(CANCELLED.to_string());
                    }
                    (Some(_), _) => {}
                }
            }
            let wait = if settled.is_some() {
                let cap_remaining = drain_deadline
                    .map(|until| until.saturating_duration_since(Instant::now()))
                    .unwrap_or(PROMPT_TRAILING_IDLE);
                if cap_remaining.is_zero() {
                    return Ok(settled.take().unwrap_or(Value::Null));
                }
                PROMPT_TRAILING_IDLE.min(cap_remaining)
            } else {
                let remaining =
                    deadline.map(|until| until.saturating_duration_since(Instant::now()));
                if remaining == Some(Duration::ZERO) {
                    return Err(format!("{method} timed out"));
                }
                remaining.map_or(KILL_POLL, |remaining| remaining.min(KILL_POLL))
            };

            let read = timeout(
                wait,
                super::read_line_capped(&mut self.reader, &mut self.line_buf),
            )
            .await;
            let bytes = match read {
                Ok(Ok(super::LineRead::Line(bytes))) => bytes,
                Ok(Ok(super::LineRead::Eof)) => {
                    return match settled.take() {
                        Some(result) => Ok(result),
                        None => Err(format!("{method} ended: ACP stdout closed")),
                    };
                }
                Ok(Ok(super::LineRead::TooLong)) => {
                    return Err(format!(
                        "{method} emitted a line over {} MiB without a newline; run terminated",
                        super::MAX_LINE_BYTES / (1024 * 1024),
                    ));
                }
                Ok(Err(error)) => {
                    return match settled.take() {
                        Some(result) => Ok(result),
                        None => Err(format!("{method} stdout error: {error}")),
                    };
                }
                Err(_) => {
                    if let Some(result) = settled.take() {
                        return Ok(result);
                    }
                    if deadline.is_some_and(|until| until <= Instant::now()) {
                        return Err(format!("{method} timed out"));
                    }
                    continue;
                }
            };
            let text = String::from_utf8_lossy(&bytes);
            let line = text.trim();
            if line.is_empty() {
                continue;
            }
            let Ok(value) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let parsed = parse_acp_line(&value);
            if let (Some(engine), AcpLine::Notification { method, params }) =
                (&self.reports_as, &parsed)
            {
                if method == "session/update" {
                    super::reported::acp_update_in(engine, self.reports_in.as_deref(), params);
                }
            }
            match parsed {
                AcpLine::Response {
                    id: response_id,
                    result,
                    error,
                } => {
                    if jsonrpc_id_key(&response_id).as_deref() != Some(expected_key.as_str()) {
                        continue;
                    }
                    if let Some(error) = error {
                        return Err(format!("rpc:{}:{method}: {}", error.code, error.message));
                    }
                    let result = result.unwrap_or(Value::Null);
                    if !drain_trailing {
                        return Ok(result);
                    }
                    settled = Some(result);
                    drain_deadline = Some(Instant::now() + PROMPT_TRAILING_CAP);
                }
                other => {
                    if let Some(response) = router(&other) {
                        self.write_line(&response).await?;
                    }
                }
            }
        }
    }

    async fn notify(&mut self, method: &str, params: Value) -> Result<(), String> {
        self.write_line(&jsonrpc_notification(method, params)).await
    }
}

pub(crate) struct SpawnedAcp {
    pub(crate) child: Child,
    pub(crate) acp: AcpProcess,
    pub(crate) stderr_buf: Arc<Mutex<String>>,
    #[cfg(windows)]
    pub(crate) _tree_guard: Option<Arc<super::job::KillOnCloseJob>>,
}

fn piped_acp(command: &mut Command, workspace: &Path) {
    command
        .current_dir(workspace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    command.process_group(0);
    #[cfg(windows)]
    super::hide_console(command);
}

pub(crate) fn spawn_piped_acp(
    command: &mut Command,
    label: &str,
    workspace: &Path,
) -> Result<SpawnedAcp, String> {
    piped_acp(command, workspace);
    let child = command
        .spawn()
        .map(Child::from)
        .map_err(|error| format!("failed to spawn {label}: {error}"))?;
    spawned_acp(child)
}

fn spawned_acp(mut child: Child) -> Result<SpawnedAcp, String> {
    #[cfg(windows)]
    let tree_guard = child.local().and_then(super::job::assign_kill_on_close);
    let (stdin, stdout, stderr) =
        match (child.stdin.take(), child.stdout.take(), child.stderr.take()) {
            (Some(stdin), Some(stdout), Some(stderr)) => (stdin, stdout, stderr),
            _ => {
                let _ = child.start_kill();
                return Err("missing stdio pipe after spawn".to_string());
            }
        };
    Ok(SpawnedAcp {
        child,
        acp: AcpProcess::new(Arc::new(TokioMutex::new(Some(stdin))), stdout),
        stderr_buf: super::spawn_stderr_capture(stderr),
        #[cfg(windows)]
        _tree_guard: tree_guard,
    })
}

pub(crate) async fn teardown(child: &mut Child) {
    if let Some(pid) = child.id() {
        super::kill_process_group(pid);
    }
    let _ = child.kill().await;
    let _ = timeout(POST_TERMINAL_DRAIN, child.wait()).await;
}

#[cfg(test)]
#[path = "acp_session_tests.rs"]
mod tests;
