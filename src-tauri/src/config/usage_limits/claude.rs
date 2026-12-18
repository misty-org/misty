// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong)
// and Orca src/main/rate-limits/providers/claude/* (MIT, Copyright (c) 2026 Lovecast Inc.).
// See NOTICE.

use std::collections::HashMap;
use std::sync::LazyLock;

use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, USER_AGENT};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::codex::BoxFuture;
use super::{
    clamp_f64, clamp_percent, net, system_now_ms, timestamp_ms, title_case, LimitWindow,
    KIND_SESSION, KIND_WEEKLY, SESSION_WINDOW_SECONDS, WEEKLY_WINDOW_SECONDS,
};

const OAUTH_USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const OAUTH_BETA_HEADER: &str = "oauth-2025-04-20";
const OAUTH_USER_AGENT: &str = "claude-code/2.1.0";
const KEYCHAIN_SERVICE_BASE: &str = "Claude Code-credentials";
const KEYCHAIN_FALLBACK_USER: &str = "claude-code-user";
const SIGNED_OUT_HOLD_MS: i64 = 15 * 60_000;
const RATE_LIMIT_HOLD_MS: i64 = 60_000;
const MAX_HELD_TOKENS: usize = 64;
const MAX_CREDENTIAL_BYTES: u64 = 256 * 1024;
const API_TIMEOUT_SECS: u64 = 10;

const WINDOWS: [(&str, &str, i64, Option<&str>); 5] = [
    ("five_hour", KIND_SESSION, SESSION_WINDOW_SECONDS, None),
    ("seven_day", KIND_WEEKLY, WEEKLY_WINDOW_SECONDS, None),
    (
        "seven_day_opus",
        KIND_WEEKLY,
        WEEKLY_WINDOW_SECONDS,
        Some("Opus"),
    ),
    (
        "seven_day_sonnet",
        KIND_WEEKLY,
        WEEKLY_WINDOW_SECONDS,
        Some("Sonnet"),
    ),
    (
        "seven_day_overage_included",
        KIND_WEEKLY,
        WEEKLY_WINDOW_SECONDS,
        Some("Included"),
    ),
];

const STATUSES: [&str; 3] = ["allowed", "allowed_warning", "rejected"];

pub struct ClaudeUpdate {
    pub windows: Vec<LimitWindow>,
    pub using_overage: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClaudeLimits {
    pub plan: Option<String>,
    pub windows: Vec<LimitWindow>,
    pub using_overage: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ClaudeFailure {
    NoCredentials,
    SignedOut(Option<String>),
    Offline(Option<String>),
    Error(String),
}

pub trait ClaudeSource: Send + Sync {
    fn read_rate_limits(&self) -> BoxFuture<'_, Result<ClaudeLimits, ClaudeFailure>>;
}

pub struct ClaudeOAuthSource;

impl ClaudeSource for ClaudeOAuthSource {
    fn read_rate_limits(&self) -> BoxFuture<'_, Result<ClaudeLimits, ClaudeFailure>> {
        Box::pin(read_through_oauth())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoldReason {
    SignedOut,
    RateLimited,
}

static REJECTED_TOKENS: LazyLock<parking_lot::Mutex<HashMap<String, (i64, HoldReason)>>> =
    LazyLock::new(Default::default);

fn token_hash(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

fn check_hold(
    map: &mut HashMap<String, (i64, HoldReason)>,
    hash: &str,
    now_ms: i64,
) -> Option<HoldReason> {
    if let Some(&(until, reason)) = map.get(hash) {
        if until > now_ms {
            return Some(reason);
        }
        map.remove(hash);
    }
    None
}

fn record_hold(
    map: &mut HashMap<String, (i64, HoldReason)>,
    hash: String,
    reason: HoldReason,
    now_ms: i64,
) {
    let ttl = match reason {
        HoldReason::SignedOut => SIGNED_OUT_HOLD_MS,
        HoldReason::RateLimited => RATE_LIMIT_HOLD_MS,
    };
    if !map.contains_key(&hash) && map.len() >= MAX_HELD_TOKENS {
        map.retain(|_, (until, _)| *until > now_ms);
        if map.len() >= MAX_HELD_TOKENS {
            if let Some(oldest) = map
                .iter()
                .min_by_key(|(_, (until, _))| *until)
                .map(|(k, _)| k.clone())
            {
                map.remove(&oldest);
            }
        }
    }
    map.insert(hash, (now_ms.saturating_add(ttl), reason));
}

fn keychain_account_from(raw_user: Option<&str>) -> String {
    let user = raw_user.unwrap_or_default().trim();
    if !user.is_empty()
        && user
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        user.to_owned()
    } else {
        KEYCHAIN_FALLBACK_USER.to_owned()
    }
}

#[cfg(target_os = "macos")]
fn keychain_account() -> String {
    let user = std::env::var("USER")
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var("USERNAME").ok());
    keychain_account_from(user.as_deref())
}

fn keychain_service_for(config_dir: Option<&str>) -> String {
    match config_dir.map(str::trim).filter(|s| !s.is_empty()) {
        None => KEYCHAIN_SERVICE_BASE.to_owned(),
        Some(dir) => {
            let mut hasher = Sha256::new();
            hasher.update(dir.as_bytes());
            let digest = hex::encode(hasher.finalize());
            format!("{KEYCHAIN_SERVICE_BASE}-{}", &digest[..8])
        }
    }
}

#[cfg(target_os = "macos")]
fn keychain_services() -> Vec<String> {
    let Some(raw) = std::env::var("CLAUDE_CONFIG_DIR")
        .ok()
        .filter(|v| !v.trim().is_empty())
    else {
        return vec![KEYCHAIN_SERVICE_BASE.to_owned()];
    };
    let mut services = vec![keychain_service_for(Some(&raw))];
    if let Ok(canon) = std::fs::canonicalize(&raw) {
        if let Some(canon_str) = canon.to_str() {
            let alias = keychain_service_for(Some(canon_str));
            if !services.contains(&alias) {
                services.push(alias);
            }
        }
    }
    services
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ClaudeCredentials {
    access_token: String,
    plan: Option<String>,
}

fn read_plan_type(subscription: Option<&str>, tier: Option<&str>) -> Option<String> {
    let plan = subscription?.trim();
    if plan.is_empty() {
        return None;
    }
    if plan.eq_ignore_ascii_case("max") {
        if let Some(tier_str) = tier.map(str::trim).filter(|s| !s.is_empty()) {
            let lower = tier_str.to_ascii_lowercase();
            if let Some(suffix) = lower.rsplit('_').next() {
                if let Some(rest) = suffix.strip_suffix('x') {
                    if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                        if lower.ends_with(&format!("max_{suffix}")) {
                            return Some(format!("max_{suffix}"));
                        }
                    }
                }
            }
        }
    }
    Some(plan.to_owned())
}

fn parse_credentials_json(raw: &str) -> Option<ClaudeCredentials> {
    let trimmed = raw.trim_start_matches('\u{feff}');
    let value: Value = serde_json::from_str(trimmed).ok()?;
    let oauth = value.get("claudeAiOauth")?.as_object()?;
    let token = oauth
        .get("accessToken")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_owned();
    let plan = read_plan_type(
        oauth.get("subscriptionType").and_then(Value::as_str),
        oauth.get("rateLimitTier").and_then(Value::as_str),
    )
    .and_then(|p| title_case(&p));
    Some(ClaudeCredentials {
        access_token: token,
        plan,
    })
}

#[cfg(target_os = "macos")]
async fn read_keychain_secret(service: &str, account: &str) -> Option<String> {
    use std::process::Stdio;
    use std::time::Duration;
    use tokio::io::AsyncReadExt;

    if cfg!(test) && std::env::var_os("MISTY_TEST_ENGINE_HOME").is_some() {
        return None;
    }
    let mut cmd = tokio::process::Command::new("/usr/bin/security");
    cmd.args([
        "find-generic-password",
        "-s",
        service,
        "-a",
        account,
        "-w",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .kill_on_drop(true);
    let mut child = cmd.spawn().ok()?;
    let result = tokio::time::timeout(Duration::from_secs(5), async {
        let mut out = Vec::new();
        child
            .stdout
            .take()?
            .take(MAX_CREDENTIAL_BYTES + 1)
            .read_to_end(&mut out)
            .await
            .ok()?;
        if out.len() as u64 > MAX_CREDENTIAL_BYTES || !child.wait().await.ok()?.success() {
            return None;
        }
        let text = String::from_utf8(out).ok()?;
        let trimmed = text.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_owned())
    })
    .await;
    result.ok().flatten()
}

async fn read_credentials() -> Option<ClaudeCredentials> {
    #[cfg(target_os = "macos")]
    {
        let account = keychain_account();
        for service in keychain_services() {
            if let Some(raw) = read_keychain_secret(&service, &account).await {
                if let Some(creds) = parse_credentials_json(&raw) {
                    return Some(creds);
                }
            }
        }
    }
    let path = crate::config::support::claude_home().join(".credentials.json");
    let meta = tokio::fs::metadata(&path).await.ok()?;
    if meta.len() > MAX_CREDENTIAL_BYTES {
        return None;
    }
    let raw = tokio::fs::read_to_string(&path).await.ok()?;
    parse_credentials_json(&raw)
}

pub(super) fn parse_oauth_usage(body: &Value, plan: Option<String>) -> Option<ClaudeLimits> {
    let obj = body.as_object()?;
    let mut windows = Vec::new();
    for (id, kind, seconds, label) in WINDOWS {
        let Some(raw_win) = obj.get(id).and_then(Value::as_object) else {
            continue;
        };
        let used_percent = raw_win
            .get("utilization")
            .or_else(|| raw_win.get("used_percentage"))
            .and_then(clamp_percent);
        let Some(used_percent) = used_percent else {
            continue;
        };
        windows.push(LimitWindow {
            id: id.to_owned(),
            kind: kind.to_owned(),
            label: label.map(str::to_owned),
            used_percent,
            window_seconds: Some(seconds),
            resets_at: raw_win
                .get("resets_at")
                .or_else(|| raw_win.get("resetsAt"))
                .and_then(timestamp_ms),
            status: None,
        });
    }
    let extra_active = obj
        .get("extra_usage")
        .and_then(Value::as_object)
        .is_some_and(|extra| {
            extra.get("is_enabled").and_then(Value::as_bool) == Some(true)
                && extra
                    .get("used_credits")
                    .and_then(Value::as_f64)
                    .is_some_and(|v| v > 0.0)
        });
    let flag_active = obj.get("is_using_overage").and_then(Value::as_bool) == Some(true);
    let using_overage = (extra_active || flag_active).then_some(true);
    Some(ClaudeLimits {
        plan,
        windows,
        using_overage,
    })
}

async fn read_through_oauth() -> Result<ClaudeLimits, ClaudeFailure> {
    let Some(creds) = read_credentials().await else {
        return Err(ClaudeFailure::NoCredentials);
    };
    let hash = token_hash(&creds.access_token);
    let now = system_now_ms();
    if let Some(reason) = check_hold(&mut REJECTED_TOKENS.lock(), &hash, now) {
        return Err(match reason {
            HoldReason::SignedOut => ClaudeFailure::SignedOut(Some(
                "Claude sign-in expired. Run claude to sign in again.".into(),
            )),
            HoldReason::RateLimited => {
                ClaudeFailure::Error("Claude usage is rate limited right now.".into())
            }
        });
    }

    let mut headers = HeaderMap::new();
    let auth = HeaderValue::from_str(&format!("Bearer {}", creds.access_token))
        .map_err(|_| ClaudeFailure::SignedOut(None))?;
    headers.insert(AUTHORIZATION, auth);
    headers.insert(
        "anthropic-beta",
        HeaderValue::from_static(OAUTH_BETA_HEADER),
    );
    headers.insert(USER_AGENT, HeaderValue::from_static(OAUTH_USER_AGENT));
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));

    let response = net::get_with_proxy_policy(OAUTH_USAGE_URL, headers, API_TIMEOUT_SECS)
        .await
        .map_err(|err| match err {
            net::HttpFailure::Offline(detail) => ClaudeFailure::Offline(detail),
            net::HttpFailure::Error(msg) => ClaudeFailure::Error(msg),
        })?;
    let status = response.status().as_u16();
    if status == 401 || status == 403 {
        record_hold(
            &mut REJECTED_TOKENS.lock(),
            hash,
            HoldReason::SignedOut,
            system_now_ms(),
        );
        return Err(ClaudeFailure::SignedOut(Some(
            "Claude sign-in expired. Run claude to sign in again.".into(),
        )));
    }
    if status == 429 {
        record_hold(
            &mut REJECTED_TOKENS.lock(),
            hash,
            HoldReason::RateLimited,
            system_now_ms(),
        );
        return Err(ClaudeFailure::Error(
            "Claude usage is rate limited right now.".into(),
        ));
    }
    if !(200..300).contains(&status) {
        return Err(ClaudeFailure::Error(format!(
            "Claude usage request failed (HTTP {status})."
        )));
    }
    let body: Value = response
        .json()
        .await
        .map_err(|_| ClaudeFailure::Error("Claude returned unreadable usage data.".into()))?;
    parse_oauth_usage(&body, creds.plan)
        .ok_or_else(|| ClaudeFailure::Error("Claude returned unexpected usage data.".into()))
}

pub fn parse_event(event: &Value) -> Option<ClaudeUpdate> {
    let info = match event.get("rate_limit_info") {
        Some(info) => info,
        None if event.get("type").and_then(Value::as_str) == Some("rate_limit_event") => {
            return None
        }
        None => event,
    };
    let info_value = info;
    let info = info.as_object()?;
    let status = info.get("status").and_then(Value::as_str);
    if !status.is_some_and(|s| STATUSES.contains(&s)) {
        return None;
    }
    let mut windows: Vec<LimitWindow> = Vec::new();
    if let Some(unified) = info.get("unifiedWindows").and_then(Value::as_object) {
        for (id, value) in unified {
            if let Some(window) = window(id, value, None) {
                windows.push(window);
            }
        }
    }
    if let Some(id) = info.get("rateLimitType").and_then(Value::as_str) {
        if !windows.iter().any(|w| w.id == id) {
            if let Some(window) = window(id, info_value, status) {
                windows.push(window);
            }
        }
    }
    windows.sort_by_key(|w| WINDOWS.iter().position(|(id, ..)| *id == w.id));
    Some(ClaudeUpdate {
        windows,
        using_overage: info
            .get("isUsingOverage")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn window(id: &str, value: &Value, top_status: Option<&str>) -> Option<LimitWindow> {
    let (id, kind, seconds, label) = WINDOWS.iter().find(|(known, ..)| *known == id)?;
    let fields = value.as_object();
    let get = |name: &str| fields.and_then(|f| f.get(name));
    let status = get("status")
        .and_then(Value::as_str)
        .or(top_status)
        .filter(|s| STATUSES.contains(s));
    let used_percent = get("utilization")
        .and_then(Value::as_f64)
        .filter(|u| u.is_finite())
        .map(|u| clamp_f64(u * 100.0))
        .or_else(|| (status == Some("rejected")).then_some(100.0))
        .or_else(|| {
            get("surpassedThreshold")
                .and_then(Value::as_f64)
                .filter(|t| t.is_finite())
                .map(|t| clamp_f64(t * 100.0))
        })?;
    Some(LimitWindow {
        id: (*id).to_string(),
        kind: (*kind).to_string(),
        label: label.map(str::to_string),
        used_percent,
        window_seconds: Some(*seconds),
        resets_at: get("resetsAt").and_then(timestamp_ms),
        status: status.map(str::to_string),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_unified_windows() {
        let event = json!({
            "type": "rate_limit_event",
            "uuid": "u", "session_id": "s",
            "rate_limit_info": {
                "status": "allowed_warning",
                "rateLimitType": "five_hour",
                "resetsAt": 1_793_188_800,
                "utilization": 0.82,
                "isUsingOverage": true,
                "unifiedWindows": {
                    "seven_day": { "utilization": 0.31, "resetsAt": 1_793_491_200 },
                    "five_hour": { "utilization": 0.82, "resetsAt": 1_793_188_800, "status": "allowed_warning" },
                    "something_new": { "utilization": 0.5, "resetsAt": 1 }
                }
            }
        });
        let update = parse_event(&event).expect("parses");
        let ids: Vec<&str> = update.windows.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["five_hour", "seven_day"]);
        let five = &update.windows[0];
        assert_eq!(five.kind, "session");
        assert!((five.used_percent - 82.0).abs() < 1e-9);
        assert_eq!(five.window_seconds, Some(18_000));
        assert_eq!(five.resets_at, Some(1_793_188_800_000));
        assert_eq!(five.status.as_deref(), Some("allowed_warning"));
        assert_eq!(update.windows[1].kind, "weekly");
        assert!(update.using_overage);
    }

    #[test]
    fn maps_the_named_window_and_a_rejection() {
        let info = json!({
            "status": "rejected",
            "rateLimitType": "seven_day_opus",
            "resetsAt": 1_793_491_200
        });
        let update = parse_event(&json!({ "rate_limit_info": info })).expect("parses");
        assert_eq!(update.windows.len(), 1);
        let opus = &update.windows[0];
        assert_eq!(opus.id, "seven_day_opus");
        assert_eq!(opus.label.as_deref(), Some("Opus"));
        assert_eq!(opus.used_percent, 100.0);
        assert_eq!(opus.resets_at, Some(1_793_491_200_000));
        assert!(parse_event(&info).is_some());
    }

    #[test]
    fn an_allowed_window_without_a_number_is_not_guessed() {
        let update = parse_event(&json!({
            "rate_limit_info": { "status": "allowed", "rateLimitType": "five_hour", "resetsAt": 1 }
        }))
        .expect("parses");
        assert!(update.windows.is_empty());
        let threshold = parse_event(&json!({
            "rate_limit_info": { "status": "allowed_warning", "rateLimitType": "seven_day",
                                 "surpassedThreshold": 0.75 }
        }))
        .expect("parses");
        assert_eq!(threshold.windows[0].used_percent, 75.0);
    }

    #[test]
    fn ignores_other_lines() {
        assert!(parse_event(&json!({ "type": "assistant", "message": {} })).is_none());
        assert!(parse_event(&json!({ "type": "rate_limit_event" })).is_none());
        assert!(parse_event(&json!({ "rate_limit_info": { "status": "weird" } })).is_none());
        assert!(parse_event(&json!(null)).is_none());
    }

    #[test]
    fn oauth_usage_reads_zero_to_hundred_utilization_and_extra_usage() {
        let body = json!({
            "five_hour": { "utilization": 42.5, "resets_at": "2030-01-01T00:00:00Z" },
            "seven_day": { "used_percentage": 18, "resets_at": 1_793_491_200 },
            "extra_usage": { "is_enabled": true, "used_credits": 12.5 }
        });
        let parsed = parse_oauth_usage(&body, Some("Max 20x".into())).unwrap();
        assert_eq!(parsed.plan.as_deref(), Some("Max 20x"));
        assert_eq!(parsed.windows.len(), 2);
        assert_eq!(parsed.windows[0].id, "five_hour");
        assert_eq!(parsed.windows[0].used_percent, 42.5);
        assert_eq!(parsed.windows[0].resets_at, Some(1_893_456_000_000));
        assert_eq!(parsed.windows[1].id, "seven_day");
        assert_eq!(parsed.windows[1].used_percent, 18.0);
        assert_eq!(parsed.windows[1].resets_at, Some(1_793_491_200_000));
        assert_eq!(parsed.using_overage, Some(true));
    }

    #[test]
    fn credentials_plan_keychain_naming_and_rejected_token_hold() {
        let raw = "\u{feff}{\"claudeAiOauth\":{\"accessToken\":\"tok-1\",\"subscriptionType\":\"max\",\"rateLimitTier\":\"default_claude_max_20x\"}}";
        let creds = parse_credentials_json(raw).unwrap();
        assert_eq!(creds.access_token, "tok-1");
        assert_eq!(creds.plan.as_deref(), Some("Max 20x"));
        assert_eq!(read_plan_type(Some("pro"), None).as_deref(), Some("pro"));

        assert_eq!(keychain_account_from(Some("alice_1")), "alice_1");
        assert_eq!(
            keychain_account_from(Some("alice@corp.com")),
            KEYCHAIN_FALLBACK_USER
        );
        assert_eq!(keychain_service_for(None), KEYCHAIN_SERVICE_BASE);
        let scoped = keychain_service_for(Some("/tmp/custom-claude"));
        assert!(scoped.starts_with("Claude Code-credentials-"));
        assert_eq!(scoped.len(), KEYCHAIN_SERVICE_BASE.len() + 1 + 8);

        let mut holds = HashMap::new();
        let h1 = token_hash("tok-a");
        let h2 = token_hash("tok-b");
        record_hold(&mut holds, h1.clone(), HoldReason::SignedOut, 1_000);
        assert_eq!(check_hold(&mut holds, &h1, 2_000), Some(HoldReason::SignedOut));
        assert_eq!(check_hold(&mut holds, &h2, 2_000), None);
        assert_eq!(
            check_hold(&mut holds, &h1, 1_000 + SIGNED_OUT_HOLD_MS + 1),
            None
        );
    }
}
