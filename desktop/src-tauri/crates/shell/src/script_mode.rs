//! Restricted automation script shell (Milestone 13).
//!
//! Runs owner-approved automation scripts inside Misty's embedded `brush-core`
//! shell with:
//! - Mandatory `DOMAIN_AUTOMATION_SCRIPT` signature + SHA-256 verification
//!   of `script_text + "\n" + tools_json` immediately before every run.
//! - Disabled `sh`, `bash`, `eval`, `source`, `.`, `exec`, `xargs`, and
//!   arbitrary file execution (empty `PATH` + static and runtime guards).
//! - Built-in `json_get` JSON query helper.
//! - Built-in `misty <domain.action> '<json>'` command wired directly to the
//!   host daemon pipe (no sockets, no network, no ambient credentials).
//! - 16 KiB stdout cap and 2-minute default / 10-minute hard maximum timeout.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use brush_builtins::{BuiltinSet, ShellBuilderExt};
use brush_core::builtins::{self, ContentOptions, ContentType, SimpleCommand};
use brush_core::commands::ExecutionContext;
use brush_core::extensions::ShellExtensions;
use brush_core::results::ExecutionResult;
use brush_core::variables::ShellVariable;
use brush_core::{ProfileLoadBehavior, RcLoadBehavior, Shell};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use session::{verify_signed_record, VerifiedSignedRecord, DOMAIN_AUTOMATION_SCRIPT};
use sha2::{Digest, Sha256};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
pub const MAX_TIMEOUT: Duration = Duration::from_secs(600);
pub const MAX_STDOUT_BYTES: usize = 16 * 1024;
pub const MAX_STDERR_BYTES: usize = 16 * 1024;

const PIPE_ENV_VAR: &str = "__MISTY_SCRIPT_PIPE_ID";

const FORBIDDEN_COMMANDS: &[&str] = &[
    "sh", "bash", "zsh", "dash", "ksh", "fish", "eval", "source", ".", "exec", "xargs", "enable",
    "builtin", "command", "env", "nohup", "sudo", "su", "python", "python3", "node", "ruby",
    "perl", "curl", "wget", "nc", "ncat", "ssh", "scp", "rsync",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptError {
    SignatureInvalid(String),
    HashMismatch { expected: String, actual: String },
    ForbiddenCommand(String),
    Timeout(Duration),
    Runtime(String),
}

impl std::fmt::Display for ScriptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SignatureInvalid(msg) => write!(f, "Script signature check failed: {msg}"),
            Self::HashMismatch { expected, actual } => write!(
                f,
                "Script content hash mismatch (expected {expected}, got {actual})."
            ),
            Self::ForbiddenCommand(cmd) => {
                write!(f, "Command '{cmd}' is disabled in automation script mode.")
            }
            Self::Timeout(limit) => write!(
                f,
                "Automation script exceeded its {}s time limit.",
                limit.as_secs()
            ),
            Self::Runtime(msg) => write!(f, "Automation script error: {msg}"),
        }
    }
}

impl std::error::Error for ScriptError {}

/// In-process host daemon pipe used by the built-in `misty <domain.action> '<json>'` command.
/// Never touches a socket, network interface, or ambient credentials.
pub trait ScriptToolPipe: Send + Sync {
    fn call(&self, domain: &str, action: &str, params: &Value) -> Result<Value, String>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedScriptRequest {
    pub script_text: String,
    pub tools_json: String,
    pub expected_sha256: String,
    pub approval_signature: String,
    pub signer_user_present_jkt: String,
    /// Optional timeout in seconds; defaults to 120s and clamps at 600s.
    pub timeout_secs: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptRunOutcome {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
    pub timed_out: bool,
    pub verified_jkt: String,
    pub verified_sha256: String,
}

/// Exact canonical bytes hashed to compute `script_sha256`:
/// `script_text + "\n" + canonical_tools_json`.
pub fn canonical_script_payload(script_text: &str, tools_json: &str) -> Vec<u8> {
    let canonical_tools = serde_json::from_str::<Value>(tools_json)
        .ok()
        .map(|v| v.to_string())
        .unwrap_or_else(|| tools_json.to_owned());
    let mut bytes = Vec::with_capacity(script_text.len() + 1 + canonical_tools.len());
    bytes.extend_from_slice(script_text.as_bytes());
    bytes.push(b'\n');
    bytes.extend_from_slice(canonical_tools.as_bytes());
    bytes
}

/// Lowercase hex SHA-256 of `script_text + "\n" + canonical_tools_json`.
pub fn script_sha256_hex(script_text: &str, tools_json: &str) -> String {
    let digest = Sha256::digest(canonical_script_payload(script_text, tools_json));
    hex::encode(digest)
}

/// Locked canonical JSON payload signed under `DOMAIN_AUTOMATION_SCRIPT`:
/// `{"script_sha256":"<lowercase_hex>"}` (matching Go, Desktop, and Mobile byte-for-byte).
pub fn canonical_script_approval_payload(script_sha256: &str) -> Vec<u8> {
    serde_json::json!({
        "script_sha256": script_sha256.trim().to_ascii_lowercase(),
    })
    .to_string()
    .into_bytes()
}

/// Verifies BOTH SHA-256 match and owner's `DOMAIN_AUTOMATION_SCRIPT` signature
/// against `{"script_sha256":"<lowercase_hex>"}` immediately before every script execution.
/// Fails closed on any mismatch.
pub fn verify_signed_script(
    script_text: &str,
    tools_json: &str,
    expected_sha256: &str,
    approval_signature: &str,
    signer_user_present_jkt: &str,
) -> Result<VerifiedSignedRecord, ScriptError> {
    if script_text.trim().is_empty() {
        return Err(ScriptError::SignatureInvalid(
            "Script text is empty.".into(),
        ));
    }
    let actual_sha = script_sha256_hex(script_text, tools_json);
    let expected = expected_sha256.trim().to_ascii_lowercase();
    if expected.is_empty() || actual_sha != expected {
        return Err(ScriptError::HashMismatch {
            expected,
            actual: actual_sha,
        });
    }
    let payload = canonical_script_approval_payload(&actual_sha);
    verify_signed_record(
        approval_signature,
        DOMAIN_AUTOMATION_SCRIPT,
        &payload,
        signer_user_present_jkt,
    )
    .map_err(|_| {
        ScriptError::SignatureInvalid(
            "Script is missing a valid owner approval signature for this exact content and tool list."
                .into(),
        )
    })
}

/// Static pre-flight check rejecting forbidden commands (`sh`, `bash`, `eval`,
/// `source`, `xargs`, arbitrary path execution like `/bin/sh` or `./foo`).
pub fn validate_script_source(script: &str) -> Result<(), ScriptError> {
    for raw_line in script.lines() {
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        // Split on shell command separators (`;`, `&&`, `||`, `|`, `$(`, backticks)
        // outside single/double quotes and inspect the leading command word of each segment.
        for segment in split_command_segments(line) {
            let trimmed = segment.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Some(cmd) = first_command_word(trimmed) else {
                continue;
            };
            let lower = cmd.to_ascii_lowercase();
            if FORBIDDEN_COMMANDS.contains(&lower.as_str()) {
                return Err(ScriptError::ForbiddenCommand(cmd.to_owned()));
            }
            // Reject arbitrary executable paths (`/usr/bin/...`, `./script`, `../bin/x`).
            if cmd.contains('/') || cmd.contains('\\') {
                return Err(ScriptError::ForbiddenCommand(cmd.to_owned()));
            }
        }
    }
    Ok(())
}

fn strip_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if !in_single => escaped = true,
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '#' if !in_single && !in_double => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn split_command_segments(line: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if escaped {
            current.push(ch);
            escaped = false;
            i += 1;
            continue;
        }
        match ch {
            '\\' if !in_single => {
                escaped = true;
                current.push(ch);
            }
            '\'' if !in_double => {
                in_single = !in_single;
                current.push(ch);
            }
            '"' if !in_single => {
                in_double = !in_double;
                current.push(ch);
            }
            '$' if !in_single && chars.get(i + 1) == Some(&'(') => {
                segments.push(std::mem::take(&mut current));
                i += 2;
                continue;
            }
            '`' if !in_single => {
                segments.push(std::mem::take(&mut current));
            }
            ';' | '|' | '&' | '(' | ')' if !in_single && !in_double => {
                segments.push(std::mem::take(&mut current));
            }
            _ => current.push(ch),
        }
        i += 1;
    }
    if !current.trim().is_empty() {
        segments.push(current);
    }
    segments
}

fn first_command_word(segment: &str) -> Option<&str> {
    const KEYWORDS: &[&str] = &[
        "if", "then", "else", "elif", "fi", "for", "in", "do", "done", "while", "until", "case",
        "esac", "!", "{", "}", "local", "export", "readonly",
    ];
    for word in segment.split_whitespace() {
        if KEYWORDS.contains(&word) {
            continue;
        }
        // Skip shell variable assignments (`FOO=bar`).
        if let Some((lhs, _)) = word.split_once('=') {
            if !lhs.is_empty()
                && lhs.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !lhs.starts_with(|c: char| c.is_ascii_digit())
            {
                continue;
            }
        }
        return Some(word.trim_matches(|c| c == '"' || c == '\''));
    }
    None
}

// --- Per-execution host daemon pipe registry ---

struct PipeEntry {
    pipe: Arc<dyn ScriptToolPipe>,
    allowed_tools: Vec<String>,
}

static PIPE_REGISTRY: LazyLock<Mutex<HashMap<String, PipeEntry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static NEXT_PIPE_ID: AtomicU64 = AtomicU64::new(1);

struct PipeGuard(String);

impl PipeGuard {
    fn register(pipe: Arc<dyn ScriptToolPipe>, allowed_tools: Vec<String>) -> Self {
        let id = format!("pipe_{}", NEXT_PIPE_ID.fetch_add(1, Ordering::Relaxed));
        PIPE_REGISTRY
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(
                id.clone(),
                PipeEntry {
                    pipe,
                    allowed_tools,
                },
            );
        Self(id)
    }
}

impl Drop for PipeGuard {
    fn drop(&mut self) {
        PIPE_REGISTRY
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&self.0);
    }
}

// --- Built-in `json_get` command ---

/// Queries a JSON value using dot/bracket path syntax (e.g. `.items[0].title`, `.items.length`).
pub fn query_json(value: &Value, path: &str) -> Option<Value> {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed == "." {
        return Some(value.clone());
    }
    let rest = trimmed.strip_prefix('.').unwrap_or(trimmed);
    let mut current = value;
    for part in rest.split('.') {
        if part.is_empty() {
            continue;
        }
        if part == "length" {
            return match current {
                Value::Array(arr) => Some(Value::from(arr.len())),
                Value::Object(map) => Some(Value::from(map.len())),
                Value::String(s) => Some(Value::from(s.chars().count())),
                _ => None,
            };
        }
        // Handle `field[0]` or `[0]`
        let mut remainder = part;
        if let Some(bracket) = remainder.find('[') {
            let field = &remainder[..bracket];
            if !field.is_empty() {
                current = current.get(field)?;
            }
            remainder = &remainder[bracket..];
            while let Some(stripped) = remainder.strip_prefix('[') {
                let end = stripped.find(']')?;
                let idx: usize = stripped[..end].parse().ok()?;
                current = current.get(idx)?;
                remainder = &stripped[end + 1..];
            }
        } else {
            current = current.get(remainder)?;
        }
    }
    Some(current.clone())
}

struct JsonGetBuiltin;

impl SimpleCommand for JsonGetBuiltin {
    fn get_content(
        name: &str,
        _content_type: ContentType,
        _options: &ContentOptions,
    ) -> Result<String, brush_core::Error> {
        Ok(format!("{name}: {name} <path> [json]\n"))
    }

    fn execute<SE: ShellExtensions, I: Iterator<Item = S>, S: AsRef<str>>(
        context: ExecutionContext<'_, SE>,
        args: I,
    ) -> Result<ExecutionResult, brush_core::Error> {
        let collected: Vec<String> = args.map(|a| a.as_ref().to_owned()).collect();
        let Some(path) = collected.get(1) else {
            let _ = writeln!(context.stderr(), "json_get: usage: json_get <path> [json]");
            return Ok(ExecutionResult::new(2));
        };
        let raw = if let Some(inline) = collected.get(2) {
            inline.clone()
        } else {
            let mut buf = String::new();
            let _ = context.stdin().read_to_string(&mut buf);
            buf
        };
        let parsed: Value = match serde_json::from_str(raw.trim()) {
            Ok(val) => val,
            Err(err) => {
                let _ = writeln!(context.stderr(), "json_get: invalid JSON: {err}");
                return Ok(ExecutionResult::new(1));
            }
        };
        match query_json(&parsed, path) {
            Some(Value::String(s)) => {
                let _ = writeln!(context.stdout(), "{s}");
                Ok(ExecutionResult::new(0))
            }
            Some(Value::Null) | None => Ok(ExecutionResult::new(1)),
            Some(other) => {
                let _ = writeln!(context.stdout(), "{other}");
                Ok(ExecutionResult::new(0))
            }
        }
    }
}

// --- Built-in `misty` daemon pipe command ---

struct MistyPipeBuiltin;

impl SimpleCommand for MistyPipeBuiltin {
    fn get_content(
        name: &str,
        _content_type: ContentType,
        _options: &ContentOptions,
    ) -> Result<String, brush_core::Error> {
        Ok(format!("{name}: {name} <domain.action> '<json>'\n"))
    }

    fn execute<SE: ShellExtensions, I: Iterator<Item = S>, S: AsRef<str>>(
        context: ExecutionContext<'_, SE>,
        args: I,
    ) -> Result<ExecutionResult, brush_core::Error> {
        let collected: Vec<String> = args.map(|a| a.as_ref().to_owned()).collect();
        let Some(target) = collected.get(1) else {
            let _ = writeln!(
                context.stderr(),
                "misty: usage: misty <domain.action> '<json>'"
            );
            return Ok(ExecutionResult::new(2));
        };
        let Some((domain, action)) = target.split_once('.') else {
            let _ = writeln!(
                context.stderr(),
                "misty: action must be formatted as domain.action"
            );
            return Ok(ExecutionResult::new(2));
        };
        let params: Value = match collected.get(2) {
            Some(raw) if !raw.trim().is_empty() => match serde_json::from_str(raw) {
                Ok(val) => val,
                Err(err) => {
                    let _ = writeln!(context.stderr(), "misty: invalid JSON params: {err}");
                    return Ok(ExecutionResult::new(2));
                }
            },
            _ => Value::Object(Default::default()),
        };
        let pipe_id = context
            .shell
            .env()
            .get_str(PIPE_ENV_VAR, context.shell)
            .map(|cow| cow.into_owned())
            .unwrap_or_default();
        let entry = {
            let guard = PIPE_REGISTRY.lock().unwrap_or_else(|p| p.into_inner());
            guard
                .get(&pipe_id)
                .map(|e| (Arc::clone(&e.pipe), e.allowed_tools.clone()))
        };
        let Some((pipe, allowed_tools)) = entry else {
            let _ = writeln!(context.stderr(), "misty: daemon pipe is not attached");
            return Ok(ExecutionResult::new(1));
        };
        let full_name = format!("{domain}.{action}");
        if !allowed_tools.is_empty() && !allowed_tools.iter().any(|t| t == &full_name) {
            let _ = writeln!(
                context.stderr(),
                "misty: tool '{full_name}' is not in this script's approved tool list"
            );
            return Ok(ExecutionResult::new(126));
        }
        match pipe.call(domain, action, &params) {
            Ok(result) => {
                let _ = writeln!(context.stdout(), "{result}");
                Ok(ExecutionResult::new(0))
            }
            Err(err) => {
                let _ = writeln!(context.stderr(), "misty: {err}");
                Ok(ExecutionResult::new(1))
            }
        }
    }
}

struct DisabledBuiltin;

impl SimpleCommand for DisabledBuiltin {
    fn get_content(
        name: &str,
        _content_type: ContentType,
        _options: &ContentOptions,
    ) -> Result<String, brush_core::Error> {
        Ok(format!("{name}: disabled in automation script mode\n"))
    }

    fn execute<SE: ShellExtensions, I: Iterator<Item = S>, S: AsRef<str>>(
        context: ExecutionContext<'_, SE>,
        mut args: I,
    ) -> Result<ExecutionResult, brush_core::Error> {
        let name = args
            .next()
            .map(|a| a.as_ref().to_owned())
            .unwrap_or_else(|| "command".to_owned());
        let _ = writeln!(
            context.stderr(),
            "{name}: disabled in automation script mode"
        );
        Ok(ExecutionResult::new(126))
    }
}

fn read_capped(mut reader: std::io::PipeReader, cap: usize) -> (String, bool) {
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    let mut truncated = false;
    loop {
        match reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if out.len() < cap {
                    let take = n.min(cap - out.len());
                    out.extend_from_slice(&buf[..take]);
                    if take < n {
                        truncated = true;
                    }
                } else {
                    truncated = true;
                }
            }
        }
    }
    (String::from_utf8_lossy(&out).into_owned(), truncated)
}

fn null_input() -> std::io::Result<std::fs::File> {
    std::fs::File::open(if cfg!(windows) { "NUL" } else { "/dev/null" })
}

/// Verifies the owner's `DOMAIN_AUTOMATION_SCRIPT` signature and SHA-256,
/// validates the script against forbidden commands, and executes it inside
/// Misty's locked automation script shell.
pub async fn run_signed_script(
    request: &SignedScriptRequest,
    pipe: Arc<dyn ScriptToolPipe>,
) -> Result<ScriptRunOutcome, ScriptError> {
    let verified = verify_signed_script(
        &request.script_text,
        &request.tools_json,
        &request.expected_sha256,
        &request.approval_signature,
        &request.signer_user_present_jkt,
    )?;
    validate_script_source(&request.script_text)?;

    let allowed_tools: Vec<String> = serde_json::from_str(&request.tools_json)
        .map_err(|err| ScriptError::Runtime(format!("Invalid script tools_json: {err}")))?;
    let timeout = request
        .timeout_secs
        .map(Duration::from_secs)
        .unwrap_or(DEFAULT_TIMEOUT)
        .clamp(Duration::from_secs(1), MAX_TIMEOUT);

    let guard = PipeGuard::register(pipe, allowed_tools);
    let pipe_id = guard.0.clone();

    let (stdout_read, stdout_write) =
        std::io::pipe().map_err(|err| ScriptError::Runtime(err.to_string()))?;
    let (stderr_read, stderr_write) =
        std::io::pipe().map_err(|err| ScriptError::Runtime(err.to_string()))?;

    let stdout_task =
        tokio::task::spawn_blocking(move || read_capped(stdout_read, MAX_STDOUT_BYTES));
    let stderr_task =
        tokio::task::spawn_blocking(move || read_capped(stderr_read, MAX_STDERR_BYTES));

    let script_text = request.script_text.clone();
    let exec_future = async move {
        let mut shell = Shell::builder()
            .default_builtins(BuiltinSet::BashMode)
            .profile(ProfileLoadBehavior::Skip)
            .rc(RcLoadBehavior::Skip)
            .shell_name("misty-script".to_owned())
            .command_string_mode(true)
            .build()
            .await
            .map_err(|err| ScriptError::Runtime(err.to_string()))?;

        // Strip PATH so no external host binaries can ever be resolved or executed.
        shell
            .env_mut()
            .set_global("PATH", ShellVariable::new(""))
            .map_err(|err| ScriptError::Runtime(err.to_string()))?;
        shell
            .env_mut()
            .set_global(PIPE_ENV_VAR, ShellVariable::new(pipe_id))
            .map_err(|err| ScriptError::Runtime(err.to_string()))?;

        // Disable dangerous builtins explicitly in runtime registry.
        for name in [
            "eval", "source", ".", "exec", "enable", "builtin", "command", "sh", "bash", "xargs",
        ] {
            shell.register_builtin(name, builtins::simple_builtin::<DisabledBuiltin, _>());
        }
        shell.register_builtin("json_get", builtins::simple_builtin::<JsonGetBuiltin, _>());
        shell.register_builtin("misty", builtins::simple_builtin::<MistyPipeBuiltin, _>());

        let files = shell.open_files_mut();
        files.set_fd(
            0,
            null_input()
                .map_err(|err| ScriptError::Runtime(err.to_string()))?
                .into(),
        );
        files.set_fd(1, stdout_write.into());
        files.set_fd(2, stderr_write.into());

        let result = shell
            .run_dash_c_command(script_text)
            .await
            .map_err(|err| ScriptError::Runtime(err.to_string()))?;
        Ok::<i32, ScriptError>(i32::from(u8::from(result.exit_code)))
    };

    let (exit_code, timed_out) = match tokio::time::timeout(timeout, exec_future).await {
        Ok(Ok(code)) => (code, false),
        Ok(Err(err)) => {
            drop(guard);
            return Err(err);
        }
        Err(_) => (124, true),
    };
    drop(guard);

    let (stdout, stdout_truncated) = stdout_task.await.unwrap_or_default();
    let (stderr, _) = stderr_task.await.unwrap_or_default();

    Ok(ScriptRunOutcome {
        exit_code,
        stdout,
        stderr,
        stdout_truncated,
        timed_out,
        verified_jkt: verified.jkt,
        verified_sha256: script_sha256_hex(&request.script_text, &request.tools_json),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use session::ProofKey;

    struct FakePipe;
    impl ScriptToolPipe for FakePipe {
        fn call(&self, domain: &str, action: &str, params: &Value) -> Result<Value, String> {
            match (domain, action) {
                ("calendar", "read") => Ok(json!({
                    "items": [{ "title": "Math Midterm", "due": "2026-12-25" }],
                    "from": params["from"],
                })),
                _ => Err(format!("unexpected tool {domain}.{action}")),
            }
        }
    }

    fn signed_request(
        key: &ProofKey,
        script: &str,
        tools_json: &str,
        timeout_secs: Option<u64>,
    ) -> SignedScriptRequest {
        let sha = script_sha256_hex(script, tools_json);
        let payload = canonical_script_approval_payload(&sha);
        assert_eq!(
            String::from_utf8(payload.clone()).unwrap(),
            format!(r#"{{"script_sha256":"{sha}"}}"#)
        );
        let sig = key
            .sign_record(DOMAIN_AUTOMATION_SCRIPT, &payload, 1, 1_790_000_000)
            .unwrap();
        SignedScriptRequest {
            script_text: script.to_owned(),
            tools_json: tools_json.to_owned(),
            expected_sha256: sha,
            approval_signature: sig,
            signer_user_present_jkt: key.thumbprint().to_owned(),
            timeout_secs,
        }
    }

    #[tokio::test]
    async fn signed_script_runs_misty_pipe_and_json_get_cleanly() {
        let key = ProofKey::generate().unwrap();
        let script = r#"
RES=$(misty calendar.read '{"from":"2026-12-23","to":"2026-12-30"}')
TITLE=$(json_get .items[0].title "$RES")
COUNT=$(printf '%s' "$RES" | json_get .items.length)
printf '%s (%s)\n' "$TITLE" "$COUNT"
"#;
        let req = signed_request(&key, script, r#"["calendar.read"]"#, Some(10));
        let outcome = run_signed_script(&req, Arc::new(FakePipe)).await.unwrap();
        assert_eq!(outcome.exit_code, 0, "stderr: {}", outcome.stderr);
        assert_eq!(outcome.stdout.trim(), "Math Midterm (1)");
        assert!(!outcome.stdout_truncated);
        assert!(!outcome.timed_out);
    }

    #[tokio::test]
    async fn tampered_script_or_tools_or_wrong_signer_is_refused() {
        let owner = ProofKey::generate().unwrap();
        let attacker = ProofKey::generate().unwrap();
        let mut req = signed_request(&owner, "echo ok", r#"["calendar.read"]"#, Some(5));

        req.script_text = "echo tampered".into();
        assert!(matches!(
            run_signed_script(&req, Arc::new(FakePipe)).await,
            Err(ScriptError::HashMismatch { .. })
        ));

        let mut wrong_key = signed_request(&owner, "echo ok", r#"["calendar.read"]"#, Some(5));
        wrong_key.signer_user_present_jkt = attacker.thumbprint().to_owned();
        assert!(matches!(
            run_signed_script(&wrong_key, Arc::new(FakePipe)).await,
            Err(ScriptError::SignatureInvalid(_))
        ));

        let mut wrong_tools = signed_request(&owner, "echo ok", r#"["calendar.read"]"#, Some(5));
        wrong_tools.tools_json = r#"["calendar.read","memory.write"]"#.into();
        assert!(matches!(
            run_signed_script(&wrong_tools, Arc::new(FakePipe)).await,
            Err(ScriptError::HashMismatch { .. })
        ));
    }

    #[tokio::test]
    async fn forbidden_commands_and_arbitrary_file_execution_are_refused() {
        let owner = ProofKey::generate().unwrap();
        for bad in [
            "sh -c 'echo hi'",
            "bash -c 'echo hi'",
            "eval 'echo hi'",
            "source /etc/profile",
            "xargs echo",
            "/bin/echo hi",
            "./malicious.sh",
        ] {
            let req = signed_request(&owner, bad, "[]", Some(5));
            assert!(
                matches!(
                    run_signed_script(&req, Arc::new(FakePipe)).await,
                    Err(ScriptError::ForbiddenCommand(_))
                ),
                "expected forbidden for: {bad}"
            );
        }
    }

    #[tokio::test]
    async fn stdout_is_capped_at_16_kib_and_unapproved_tools_fail() {
        let owner = ProofKey::generate().unwrap();
        let unapproved = signed_request(
            &owner,
            r#"misty memory.read '{"path":"about-me.md"}'"#,
            r#"["calendar.read"]"#,
            Some(5),
        );
        let outcome = run_signed_script(&unapproved, Arc::new(FakePipe))
            .await
            .unwrap();
        assert_eq!(outcome.exit_code, 126);
        assert!(outcome.stderr.contains("not in this script's approved"));

        let noisy = signed_request(
            &owner,
            "i=0; while [ $i -lt 500 ]; do printf '0123456789abcdef0123456789abcdef0123456789abcdef\n'; i=$((i+1)); done",
            "[]",
            Some(10),
        );
        let out = run_signed_script(&noisy, Arc::new(FakePipe)).await.unwrap();
        assert!(out.stdout_truncated);
        assert!(out.stdout.len() <= MAX_STDOUT_BYTES);
    }
}
