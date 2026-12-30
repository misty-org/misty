use std::path::{Path, PathBuf};

use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use serde_json::{json, Value};

use super::{
    clamp_percent, net, timestamp_ms, Credits, HttpLimits, HttpProviderFailure, LimitWindow,
    KIND_OTHER,
};
use misty_core::run_env::non_empty_env;

const EXCHANGE_API_KEY_URL: &str = "https://api2.cursor.sh/auth/exchange_user_api_key";
const PERIOD_USAGE_URL: &str =
    "https://api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage";
const MONTHLY_WINDOW_SECONDS: i64 = 30 * 86_400;
const MAX_AUTH_FILE_BYTES: u64 = 256 * 1024;
const API_TIMEOUT_SECS: u64 = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
enum CursorCredential {
    ApiKey(String),
    SessionToken(String),
}

fn parse_auth_json(raw: &str) -> Option<CursorCredential> {
    let trimmed = raw.trim_start_matches('\u{feff}');
    let value: Value = serde_json::from_str(trimmed).ok()?;
    let obj = value.as_object()?;
    for key in [
        "accessToken",
        "access_token",
        "sessionToken",
        "session_token",
    ] {
        if let Some(tok) = obj
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(CursorCredential::SessionToken(tok.to_owned()));
        }
    }
    for key in ["apiKey", "api_key", "key", "token"] {
        if let Some(tok) = obj
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(classify_token(tok));
        }
    }
    if let Some(auth) = obj.get("auth").and_then(Value::as_object) {
        for key in ["accessToken", "access_token"] {
            if let Some(tok) = auth
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(CursorCredential::SessionToken(tok.to_owned()));
            }
        }
        for key in ["apiKey", "api_key"] {
            if let Some(tok) = auth
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(classify_token(tok));
            }
        }
    }
    None
}

fn classify_token(raw: &str) -> CursorCredential {
    if raw.starts_with("eyJ") {
        CursorCredential::SessionToken(raw.to_owned())
    } else {
        CursorCredential::ApiKey(raw.to_owned())
    }
}

// Reads Cursor's own fixed local credential file directly.
#[allow(clippy::disallowed_methods)]
fn read_auth_file(path: &Path) -> Option<CursorCredential> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_AUTH_FILE_BYTES {
        return None;
    }
    let raw = std::fs::read_to_string(path).ok()?;
    parse_auth_json(&raw)
}

fn state_db_candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    #[cfg(target_os = "macos")]
    {
        let home = crate::config::support::home_dir();
        paths.push(
            home.join("Library")
                .join("Application Support")
                .join("Cursor")
                .join("User")
                .join("globalStorage")
                .join("state.vscdb"),
        );
    }
    #[cfg(target_os = "linux")]
    {
        let home = crate::config::support::home_dir();
        if let Some(xdg) = non_empty_env("XDG_CONFIG_HOME") {
            paths.push(
                PathBuf::from(xdg)
                    .join("Cursor")
                    .join("User")
                    .join("globalStorage")
                    .join("state.vscdb"),
            );
        }
        paths.push(
            home.join(".config")
                .join("Cursor")
                .join("User")
                .join("globalStorage")
                .join("state.vscdb"),
        );
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = non_empty_env("APPDATA") {
            paths.push(
                PathBuf::from(appdata)
                    .join("Cursor")
                    .join("User")
                    .join("globalStorage")
                    .join("state.vscdb"),
            );
        }
    }
    paths
}

// Reads Cursor's local globalStorage state.vscdb read-only for its session token.
#[allow(clippy::disallowed_methods)]
fn read_state_vscdb_token(path: &Path) -> Option<CursorCredential> {
    if !path.is_file() {
        return None;
    }
    use rusqlite::{Connection, OpenFlags, OptionalExtension};
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM ItemTable WHERE key = 'cursorAuth/accessToken' LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let trimmed = raw?.trim().trim_matches('"').to_owned();
    (!trimmed.is_empty()).then_some(CursorCredential::SessionToken(trimmed))
}

fn read_channel_api_key() -> Option<String> {
    let provider = crate::config::channels::resolve_provider("cursor", None).ok()??;
    crate::config::provider_files::channel_field("cursor", &provider, "apiKey")
}

fn read_credentials() -> Option<CursorCredential> {
    if let Some(key) = non_empty_env("CURSOR_API_KEY") {
        return Some(classify_token(&key));
    }
    if let Some(key) = read_channel_api_key() {
        return Some(classify_token(&key));
    }
    let home = crate::config::support::home_dir();
    let mut files = Vec::new();
    if let Some(dir) = non_empty_env("CURSOR_CONFIG_DIR") {
        let base = crate::config::support::expand_user_path(&dir);
        files.push(base.join("auth.json"));
        files.push(base.join("cli-config.json"));
    }
    files.push(home.join(".cursor").join("auth.json"));
    files.push(home.join(".cursor").join("cli-config.json"));
    files.push(home.join(".config").join("cursor").join("auth.json"));
    if let Some(xdg) = non_empty_env("XDG_CONFIG_HOME") {
        files.push(PathBuf::from(xdg).join("cursor").join("auth.json"));
    }
    for path in files {
        if let Some(creds) = read_auth_file(&path) {
            return Some(creds);
        }
    }
    if cfg!(test) && std::env::var_os("MISTY_TEST_ENGINE_HOME").is_some() {
        return None;
    }
    for db in state_db_candidates() {
        if let Some(creds) = read_state_vscdb_token(&db) {
            return Some(creds);
        }
    }
    None
}

async fn exchange_api_key(api_key: &str) -> Result<String, HttpProviderFailure> {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    let body = json!({ "apiKey": api_key });
    let response =
        net::post_json_with_proxy_policy(EXCHANGE_API_KEY_URL, headers, &body, API_TIMEOUT_SECS)
            .await
            .map_err(|err| match err {
                net::HttpFailure::Offline(detail) => HttpProviderFailure::Offline(detail),
                net::HttpFailure::Error(msg) => HttpProviderFailure::Error(msg),
            })?;
    let status = response.status().as_u16();
    if status == 401 || status == 403 {
        return Err(HttpProviderFailure::SignedOut(Some(
            "Cursor API key was rejected. Check your Cursor sign-in or API key.".into(),
        )));
    }
    if status == 429 {
        return Err(HttpProviderFailure::Error(
            "Cursor usage is rate limited right now.".into(),
        ));
    }
    if !(200..300).contains(&status) {
        return Err(HttpProviderFailure::Error(format!(
            "Cursor auth exchange failed (HTTP {status})."
        )));
    }
    let payload: Value = response.json().await.map_err(|_| {
        HttpProviderFailure::Error("Cursor returned unreadable auth exchange data.".into())
    })?;
    payload
        .get("accessToken")
        .or_else(|| payload.get("access_token"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            HttpProviderFailure::SignedOut(Some(
                "Cursor sign-in did not return a session token.".into(),
            ))
        })
}

fn cents_to_usd(value: Option<&Value>) -> Option<f64> {
    let raw = match value? {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    raw.is_finite().then_some(raw / 100.0)
}

pub(super) fn parse_period_usage(body: &Value) -> Option<HttpLimits> {
    let obj = body.as_object()?;
    let cycle_end = obj
        .get("billingCycleEnd")
        .or_else(|| obj.get("billing_cycle_end"))
        .and_then(timestamp_ms)
        .filter(|ms| *ms > 0);

    let plan_usage = obj
        .get("planUsage")
        .or_else(|| obj.get("plan_usage"))
        .and_then(Value::as_object);
    let spend_limit = obj
        .get("spendLimitUsage")
        .or_else(|| obj.get("spend_limit_usage"))
        .and_then(Value::as_object);

    let mut windows = Vec::new();
    if let Some(pu) = plan_usage {
        if let Some(pct) = pu
            .get("autoPercentUsed")
            .or_else(|| pu.get("auto_percent_used"))
            .and_then(clamp_percent)
        {
            windows.push(LimitWindow {
                id: "cursor_models".into(),
                kind: KIND_OTHER.into(),
                label: Some("Cursor models".into()),
                used_percent: pct,
                window_seconds: Some(MONTHLY_WINDOW_SECONDS),
                resets_at: cycle_end,
                status: (pct >= 100.0).then(|| "rejected".into()),
            });
        }
        if let Some(pct) = pu
            .get("apiPercentUsed")
            .or_else(|| pu.get("api_percent_used"))
            .and_then(clamp_percent)
        {
            windows.push(LimitWindow {
                id: "other_models".into(),
                kind: KIND_OTHER.into(),
                label: Some("Other models".into()),
                used_percent: pct,
                window_seconds: Some(MONTHLY_WINDOW_SECONDS),
                resets_at: cycle_end,
                status: (pct >= 100.0).then(|| "rejected".into()),
            });
        }
        if windows.is_empty() {
            if let Some(pct) = pu
                .get("totalPercentUsed")
                .or_else(|| pu.get("total_percent_used"))
                .and_then(clamp_percent)
            {
                windows.push(LimitWindow {
                    id: "billing_cycle".into(),
                    kind: KIND_OTHER.into(),
                    label: Some("Billing cycle".into()),
                    used_percent: pct,
                    window_seconds: Some(MONTHLY_WINDOW_SECONDS),
                    resets_at: cycle_end,
                    status: (pct >= 100.0).then(|| "rejected".into()),
                });
            }
        }
    }

    let used_usd = plan_usage.and_then(|pu| {
        cents_to_usd(
            pu.get("totalSpend")
                .or_else(|| pu.get("total_spend"))
                .or_else(|| pu.get("includedSpend"))
                .or_else(|| pu.get("included_spend")),
        )
    });
    let limit_usd = plan_usage.and_then(|pu| cents_to_usd(pu.get("limit")));
    let remaining_usd = plan_usage.and_then(|pu| cents_to_usd(pu.get("remaining")));
    let on_demand_used = spend_limit.and_then(|sl| {
        cents_to_usd(
            sl.get("individualUsed")
                .or_else(|| sl.get("individual_used")),
        )
    });

    let balance = match (used_usd, limit_usd, remaining_usd) {
        (Some(used), Some(limit), _) if limit > 0.0 => Some(format!("${used:.2} / ${limit:.2}")),
        (_, _, Some(rem)) => Some(format!("${rem:.2} left")),
        (Some(used), _, _) if used > 0.0 => Some(format!("${used:.2} spent")),
        _ => on_demand_used
            .filter(|v| *v > 0.0)
            .map(|v| format!("${v:.2} on-demand")),
    };

    let credits = balance.map(|bal| Credits {
        has_credits: true,
        unlimited: false,
        balance: Some(bal),
    });

    let using_overage = (on_demand_used.is_some_and(|v| v > 0.0)
        || matches!((used_usd, limit_usd), (Some(u), Some(l)) if l > 0.0 && u > l))
    .then_some(true);

    if windows.is_empty() && credits.is_none() && cycle_end.is_none() {
        return None;
    }

    Some(HttpLimits {
        plan: None,
        windows,
        credits,
        using_overage,
        source: "Cursor dashboard",
    })
}

pub async fn read_rate_limits() -> Result<HttpLimits, HttpProviderFailure> {
    let creds = tokio::task::spawn_blocking(read_credentials)
        .await
        .ok()
        .flatten();
    let Some(creds) = creds else {
        return Err(HttpProviderFailure::NoCredentials(Some(
            "Sign in to Cursor or set CURSOR_API_KEY to see usage.".into(),
        )));
    };
    let access_token = match creds {
        CursorCredential::SessionToken(token) => token,
        CursorCredential::ApiKey(key) => exchange_api_key(&key).await?,
    };

    let mut headers = HeaderMap::new();
    let auth = HeaderValue::from_str(&format!("Bearer {access_token}")).map_err(|_| {
        HttpProviderFailure::SignedOut(Some("Cursor session token is invalid.".into()))
    })?;
    headers.insert(AUTHORIZATION, auth);
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    headers.insert("Connect-Protocol-Version", HeaderValue::from_static("1"));

    let response =
        net::post_json_with_proxy_policy(PERIOD_USAGE_URL, headers, &json!({}), API_TIMEOUT_SECS)
            .await
            .map_err(|err| match err {
                net::HttpFailure::Offline(detail) => HttpProviderFailure::Offline(detail),
                net::HttpFailure::Error(msg) => HttpProviderFailure::Error(msg),
            })?;
    let status = response.status().as_u16();
    if status == 401 || status == 403 {
        return Err(HttpProviderFailure::SignedOut(Some(
            "Cursor sign-in expired. Sign in to Cursor again.".into(),
        )));
    }
    if status == 429 {
        return Err(HttpProviderFailure::Error(
            "Cursor usage is rate limited right now.".into(),
        ));
    }
    if !(200..300).contains(&status) {
        return Err(HttpProviderFailure::Error(format!(
            "Cursor usage request failed (HTTP {status})."
        )));
    }
    let body: Value = response
        .json()
        .await
        .map_err(|_| HttpProviderFailure::Error("Cursor returned unreadable usage data.".into()))?;
    parse_period_usage(&body)
        .ok_or_else(|| HttpProviderFailure::Error("Cursor returned unexpected usage data.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_cursor_period_usage_windows_and_cents() {
        let payload = json!({
            "billingCycleStart": 1_790_000_000_000i64,
            "billingCycleEnd": 1_792_592_000_000i64,
            "planUsage": {
                "autoPercentUsed": 38.5,
                "apiPercentUsed": 82.0,
                "totalSpend": 1560,
                "limit": 2000,
                "remaining": 440
            },
            "spendLimitUsage": {
                "individualLimit": 1000,
                "individualUsed": 250
            }
        });
        let parsed = parse_period_usage(&payload).expect("parses");
        assert_eq!(parsed.windows.len(), 2);
        assert_eq!(parsed.windows[0].id, "cursor_models");
        assert_eq!(parsed.windows[0].label.as_deref(), Some("Cursor models"));
        assert_eq!(parsed.windows[0].used_percent, 38.5);
        assert_eq!(parsed.windows[0].resets_at, Some(1_792_592_000_000));
        assert_eq!(parsed.windows[1].id, "other_models");
        assert_eq!(parsed.windows[1].used_percent, 82.0);
        assert_eq!(
            parsed.credits.as_ref().and_then(|c| c.balance.as_deref()),
            Some("$15.60 / $20.00")
        );
        assert_eq!(parsed.using_overage, Some(true));
    }

    #[test]
    fn parses_cursor_auth_json_variants() {
        assert_eq!(
            parse_auth_json(r#"{"accessToken":"eyJhbGciOiJFUzI1NiJ9.x.y"}"#),
            Some(CursorCredential::SessionToken(
                "eyJhbGciOiJFUzI1NiJ9.x.y".into()
            ))
        );
        assert_eq!(
            parse_auth_json(r#"{"apiKey":"crsr_test_key"}"#),
            Some(CursorCredential::ApiKey("crsr_test_key".into()))
        );
    }
}
