use std::path::{Path, PathBuf};

use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION};
use serde_json::Value;

use super::{
    clamp_percent, net, timestamp_ms, title_case, HttpLimits, HttpProviderFailure, LimitWindow,
    KIND_OTHER, KIND_SESSION, KIND_WEEKLY, SESSION_WINDOW_SECONDS, WEEKLY_WINDOW_SECONDS,
};
use misty_core::run_env::non_empty_env;

const PRIMARY_USAGE_URL: &str = "https://opencode.ai/inference/go/v1/usage";
const LEGACY_USAGE_URL: &str = "https://opencode.ai/zen/go/v1/usage";
const MONTHLY_WINDOW_SECONDS: i64 = 30 * 86_400;
const MAX_AUTH_FILE_BYTES: u64 = 256 * 1024;
const API_TIMEOUT_SECS: u64 = 10;

fn token_from_entry(value: &Value) -> Option<String> {
    if let Some(s) = value.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        return Some(s.to_owned());
    }
    let obj = value.as_object()?;
    for key in ["key", "apiKey", "api_key", "access", "accessToken", "token"] {
        if let Some(tok) = obj
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(tok.to_owned());
        }
    }
    None
}

pub(super) fn parse_auth_json(raw: &str) -> Option<String> {
    let trimmed = raw.trim_start_matches('\u{feff}');
    let value: Value = serde_json::from_str(trimmed).ok()?;
    let obj = value.as_object()?;
    for key in ["opencode-go", "opencode_go", "opencode"] {
        if let Some(entry) = obj.get(key) {
            if let Some(tok) = token_from_entry(entry) {
                return Some(tok);
            }
        }
    }
    token_from_entry(&value)
}

// Reads OpenCode's own fixed local auth file directly.
#[allow(clippy::disallowed_methods)]
fn read_auth_file(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_AUTH_FILE_BYTES {
        return None;
    }
    let raw = std::fs::read_to_string(path).ok()?;
    parse_auth_json(&raw)
}

fn read_channel_api_key() -> Option<String> {
    if let Ok(Some(provider)) = crate::config::channels::resolve_provider("opencode", None) {
        if let Some(key) =
            crate::config::provider_files::channel_field("opencode", &provider, "apiKey")
        {
            return Some(key);
        }
    }
    let config = crate::config::channels::read_config().ok()?;
    for engine in ["claude", "codex"] {
        let Some(section) = config.section(engine) else {
            continue;
        };
        for id in section.ordered_ids() {
            let Some(raw) = section.providers.get(&id) else {
                continue;
            };
            let base = crate::config::provider_files::channel_field(engine, raw, "baseUrl");
            let is_go = base.as_deref().is_some_and(|url| {
                reqwest::Url::parse(url).ok().is_some_and(|u| {
                    u.host_str()
                        .is_some_and(|h| h.eq_ignore_ascii_case("opencode.ai"))
                        && u.path().contains("/go")
                })
            });
            if !is_go {
                continue;
            }
            if let Ok(Some(resolved)) = crate::config::channels::resolve_provider(engine, Some(&id))
            {
                if let Some(key) =
                    crate::config::provider_files::channel_field(engine, &resolved, "apiKey")
                {
                    return Some(key);
                }
            }
        }
    }
    None
}

fn read_token() -> Option<String> {
    for key in ["OPENCODE_GO_API_KEY", "OPENCODE_API_KEY"] {
        if let Some(tok) = non_empty_env(key) {
            return Some(tok);
        }
    }
    if let Some(tok) = read_channel_api_key() {
        return Some(tok);
    }
    let home = crate::config::support::home_dir();
    let mut candidates = Vec::new();
    if let Some(dir) = non_empty_env("OPENCODE_CONFIG_DIR") {
        candidates.push(crate::config::support::expand_user_path(&dir).join("auth.json"));
    }
    if let Some(xdg) = non_empty_env("XDG_DATA_HOME") {
        candidates.push(PathBuf::from(xdg).join("opencode").join("auth.json"));
    }
    if let Some(xdg) = non_empty_env("XDG_CONFIG_HOME") {
        candidates.push(PathBuf::from(xdg).join("opencode").join("auth.json"));
    }
    candidates.push(
        home.join(".local")
            .join("share")
            .join("opencode")
            .join("auth.json"),
    );
    candidates.push(home.join(".config").join("opencode").join("auth.json"));
    #[cfg(target_os = "macos")]
    candidates.push(
        home.join("Library")
            .join("Application Support")
            .join("opencode")
            .join("auth.json"),
    );
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = non_empty_env("LOCALAPPDATA") {
            candidates.push(PathBuf::from(local).join("opencode").join("auth.json"));
        }
        if let Some(appdata) = non_empty_env("APPDATA") {
            candidates.push(PathBuf::from(appdata).join("opencode").join("auth.json"));
        }
    }
    for path in candidates {
        if let Some(tok) = read_auth_file(&path) {
            return Some(tok);
        }
    }
    None
}

fn parse_window(
    root: &serde_json::Map<String, Value>,
    keys: &[&str],
    id: &str,
    kind: &str,
    label: &str,
    window_seconds: i64,
) -> Option<LimitWindow> {
    let entry = keys
        .iter()
        .find_map(|key| root.get(*key).and_then(Value::as_object))?;
    let used_percent = ["percent", "usedPercent", "used_percent", "utilization"]
        .iter()
        .find_map(|key| entry.get(*key).and_then(clamp_percent))?;
    let resets_at = ["resetsAt", "resets_at", "resetAt", "reset_at"]
        .iter()
        .find_map(|key| entry.get(*key).and_then(timestamp_ms))
        .filter(|ms| *ms > 0);
    let raw_status = entry
        .get("status")
        .and_then(Value::as_str)
        .map(str::to_ascii_lowercase);
    let status = match raw_status.as_deref() {
        Some("rate-limited" | "rate_limited" | "limited" | "rejected") => Some("rejected".into()),
        _ if used_percent >= 100.0 => Some("rejected".into()),
        _ => None,
    };
    Some(LimitWindow {
        id: id.into(),
        kind: kind.into(),
        label: Some(label.into()),
        used_percent,
        window_seconds: Some(window_seconds),
        resets_at,
        status,
    })
}

pub(super) fn parse_usage(body: &Value) -> Option<HttpLimits> {
    let root = body
        .get("usage")
        .and_then(Value::as_object)
        .or_else(|| body.as_object())?;
    let mut windows = Vec::new();
    if let Some(w) = parse_window(
        root,
        &["rolling", "fiveHour", "five_hour", "session"],
        "five_hour",
        KIND_SESSION,
        "5-hour",
        SESSION_WINDOW_SECONDS,
    ) {
        windows.push(w);
    }
    if let Some(w) = parse_window(
        root,
        &["weekly", "sevenDay", "seven_day"],
        "weekly",
        KIND_WEEKLY,
        "Weekly",
        WEEKLY_WINDOW_SECONDS,
    ) {
        windows.push(w);
    }
    if let Some(w) = parse_window(
        root,
        &["monthly", "thirtyDay", "thirty_day"],
        "monthly",
        KIND_OTHER,
        "Monthly",
        MONTHLY_WINDOW_SECONDS,
    ) {
        windows.push(w);
    }
    if windows.is_empty() {
        return None;
    }
    let plan = body
        .get("plan")
        .or_else(|| body.get("tier"))
        .and_then(Value::as_str)
        .and_then(title_case)
        .or_else(|| Some("Go".into()));
    Some(HttpLimits {
        plan,
        windows,
        credits: None,
        using_overage: None,
        source: "OpenCode Go API",
    })
}

pub async fn read_rate_limits() -> Result<HttpLimits, HttpProviderFailure> {
    let token = tokio::task::spawn_blocking(read_token).await.ok().flatten();
    let Some(token) = token else {
        return Err(HttpProviderFailure::NoCredentials(Some(
            "Sign in to OpenCode Go or set OPENCODE_API_KEY to see usage.".into(),
        )));
    };

    let mut headers = HeaderMap::new();
    let auth = HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| {
        HttpProviderFailure::SignedOut(Some("OpenCode Go API key is invalid.".into()))
    })?;
    headers.insert(AUTHORIZATION, auth);
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));

    let mut response =
        net::get_with_proxy_policy(PRIMARY_USAGE_URL, headers.clone(), API_TIMEOUT_SECS)
            .await
            .map_err(|err| match err {
                net::HttpFailure::Offline(detail) => HttpProviderFailure::Offline(detail),
                net::HttpFailure::Error(msg) => HttpProviderFailure::Error(msg),
            })?;
    if response.status().as_u16() == 404 {
        response = net::get_with_proxy_policy(LEGACY_USAGE_URL, headers, API_TIMEOUT_SECS)
            .await
            .map_err(|err| match err {
                net::HttpFailure::Offline(detail) => HttpProviderFailure::Offline(detail),
                net::HttpFailure::Error(msg) => HttpProviderFailure::Error(msg),
            })?;
    }
    let status = response.status().as_u16();
    if status == 401 || status == 403 {
        return Err(HttpProviderFailure::SignedOut(Some(
            "OpenCode Go sign-in expired. Run opencode auth login to sign in again.".into(),
        )));
    }
    if status == 429 {
        return Err(HttpProviderFailure::Error(
            "OpenCode Go usage is rate limited right now.".into(),
        ));
    }
    if !(200..300).contains(&status) {
        return Err(HttpProviderFailure::Error(format!(
            "OpenCode Go usage request failed (HTTP {status})."
        )));
    }
    let body: Value = response.json().await.map_err(|_| {
        HttpProviderFailure::Error("OpenCode Go returned unreadable usage data.".into())
    })?;
    parse_usage(&body).ok_or_else(|| {
        HttpProviderFailure::Error("OpenCode Go returned unexpected usage data.".into())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_opencode_go_windows_and_rate_limited_status() {
        let body = json!({
            "usage": {
                "rolling": { "status": "rate-limited", "percent": 100, "resetsAt": "2030-01-01T14:30:00Z" },
                "weekly": { "status": "ok", "percent": 40, "resetsAt": "2030-01-04T00:00:00Z" },
                "monthly": { "status": "ok", "percent": 12, "resetsAt": "2030-02-01T00:00:00Z" }
            }
        });
        let parsed = parse_usage(&body).expect("parses");
        assert_eq!(parsed.plan.as_deref(), Some("Go"));
        assert_eq!(parsed.windows.len(), 3);
        assert_eq!(parsed.windows[0].id, "five_hour");
        assert_eq!(parsed.windows[0].status.as_deref(), Some("rejected"));
        assert_eq!(parsed.windows[1].id, "weekly");
        assert_eq!(parsed.windows[1].used_percent, 40.0);
        assert_eq!(parsed.windows[2].id, "monthly");
        assert_eq!(parsed.windows[2].used_percent, 12.0);
    }

    #[test]
    fn parses_opencode_auth_json() {
        assert_eq!(
            parse_auth_json(r#"{"opencode-go":{"type":"api","key":"oc_go_123"}}"#).as_deref(),
            Some("oc_go_123")
        );
    }
}
