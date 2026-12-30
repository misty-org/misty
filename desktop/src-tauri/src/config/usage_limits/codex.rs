use std::future::Future;
use std::pin::Pin;
use std::process::Stdio;
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use super::{
    clamp_percent, net, timestamp_ms, title_case, Credits, LimitWindow, ResetCredit, ResetCredits,
    KIND_OTHER, KIND_SESSION, KIND_WEEKLY, SESSION_WINDOW_SECONDS, WEEKLY_WINDOW_SECONDS,
};

const READ_TIMEOUT: Duration = Duration::from_secs(20);
const RESET_HTTP_TIMEOUT_SECS: u64 = 15;
const RESET_LIST_TIMEOUT_SECS: u64 = 5;
const MAX_AUTH_FILE_BYTES: u64 = 256 * 1024;
const MAX_RPC_LINE_BYTES: usize = 512 * 1024;
const MAX_RESET_CREDITS: usize = 32;
const MAIN_LIMIT_ID: &str = "codex";
const RESET_CREDITS_LIST_URL: &str =
    "https://chatgpt.com/backend-api/wham/rate-limit-reset-credits";
const RESET_CREDITS_CONSUME_URL: &str =
    "https://chatgpt.com/backend-api/wham/rate-limit-reset-credits/consume";

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Debug, Clone, PartialEq)]
pub enum CodexFailure {
    NotInstalled,
    SignedOut,
    Offline(Option<String>),
    Error(String),
}

pub trait CodexSource: Send + Sync {
    fn read_rate_limits(&self) -> BoxFuture<'_, Result<Value, CodexFailure>>;
}

pub struct CodexAppServer;

impl CodexSource for CodexAppServer {
    fn read_rate_limits(&self) -> BoxFuture<'_, Result<Value, CodexFailure>> {
        Box::pin(read_through_app_server())
    }
}

fn command_for(program: &std::path::Path) -> tokio::process::Command {
    #[cfg(windows)]
    {
        let wrapper = program
            .extension()
            .and_then(|ending| ending.to_str())
            .is_some_and(|ending| {
                ending.eq_ignore_ascii_case("cmd") || ending.eq_ignore_ascii_case("bat")
            });
        if wrapper {
            let mut command = tokio::process::Command::new("cmd");
            command.arg("/c").arg(program);
            return command;
        }
    }
    tokio::process::Command::new(program)
}

async fn invoke_codex(program: &std::path::Path, strip_proxy: bool) -> Result<Value, CodexFailure> {
    use crate::config::host::AppServerError;
    let mut command = command_for(program);
    command
        .arg("app-server")
        .envs(crate::config::support::child_env())
        .env("GIT_TERMINAL_PROMPT", "0");
    if strip_proxy {
        net::strip_proxy_env(&mut command);
    }
    let call = crate::config::host::host().codex_app_server_call;
    call(command, "account/rateLimits/read", READ_TIMEOUT)
        .await
        .map_err(|error| match error {
            AppServerError::NotInstalled => CodexFailure::NotInstalled,
            AppServerError::Refused { message } => classify_error(&json!({ "message": message })),
            AppServerError::Failed(reason) => {
                if net::is_proxy_auth_error(&reason) {
                    CodexFailure::Error(net::PROXY_AUTH_MESSAGE.into())
                } else if net::is_proxy_connect_error(&reason) {
                    CodexFailure::Offline(None)
                } else {
                    CodexFailure::Error(net::sanitize_error(&reason))
                }
            }
        })
}

async fn read_through_app_server() -> Result<Value, CodexFailure> {
    let program =
        crate::config::support::find_program("codex").ok_or(CodexFailure::NotInstalled)?;
    let explicit = net::active_explicit_proxy();
    match invoke_codex(&program, false).await {
        Ok(body) => Ok(body),
        Err(CodexFailure::Offline(_)) => {
            if let Some(host) = explicit {
                return Err(CodexFailure::Offline(Some(
                    net::explicit_proxy_offline_message(&host),
                )));
            }
            if net::has_inherited_proxy() {
                return invoke_codex(&program, true).await;
            }
            Err(CodexFailure::Offline(None))
        }
        Err(other) => Err(other),
    }
}

pub fn classify_error(error: &Value) -> CodexFailure {
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    if net::is_proxy_auth_error(message) {
        return CodexFailure::Error(net::PROXY_AUTH_MESSAGE.into());
    }
    let lower = message.to_ascii_lowercase();
    let signed_out = [
        "auth",
        "login",
        "logged in",
        "sign in",
        "api key",
        "chatgpt account",
    ];
    if signed_out.iter().any(|needle| lower.contains(needle)) {
        return CodexFailure::SignedOut;
    }
    let offline = [
        "network",
        "connect",
        "timed out",
        "timeout",
        "dns",
        "offline",
        "error sending request",
        "proxyconnect",
        "connection refused",
        "tcp connect",
        "failed to connect",
        "network is unreachable",
        "no such host",
    ];
    if offline.iter().any(|needle| lower.contains(needle)) {
        return CodexFailure::Offline(None);
    }
    let short = net::sanitize_error(message);
    CodexFailure::Error(if short.is_empty() {
        "Codex couldn't read the limits.".into()
    } else {
        short
    })
}

pub struct CodexLimits {
    pub plan: Option<String>,
    pub windows: Vec<LimitWindow>,
    pub credits: Option<Credits>,
    pub reset_credits: Option<ResetCredits>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CodexAuth {
    access_token: String,
    account_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodexResetOutcome {
    Reset,
    NothingToReset,
    NoCredit,
    AlreadyRedeemed,
}

impl CodexResetOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reset => "reset",
            Self::NothingToReset => "nothingToReset",
            Self::NoCredit => "noCredit",
            Self::AlreadyRedeemed => "alreadyRedeemed",
        }
    }
}

fn clean_text(value: Option<&Value>, max_chars: usize) -> Option<String> {
    let text = value?.as_str()?.trim();
    if text.is_empty() || text.contains('@') || text.chars().any(char::is_control) {
        return None;
    }
    Some(text.chars().take(max_chars).collect())
}

fn parse_reset_credit_item(value: &Value) -> Option<ResetCredit> {
    let obj = value.as_object()?;
    let id = clean_text(
        obj.get("id")
            .or_else(|| obj.get("creditId"))
            .or_else(|| obj.get("credit_id")),
        128,
    )?;
    let reset_type = clean_text(obj.get("resetType").or_else(|| obj.get("reset_type")), 64);
    let status = clean_text(obj.get("status"), 32);
    let granted_at = obj
        .get("grantedAt")
        .or_else(|| obj.get("granted_at"))
        .and_then(timestamp_ms)
        .filter(|ms| *ms > 0);
    let expires_at = obj
        .get("expiresAt")
        .or_else(|| obj.get("expires_at"))
        .and_then(timestamp_ms)
        .filter(|ms| *ms > 0);
    let title = clean_text(obj.get("title"), 96);
    let description = clean_text(obj.get("description"), 180);
    Some(ResetCredit {
        id,
        reset_type,
        status,
        granted_at,
        expires_at,
        title,
        description,
    })
}

fn is_available_credit(credit: &ResetCredit) -> bool {
    match credit.status.as_deref() {
        None => true,
        Some(status) => status.eq_ignore_ascii_case("available"),
    }
}

fn sort_reset_credits(credits: &mut [ResetCredit]) {
    credits.sort_by_key(|c| {
        let avail_rank = if is_available_credit(c) { 0u8 } else { 1u8 };
        let exp_rank = match c.expires_at {
            Some(ts) => (0u8, ts),
            None => (1u8, i64::MAX),
        };
        let granted = c.granted_at.unwrap_or(i64::MAX);
        (avail_rank, exp_rank, granted)
    });
}

pub fn parse_reset_credits(value: &Value) -> Option<ResetCredits> {
    match value {
        Value::Null => None,
        Value::Number(n) => {
            let count = n.as_u64().and_then(|c| u32::try_from(c).ok())?;
            Some(ResetCredits {
                available_count: count,
                credits: None,
            })
        }
        Value::Array(items) => {
            let mut parsed: Vec<ResetCredit> = items
                .iter()
                .filter_map(parse_reset_credit_item)
                .take(MAX_RESET_CREDITS)
                .collect();
            sort_reset_credits(&mut parsed);
            let available_count = parsed.iter().filter(|c| is_available_credit(c)).count() as u32;
            Some(ResetCredits {
                available_count,
                credits: Some(parsed),
            })
        }
        Value::Object(obj) => {
            let raw_list = obj
                .get("credits")
                .or_else(|| obj.get("items"))
                .or_else(|| obj.get("resetCredits"))
                .or_else(|| obj.get("reset_credits"))
                .and_then(Value::as_array);
            let credits = raw_list.map(|items| {
                let mut parsed: Vec<ResetCredit> = items
                    .iter()
                    .filter_map(parse_reset_credit_item)
                    .take(MAX_RESET_CREDITS)
                    .collect();
                sort_reset_credits(&mut parsed);
                parsed
            });
            let explicit_count = [
                "availableCount",
                "available_count",
                "count",
                "remaining",
                "remainingCount",
                "remaining_count",
            ]
            .iter()
            .find_map(|key| obj.get(*key).and_then(Value::as_u64))
            .and_then(|c| u32::try_from(c).ok());
            let available_count = explicit_count.or_else(|| {
                credits
                    .as_ref()
                    .map(|list| list.iter().filter(|c| is_available_credit(c)).count() as u32)
            })?;
            Some(ResetCredits {
                available_count,
                credits,
            })
        }
        _ => None,
    }
}

fn extract_reset_credits(container: &Value) -> Option<ResetCredits> {
    field(
        container,
        &[
            "rateLimitResetCredits",
            "rate_limit_reset_credits",
            "resetCredits",
            "reset_credits",
        ],
    )
    .and_then(parse_reset_credits)
}

pub fn parse_read(result: &Value, now_ms: i64) -> Option<CodexLimits> {
    let main = result.get("rateLimits").filter(|v| v.is_object())?;
    let mut limits = parse_snapshot(main, None, now_ms);
    if limits.reset_credits.is_none() {
        limits.reset_credits = extract_reset_credits(result);
    }
    let main_id = field(main, &["limitId", "limit_id"])
        .and_then(Value::as_str)
        .unwrap_or(MAIN_LIMIT_ID);
    if let Some(buckets) = result.get("rateLimitsByLimitId").and_then(Value::as_object) {
        let mut ids: Vec<&String> = buckets.keys().collect();
        ids.sort();
        for id in ids {
            if id == main_id || id == MAIN_LIMIT_ID {
                continue;
            }
            let bucket = &buckets[id];
            if !bucket.is_object() {
                continue;
            }
            let other = parse_snapshot(bucket, Some(id), now_ms);
            limits.windows.extend(other.windows);
        }
    }
    Some(limits)
}

pub fn parse_update(params: &Value, now_ms: i64) -> Option<CodexLimits> {
    let snapshot = params
        .get("rateLimits")
        .or_else(|| params.get("rate_limits"))
        .unwrap_or(params);
    if !snapshot.is_object() {
        return None;
    }
    let bucket = field(snapshot, &["limitId", "limit_id"])
        .and_then(Value::as_str)
        .filter(|id| *id != MAIN_LIMIT_ID);
    let mut limits = parse_snapshot(snapshot, bucket, now_ms);
    if limits.reset_credits.is_none() {
        limits.reset_credits = extract_reset_credits(params);
    }
    if limits.windows.is_empty()
        && limits.plan.is_none()
        && limits.credits.is_none()
        && limits.reset_credits.is_none()
    {
        return None;
    }
    Some(limits)
}

fn parse_snapshot(snapshot: &Value, bucket: Option<&str>, now_ms: i64) -> CodexLimits {
    let plan = field(snapshot, &["planType", "plan_type"])
        .and_then(Value::as_str)
        .and_then(plan_label);
    let name = field(snapshot, &["limitName", "limit_name"])
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .or_else(|| bucket.map(str::to_string));
    let mut windows: Vec<LimitWindow> = Vec::new();
    for slot in ["primary", "secondary"] {
        let Some(value) = snapshot.get(slot).filter(|v| v.is_object()) else {
            continue;
        };
        let Some(mut window) = window(slot, value, now_ms) else {
            continue;
        };
        if let Some(bucket) = bucket {
            window.id = format!("{bucket}:{}", window.id);
            window.label = name.clone();
        }
        // Mirrors TokenTracker (MIT): first window of a class wins.
        if windows.iter().any(|w| w.id == window.id) {
            continue;
        }
        windows.push(window);
    }
    windows.sort_by_key(|w| kind_rank(&w.kind));
    if let Some(reached) = field(
        snapshot,
        &["rateLimitReachedType", "rate_limit_reached_type"],
    )
    .and_then(Value::as_str)
    .map(str::trim)
    .filter(|s| !s.is_empty())
    {
        let lower = reached.to_ascii_lowercase();
        let matched = windows.iter_mut().find(|w| {
            (lower.contains("weekly") && w.kind == KIND_WEEKLY)
                || ((lower.contains("session")
                    || lower.contains("primary")
                    || lower.contains("5h"))
                    && w.kind == KIND_SESSION)
        });
        if let Some(target) = matched {
            target.status = Some("rejected".into());
        } else if let Some(highest) = windows.iter_mut().max_by(|a, b| {
            a.used_percent
                .partial_cmp(&b.used_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
        }) {
            highest.status = Some("rejected".into());
        }
    }
    let credits = snapshot
        .get("credits")
        .filter(|c| c.is_object())
        .map(|c| Credits {
            has_credits: field(c, &["hasCredits", "has_credits"])
                .and_then(Value::as_bool)
                .unwrap_or(false),
            unlimited: c.get("unlimited").and_then(Value::as_bool).unwrap_or(false),
            balance: c
                .get("balance")
                .and_then(|b| match b {
                    Value::String(text) => Some(text.trim().to_string()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                })
                .filter(|b| !b.is_empty()),
        });
    let reset_credits = extract_reset_credits(snapshot);
    CodexLimits {
        plan,
        windows,
        credits,
        reset_credits,
    }
}

fn parse_auth_json(raw: &str) -> Option<CodexAuth> {
    let trimmed = raw.trim_start_matches('\u{feff}');
    let value: Value = serde_json::from_str(trimmed).ok()?;
    let obj = value.as_object()?;
    let tokens = obj.get("tokens").and_then(Value::as_object);
    let access_token = tokens
        .and_then(|t| t.get("access_token").or_else(|| t.get("accessToken")))
        .or_else(|| obj.get("access_token").or_else(|| obj.get("accessToken")))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_owned();
    let account_id = tokens
        .and_then(|t| t.get("account_id").or_else(|| t.get("accountId")))
        .or_else(|| obj.get("account_id").or_else(|| obj.get("accountId")))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Some(CodexAuth {
        access_token,
        account_id,
    })
}

// Reads Codex's own fixed local auth file (`$CODEX_HOME/auth.json`) directly.
#[allow(clippy::disallowed_methods)]
fn read_local_auth() -> Option<CodexAuth> {
    let path = crate::config::support::codex_home().join("auth.json");
    let meta = std::fs::metadata(&path).ok()?;
    if meta.len() > MAX_AUTH_FILE_BYTES {
        return None;
    }
    let raw = std::fs::read_to_string(&path).ok()?;
    parse_auth_json(&raw)
}

fn wham_headers(auth: &CodexAuth) -> Result<HeaderMap, String> {
    let mut headers = HeaderMap::new();
    let bearer = HeaderValue::from_str(&format!("Bearer {}", auth.access_token))
        .map_err(|_| "Codex sign-in token is invalid. Run codex login and try again.".to_owned())?;
    headers.insert(AUTHORIZATION, bearer);
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert("OpenAI-Beta", HeaderValue::from_static("codex-1"));
    headers.insert("originator", HeaderValue::from_static("Codex Desktop"));
    if let Some(account_id) = &auth.account_id {
        if let Ok(val) = HeaderValue::from_str(account_id) {
            headers.insert("ChatGPT-Account-ID", val);
        }
    }
    Ok(headers)
}

/// Best-effort fetch of banked reset credits from Codex's backend when an older `codex app-server`
/// omits `rateLimitResetCredits` from `account/rateLimits/read`.
pub(super) async fn fetch_reset_credits_fallback() -> Option<ResetCredits> {
    let auth = tokio::task::spawn_blocking(read_local_auth)
        .await
        .ok()
        .flatten()?;
    let headers = wham_headers(&auth).ok()?;
    let response =
        net::get_with_proxy_policy(RESET_CREDITS_LIST_URL, headers, RESET_LIST_TIMEOUT_SECS)
            .await
            .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body: Value = response.json().await.ok()?;
    parse_reset_credits(&body).or_else(|| extract_reset_credits(&body))
}

fn parse_consume_outcome(value: &Value) -> Option<CodexResetOutcome> {
    let raw = value
        .get("outcome")
        .or_else(|| value.get("status"))
        .or_else(|| value.get("result"))
        .and_then(Value::as_str)
        .map(str::trim)?;
    match raw {
        "reset" | "redeemed" | "ok" | "success" => Some(CodexResetOutcome::Reset),
        "nothingToReset" | "nothing_to_reset" | "notRateLimited" | "not_rate_limited" => {
            Some(CodexResetOutcome::NothingToReset)
        }
        "noCredit" | "no_credit" | "noCredits" | "no_credits" | "exhausted" => {
            Some(CodexResetOutcome::NoCredit)
        }
        "alreadyRedeemed" | "already_redeemed" | "alreadyUsed" | "already_used" => {
            Some(CodexResetOutcome::AlreadyRedeemed)
        }
        _ => None,
    }
}

enum AppServerConsumeErr {
    UnsupportedOrMissing,
    Failure(String),
}

async fn consume_via_app_server(
    program: &std::path::Path,
    credit_id: Option<&str>,
    idempotency_key: &str,
    strip_proxy: bool,
) -> Result<CodexResetOutcome, AppServerConsumeErr> {
    let mut command = command_for(program);
    command
        .arg("app-server")
        .envs(crate::config::support::child_env())
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    if strip_proxy {
        net::strip_proxy_env(&mut command);
    }
    #[cfg(unix)]
    command.process_group(0);
    #[cfg(windows)]
    crate::config::support::hide_console_tokio(&mut command);

    let mut child = command.spawn().map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            AppServerConsumeErr::UnsupportedOrMissing
        } else {
            AppServerConsumeErr::Failure("Codex could not be started.".into())
        }
    })?;
    let pid = child.id();
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        if let Some(pid) = pid {
            crate::config::support::kill_process_group(pid);
        }
        return Err(AppServerConsumeErr::Failure(
            "Codex has no input or output.".into(),
        ));
    };

    let outcome = tokio::time::timeout(READ_TIMEOUT, async {
        let mut reader = BufReader::new(stdout);
        let init_req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "clientInfo": { "name": "codex-backend", "version": "" },
                "capabilities": { "experimentalApi": true }
            }
        });
        write_ndjson(&mut stdin, &init_req).await?;
        let _ = read_rpc_response(&mut stdin, &mut reader, 1).await?;

        let initialized = json!({ "jsonrpc": "2.0", "method": "initialized" });
        write_ndjson(&mut stdin, &initialized).await?;

        let mut params = serde_json::Map::new();
        params.insert("idempotencyKey".into(), json!(idempotency_key));
        if let Some(cid) = credit_id {
            params.insert("creditId".into(), json!(cid));
        }
        let consume_req = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "account/rateLimitResetCredit/consume",
            "params": Value::Object(params)
        });
        write_ndjson(&mut stdin, &consume_req).await?;
        let result = read_rpc_response(&mut stdin, &mut reader, 2).await?;
        Ok(parse_consume_outcome(&result).unwrap_or(CodexResetOutcome::Reset))
    })
    .await;

    if let Some(pid) = pid {
        crate::config::support::kill_process_group(pid);
    }
    let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;

    match outcome {
        Ok(res) => res,
        Err(_) => Err(AppServerConsumeErr::Failure(
            "Codex did not answer in time while using a saved reset.".into(),
        )),
    }
}

async fn write_ndjson(
    stdin: &mut tokio::process::ChildStdin,
    value: &Value,
) -> Result<(), AppServerConsumeErr> {
    let mut line = serde_json::to_string(value)
        .map_err(|_| AppServerConsumeErr::Failure("Could not encode Codex request.".into()))?;
    line.push('\n');
    stdin
        .write_all(line.as_bytes())
        .await
        .map_err(|_| AppServerConsumeErr::Failure("Codex stopped before answering.".into()))?;
    stdin
        .flush()
        .await
        .map_err(|_| AppServerConsumeErr::Failure("Codex stopped before answering.".into()))
}

async fn read_rpc_response(
    stdin: &mut tokio::process::ChildStdin,
    reader: &mut BufReader<tokio::process::ChildStdout>,
    target_id: u64,
) -> Result<Value, AppServerConsumeErr> {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let bytes = reader
            .read_until(b'\n', &mut buf)
            .await
            .map_err(|_| AppServerConsumeErr::Failure("Codex stopped before answering.".into()))?;
        if bytes == 0 {
            return Err(AppServerConsumeErr::Failure(
                "Codex stopped before answering.".into(),
            ));
        }
        if buf.len() > MAX_RPC_LINE_BYTES {
            return Err(AppServerConsumeErr::Failure(
                "Codex sent a response too large to read.".into(),
            ));
        }
        let Ok(msg) = serde_json::from_slice::<Value>(&buf) else {
            continue;
        };
        if msg.get("method").is_some() {
            if let Some(req_id) = msg.get("id").filter(|id| !id.is_null()) {
                let decline = json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": {
                        "code": -32601,
                        "message": "Misty cannot answer this outside a turn."
                    }
                });
                write_ndjson(stdin, &decline).await?;
            }
            continue;
        }
        let target_str = target_id.to_string();
        let id_match = msg.get("id").and_then(Value::as_u64) == Some(target_id)
            || msg.get("id").and_then(Value::as_str) == Some(target_str.as_str());
        if !id_match {
            continue;
        }
        if let Some(err) = msg.get("error") {
            let code = err.get("code").and_then(Value::as_i64).unwrap_or(0);
            let message = err
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim();
            let lower = message.to_ascii_lowercase();
            if code == -32601
                || lower.contains("method not found")
                || lower.contains("unknown method")
                || lower.contains("unsupported")
            {
                return Err(AppServerConsumeErr::UnsupportedOrMissing);
            }
            return Err(AppServerConsumeErr::Failure(
                classify_consume_error_message(message),
            ));
        }
        return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
    }
}

fn classify_consume_error_message(message: &str) -> String {
    if net::is_proxy_auth_error(message) {
        return net::PROXY_AUTH_MESSAGE.into();
    }
    let lower = message.to_ascii_lowercase();
    if lower.contains("no credit") || lower.contains("no reset") || lower.contains("insufficient") {
        return "No saved Codex resets remain.".into();
    }
    if lower.contains("already redeemed") || lower.contains("already used") {
        return "That saved Codex reset has already been used.".into();
    }
    if lower.contains("nothing to reset") || lower.contains("not rate limited") {
        return "No Codex usage limit is currently reached, so your saved reset was not spent."
            .into();
    }
    if lower.contains("auth")
        || lower.contains("login")
        || lower.contains("logged in")
        || lower.contains("sign in")
        || lower.contains("unauthorized")
    {
        return "Codex sign-in is required to use a saved reset. Run codex login and try again."
            .into();
    }
    if lower.contains("connect") || lower.contains("timeout") || lower.contains("offline") {
        return "Could not reach Codex to use a saved reset. Check your connection or proxy settings."
            .into();
    }
    let clean = net::sanitize_error(message);
    if clean.is_empty() {
        "Codex could not redeem the saved reset.".into()
    } else {
        clean
    }
}

async fn consume_via_http(
    credit_id: Option<&str>,
    idempotency_key: &str,
) -> Result<CodexResetOutcome, String> {
    let auth = tokio::task::spawn_blocking(read_local_auth)
        .await
        .ok()
        .flatten()
        .ok_or_else(|| {
            "Codex sign-in is required to use a saved reset. Run codex login and try again."
                .to_owned()
        })?;
    let headers = wham_headers(&auth)?;
    let mut payload = serde_json::Map::new();
    payload.insert("redeem_request_id".into(), json!(idempotency_key));
    if let Some(cid) = credit_id {
        payload.insert("credit_id".into(), json!(cid));
    }
    let response = net::post_json_with_proxy_policy(
        RESET_CREDITS_CONSUME_URL,
        headers,
        &Value::Object(payload),
        RESET_HTTP_TIMEOUT_SECS,
    )
    .await
    .map_err(|err| match err {
        net::HttpFailure::Offline(Some(detail)) => detail,
        net::HttpFailure::Offline(None) => {
            "Could not reach Codex to use a saved reset. Check your connection or proxy settings."
                .into()
        }
        net::HttpFailure::Error(msg) => msg,
    })?;
    let status = response.status().as_u16();
    if status == 401 || status == 403 {
        return Err("Codex sign-in expired. Run codex login and try again.".into());
    }
    if status == 404 {
        return Err("No saved Codex resets remain.".into());
    }
    if status == 409 {
        let body = response.json::<Value>().await.ok();
        if let Some(outcome) = body.as_ref().and_then(parse_consume_outcome) {
            return Ok(outcome);
        }
        return Err("That saved Codex reset has already been used or no limit is active.".into());
    }
    if status == 429 {
        return Err("Codex reset endpoint is rate limited right now. Try again shortly.".into());
    }
    if !(200..300).contains(&status) {
        return Err(format!("Codex reset request failed (HTTP {status})."));
    }
    let body = response.json::<Value>().await.unwrap_or(Value::Null);
    Ok(parse_consume_outcome(&body).unwrap_or(CodexResetOutcome::Reset))
}

pub(super) async fn consume_reset_credit(
    credit_id: Option<&str>,
    idempotency_key: &str,
) -> Result<CodexResetOutcome, String> {
    if let Some(program) = crate::config::support::find_program("codex") {
        let explicit = net::active_explicit_proxy();
        match consume_via_app_server(&program, credit_id, idempotency_key, false).await {
            Ok(outcome) => return Ok(outcome),
            Err(AppServerConsumeErr::UnsupportedOrMissing) => {}
            Err(AppServerConsumeErr::Failure(msg)) => {
                if msg.contains("Could not reach Codex")
                    && explicit.is_none()
                    && net::has_inherited_proxy()
                {
                    if let Ok(outcome) =
                        consume_via_app_server(&program, credit_id, idempotency_key, true).await
                    {
                        return Ok(outcome);
                    }
                }
                return Err(msg);
            }
        }
    }
    consume_via_http(credit_id, idempotency_key).await
}

fn field<'a>(value: &'a Value, names: &[&str]) -> Option<&'a Value> {
    names
        .iter()
        .find_map(|name| value.get(*name))
        .filter(|v| !v.is_null())
}

pub fn plan_label(plan_type: &str) -> Option<String> {
    title_case(plan_type)
}

// Mirrors TokenTracker (MIT): classify by the window's length (5 h session, weekly), never by
// slot: free plans get their only (weekly) window in `primary`. Unknown lengths are kept as
// `other` instead of being guessed.
fn window(slot: &str, value: &Value, now_ms: i64) -> Option<LimitWindow> {
    let used_percent = clamp_percent(field(value, &["usedPercent", "used_percent"])?)?;
    let seconds = field(value, &["windowDurationMins", "window_minutes"])
        .and_then(Value::as_f64)
        .map(|minutes| minutes * 60.0)
        .or_else(|| field(value, &["limit_window_seconds"]).and_then(Value::as_f64))
        .filter(|s| s.is_finite() && *s > 0.0)
        .map(|s| s as i64);
    let (id, kind) = match seconds {
        Some(SESSION_WINDOW_SECONDS) => ("session".to_string(), KIND_SESSION),
        Some(WEEKLY_WINDOW_SECONDS) => ("weekly".to_string(), KIND_WEEKLY),
        Some(other) => (format!("other:{other}"), KIND_OTHER),
        None => (format!("other:{slot}"), KIND_OTHER),
    };
    Some(LimitWindow {
        id,
        kind: kind.to_string(),
        label: None,
        used_percent,
        window_seconds: seconds,
        resets_at: reset_ms(value, now_ms),
        status: None,
    })
}

fn reset_ms(value: &Value, now_ms: i64) -> Option<i64> {
    if let Some(at) = field(value, &["resetsAt", "resets_at", "reset_at"]).and_then(timestamp_ms) {
        return Some(at);
    }
    let after = field(value, &["resets_in_seconds", "reset_after_seconds"])
        .and_then(Value::as_f64)
        .filter(|s| s.is_finite() && *s >= 0.0)?;
    Some(now_ms.saturating_add((after.min(31_536_000.0) * 1000.0) as i64))
}

pub fn kind_rank(kind: &str) -> u8 {
    match kind {
        KIND_SESSION => 0,
        KIND_WEEKLY => 1,
        _ => 2,
    }
}

#[cfg(test)]
#[path = "codex_tests.rs"]
mod tests;
