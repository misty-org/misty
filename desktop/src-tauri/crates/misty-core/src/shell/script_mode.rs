//! Restricted automation script shell (Milestone 13).
//!
//! Runs owner-approved automation scripts inside Misty's embedded `brush-core`
//! shell with:
//! - Mandatory `DOMAIN_AUTOMATION_SCRIPT` signature + SHA-256 verification
//!   of `script_text + "\n" + tools_json` immediately before every run.
//! - A program of its own inside the operating system's command lock: no
//!   network, no files but an empty folder that goes away afterwards, and an
//!   end when its time is up or its owner stops it, whatever it is doing.
//! - Disabled `sh`, `bash`, `eval`, `source`, `.`, `exec`, `xargs`, and
//!   arbitrary file execution (empty `PATH` + static and runtime guards).
//! - Built-in `json_get` JSON query helper.
//! - Built-in `misty <domain.action> '<json>'` command, which asks the
//!   background program over the script's own input and output.
//! - 16 KiB stdout cap and 2-minute default / 10-minute hard maximum timeout.

use std::io::{BufRead, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use brush_builtins::{BuiltinSet, ShellBuilderExt};
use brush_core::builtins::{self, ContentOptions, ContentType, SimpleCommand};
use brush_core::commands::ExecutionContext;
use brush_core::extensions::ShellExtensions;
use brush_core::results::ExecutionResult;
use brush_core::variables::ShellVariable;
use brush_core::{ProfileLoadBehavior, RcLoadBehavior, Shell};
use crate::files::sandbox::{run_locked_talk, CommandLockConfig, Talk};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use crate::auth::{verify_signed_record, VerifiedSignedRecord, DOMAIN_AUTOMATION_SCRIPT};
use sha2::{Digest, Sha256};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
pub const MAX_TIMEOUT: Duration = Duration::from_secs(600);
pub const MAX_STDOUT_BYTES: usize = 16 * 1024;
pub const MAX_STDERR_BYTES: usize = 16 * 1024;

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

/// What answers the built-in `misty <domain.action> '<json>'` command, in the background program.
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

/// What a script's program and the background program say to each other, one line each.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Line {
    /// The first line the program hears.
    Run(String),
    Call {
        tool: String,
        params: Value,
    },
    Answer {
        exit_code: u8,
        text: String,
    },
    /// Output of the script, in hex, for a piece can end inside a letter.
    Out(String),
    Err(String),
    Ended(i32),
}

impl Line {
    fn read(line: &str) -> Option<Self> {
        serde_json::from_str(line).ok()
    }
}

impl std::fmt::Display for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&serde_json::to_string(self).map_err(|_| std::fmt::Error)?)
    }
}

/// One question to the background program at a time, or two answers would get mixed up.
static ASKING: Mutex<()> = Mutex::new(());

fn say(line: &Line) -> std::io::Result<()> {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{line}")?;
    out.flush()
}

fn hear() -> std::io::Result<Line> {
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    Line::read(&line).ok_or_else(|| std::io::ErrorKind::InvalidData.into())
}

fn ask(tool: String, params: Value) -> std::io::Result<(u8, String)> {
    let _one = ASKING.lock().unwrap_or_else(PoisonError::into_inner);
    say(&Line::Call { tool, params })?;
    match hear()? {
        Line::Answer { exit_code, text } => Ok((exit_code, text)),
        _ => Err(std::io::ErrorKind::InvalidData.into()),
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
        let (exit_code, text) = ask(format!("{domain}.{action}"), params)
            .unwrap_or_else(|_| (1, "Misty can't be reached".to_owned()));
        let _ = if exit_code == 0 {
            writeln!(context.stdout(), "{text}")
        } else {
            writeln!(context.stderr(), "misty: {text}")
        };
        Ok(ExecutionResult::new(exit_code))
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

/// Passes on what the script says, up to one byte more than counts, and reads the rest so that it never waits.
fn pass_on(mut said: std::io::PipeReader, most: usize, line: fn(String) -> Line) {
    let (mut part, mut left) = ([0u8; 4096], most + 1);
    while let Ok(count @ 1..) = said.read(&mut part) {
        let count = count.min(left);
        if count > 0 && say(&line(hex::encode(&part[..count]))).is_err() {
            return;
        }
        left -= count;
    }
}

fn null_input() -> std::io::Result<std::fs::File> {
    std::fs::File::open(if cfg!(windows) { "NUL" } else { "/dev/null" })
}

async fn run_text(
    script: String,
    stdout: std::io::PipeWriter,
    stderr: std::io::PipeWriter,
) -> Result<i32, brush_core::Error> {
    let mut shell = Shell::builder()
        .default_builtins(BuiltinSet::BashMode)
        .profile(ProfileLoadBehavior::Skip)
        .rc(RcLoadBehavior::Skip)
        .shell_name("misty-script".to_owned())
        .command_string_mode(true)
        .build()
        .await?;
    // Strip PATH so that no other program is found by its name.
    shell.env_mut().set_global("PATH", ShellVariable::new(""))?;
    for name in [
        "eval", "source", ".", "exec", "enable", "builtin", "command", "sh", "bash", "xargs",
    ] {
        shell.register_builtin(name, builtins::simple_builtin::<DisabledBuiltin, _>());
    }
    shell.register_builtin("json_get", builtins::simple_builtin::<JsonGetBuiltin, _>());
    shell.register_builtin("misty", builtins::simple_builtin::<MistyPipeBuiltin, _>());
    let files = shell.open_files_mut();
    files.set_fd(0, null_input()?.into());
    files.set_fd(1, stdout.into());
    files.set_fd(2, stderr.into());
    let result = shell.run_dash_c_command(script).await?;
    Ok(i32::from(u8::from(result.exit_code)))
}

/// The script's own program. `run_signed_script` starts it inside the command lock.
pub fn run_here() -> i32 {
    let run = || -> Result<i32, Box<dyn std::error::Error>> {
        let Line::Run(script) = hear()? else {
            return Err("nothing to run".into());
        };
        let (stdout, says) = std::io::pipe()?;
        let (stderr, complains) = std::io::pipe()?;
        let out = std::thread::spawn(move || pass_on(stdout, MAX_STDOUT_BYTES, Line::Out));
        let err = std::thread::spawn(move || pass_on(stderr, MAX_STDERR_BYTES, Line::Err));
        let code = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?
            .block_on(run_text(script, says, complains))?;
        let _ = (out.join(), err.join());
        say(&Line::Ended(code))?;
        Ok(code)
    };
    match run() {
        Ok(_) => 0,
        Err(error) => {
            eprintln!("misty-script: {error}");
            1
        }
    }
}

/// What the script's program said, as the background program heard it.
#[derive(Default)]
struct Said {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    ended: Option<i32>,
}

fn add(kept: &mut Vec<u8>, piece: &str, most: usize) {
    let piece = hex::decode(piece).unwrap_or_default();
    // One byte more tells that there was more.
    let room = (most + 1).saturating_sub(kept.len());
    kept.extend_from_slice(&piece[..piece.len().min(room)]);
}

fn cut(mut kept: Vec<u8>, most: usize) -> (String, bool) {
    let more = kept.len() > most;
    kept.truncate(most);
    (String::from_utf8_lossy(&kept).into_owned(), more)
}

/// The script's program is locked but runs whatever the script says, so what it may use is decided here.
fn answer_call(
    pipe: &dyn ScriptToolPipe,
    allowed_tools: &[String],
    tool: &str,
    params: &Value,
) -> Line {
    let refused = |exit_code, text| Line::Answer { exit_code, text };
    let Some((domain, action)) = tool.split_once('.') else {
        return refused(2, format!("'{tool}' isn't a tool"));
    };
    // Reading the rules of a page is what every run does first, so it needs no approval of its own.
    if tool != "permissions.read" && !allowed_tools.iter().any(|allowed| allowed == tool) {
        return refused(
            126,
            format!("tool '{tool}' is not in this script's approved tool list"),
        );
    }
    match pipe.call(domain, action, params) {
        Ok(result) => Line::Answer {
            exit_code: 0,
            text: result.to_string(),
        },
        Err(why) => refused(1, why),
    }
}

/// How the program that runs a script is started: Misty's background program with `script`.
#[derive(Debug, Clone)]
pub struct ScriptProgram {
    pub path: PathBuf,
    pub args: Vec<String>,
}

/// Turns true when whoever waits for a script no longer does, also when only its future is dropped.
struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Verifies the owner's `DOMAIN_AUTOMATION_SCRIPT` signature and SHA-256,
/// validates the script against forbidden commands, and runs it as a program
/// of its own in the command lock. Dropping the future ends the program.
pub async fn run_signed_script(
    request: &SignedScriptRequest,
    pipe: Arc<dyn ScriptToolPipe>,
    program: &ScriptProgram,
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

    let failed = |err: std::io::Error| ScriptError::Runtime(err.to_string());
    let place = tempfile::tempdir().map_err(failed)?;
    let (files, home) = (place.path().join("files"), place.path().join("home"));
    std::fs::create_dir(&files).map_err(failed)?;
    std::fs::create_dir(&home).map_err(failed)?;
    let config = CommandLockConfig {
        project_copy_root: files,
        work_dir: None,
        scratch_dir: home,
        env: Vec::new(),
        readonly_caches: vec![program.path.clone()],
        allowed_network_hosts: Vec::new(),
        allow_network: false,
        timeout_secs: timeout.as_secs(),
        trial_enabled: false,
    };

    let said = Arc::new(Mutex::new(Said::default()));
    let talk = {
        let said = Arc::clone(&said);
        let lock = move |change: &dyn Fn(&mut Said)| {
            change(&mut said.lock().unwrap_or_else(PoisonError::into_inner));
            None
        };
        Talk {
            first: Line::Run(request.script_text.clone()).to_string(),
            answer: Arc::new(move |line| match Line::read(line)? {
                Line::Call { tool, params } => {
                    Some(answer_call(pipe.as_ref(), &allowed_tools, &tool, &params).to_string())
                }
                Line::Out(piece) => lock(&|said| add(&mut said.stdout, &piece, MAX_STDOUT_BYTES)),
                Line::Err(piece) => lock(&|said| add(&mut said.stderr, &piece, MAX_STDERR_BYTES)),
                Line::Ended(code) => lock(&|said| said.ended = Some(code)),
                Line::Run(_) | Line::Answer { .. } => None,
            }),
        }
    };

    let stop = StopOnDrop(Arc::new(AtomicBool::new(false)));
    let (stopped, program) = (Arc::clone(&stop.0), program.clone());
    let ran = tokio::task::spawn_blocking(move || {
        let _place = place;
        let path = program.path.to_string_lossy();
        run_locked_talk(&path, &program.args, &config, &stopped, talk)
    })
    .await
    .map_err(|err| ScriptError::Runtime(err.to_string()))?
    .map_err(ScriptError::Runtime)?;
    drop(stop);
    if let Some(why) = ran.cannot_run_here_reason {
        return Err(ScriptError::Runtime(why));
    }

    let said = std::mem::take(&mut *said.lock().unwrap_or_else(PoisonError::into_inner));
    let exit_code = match said.ended {
        _ if ran.timed_out => 124,
        Some(code) => code,
        None => {
            return Err(ScriptError::Runtime(format!(
                "its program ended early: {}",
                ran.stderr.trim()
            )));
        }
    };
    let (stdout, stdout_truncated) = cut(said.stdout, MAX_STDOUT_BYTES);
    let (stderr, _) = cut(said.stderr, MAX_STDERR_BYTES);
    Ok(ScriptRunOutcome {
        exit_code,
        stdout,
        stderr,
        stdout_truncated,
        timed_out: ran.timed_out,
        verified_jkt: verified.jkt,
        verified_sha256: script_sha256_hex(&request.script_text, &request.tools_json),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use crate::auth::ProofKey;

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

    #[test]
    #[ignore = "it is what `run_script` starts"]
    fn the_program_of_a_script() {
        assert_eq!(run_here(), 0);
    }

    async fn run_script(request: &SignedScriptRequest) -> Result<ScriptRunOutcome, ScriptError> {
        let stand_in = "script_mode::tests::the_program_of_a_script";
        let program = ScriptProgram {
            path: std::env::current_exe().unwrap(),
            args: ["--ignored", "--exact", stand_in, "--nocapture"]
                .map(str::to_owned)
                .to_vec(),
        };
        run_signed_script(request, Arc::new(FakePipe), &program).await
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
        let outcome = run_script(&req).await.unwrap();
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
            run_script(&req).await,
            Err(ScriptError::HashMismatch { .. })
        ));

        let mut wrong_key = signed_request(&owner, "echo ok", r#"["calendar.read"]"#, Some(5));
        wrong_key.signer_user_present_jkt = attacker.thumbprint().to_owned();
        assert!(matches!(
            run_script(&wrong_key).await,
            Err(ScriptError::SignatureInvalid(_))
        ));

        let mut wrong_tools = signed_request(&owner, "echo ok", r#"["calendar.read"]"#, Some(5));
        wrong_tools.tools_json = r#"["calendar.read","memory.remember"]"#.into();
        assert!(matches!(
            run_script(&wrong_tools).await,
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
                    run_script(&req).await,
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
            r#"misty memory.open '{"id":"fact_1"}'"#,
            r#"["calendar.read"]"#,
            Some(5),
        );
        let outcome = run_script(&unapproved).await.unwrap();
        assert_eq!(outcome.exit_code, 126);
        assert!(outcome.stderr.contains("not in this script's approved"));

        let noisy = signed_request(
            &owner,
            "i=0; while [ $i -lt 500 ]; do printf '0123456789abcdef0123456789abcdef0123456789abcdef\n'; i=$((i+1)); done",
            "[]",
            Some(10),
        );
        let out = run_script(&noisy).await.unwrap();
        assert!(out.stdout_truncated);
        assert!(out.stdout.len() <= MAX_STDOUT_BYTES);
    }

    #[tokio::test]
    async fn a_script_that_never_pauses_ends_with_its_time() {
        let key = ProofKey::generate().unwrap();
        let req = signed_request(&key, "echo begun; while :; do :; done", "[]", Some(2));
        let began = std::time::Instant::now();
        let out = run_script(&req).await.unwrap();
        assert!(out.timed_out && out.exit_code == 124, "{out:?}");
        assert_eq!(out.stdout.trim(), "begun");
        assert!(began.elapsed() < Duration::from_secs(12));
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[tokio::test]
    async fn a_script_nobody_waits_for_ends() {
        let key = ProofKey::generate().unwrap();
        let (calls, called) = std::sync::mpsc::channel();
        struct Counts(Mutex<std::sync::mpsc::Sender<()>>);
        impl ScriptToolPipe for Counts {
            fn call(&self, _: &str, _: &str, _: &Value) -> Result<Value, String> {
                let _ = self.0.lock().unwrap().send(());
                Ok(Value::Null)
            }
        }
        let req = signed_request(
            &key,
            "while :; do misty calendar.read '{}'; done",
            r#"["calendar.read"]"#,
            Some(60),
        );
        let program = ScriptProgram {
            path: std::env::current_exe().unwrap(),
            args: [
                "--ignored",
                "--exact",
                "script_mode::tests::the_program_of_a_script",
                "--nocapture",
            ]
            .map(str::to_owned)
            .to_vec(),
        };
        let running = run_signed_script(&req, Arc::new(Counts(Mutex::new(calls))), &program);
        let gave_up = tokio::time::timeout(Duration::from_secs(8), running).await;
        assert!(gave_up.is_err(), "it goes on until it is stopped");
        assert!(called.try_iter().count() > 0, "it was really running");
        // The other end of the channel goes away with the script's program.
        let ended = tokio::task::spawn_blocking(move || loop {
            match called.recv_timeout(Duration::from_secs(5)) {
                Ok(()) => {}
                Err(why) => return why,
            }
        });
        assert_eq!(
            ended.await.unwrap(),
            std::sync::mpsc::RecvTimeoutError::Disconnected
        );
    }

    /// The names a script may not use can be hidden from the check before it runs, so the lock has to hold too.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[tokio::test]
    async fn a_script_reaches_no_files_and_no_network_however_it_tries() {
        let key = ProofKey::generate().unwrap();
        let mine = tempfile::tempdir().unwrap();
        let secret = mine.path().join("secret.txt");
        std::fs::write(&secret, "TOP SECRET").unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let script = format!(
            "s='{secret}'; p=/bin/cat; b=/bin/bash
             $p \"$s\"; while read -r line; do echo \"$line\"; done < \"$s\"
             echo changed > \"$s\"; echo new > '{folder}/new.txt'
             $b -c 'echo hi > /dev/tcp/127.0.0.1/{port}'
             echo '{{\"call\":{{\"tool\":\"memory.open\",\"params\":{{}}}}}}' > /dev/fd/1
             echo kept > here.txt; read -r line < here.txt; echo \"$line\"",
            secret = secret.display(),
            folder = mine.path().display(),
        );
        let out = run_script(&signed_request(&key, &script, "[]", Some(20)))
            .await
            .unwrap();
        assert!(!out.stdout.contains("SECRET"), "{out:?}");
        assert!(out.stdout.contains("kept"), "its own folder works: {out:?}");
        assert_eq!(std::fs::read_to_string(&secret).unwrap(), "TOP SECRET");
        assert!(!mine.path().join("new.txt").exists());
        assert!(listener.accept().is_err(), "it reached the network");
    }
}
