// Adapted from Orca src/main/rate-limits/providers/grok/{grok-auth,grok-fetcher,grok-usage-result}.ts
// (MIT, Copyright (c) 2026 Lovecast Inc.). See NOTICE.

use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION};
use serde_json::Value;

use super::{
    clamp_f64, net, system_now_ms, timestamp_ms, title_case, LimitWindow, ProviderLimits,
    KIND_OTHER, KIND_WEEKLY, WEEKLY_WINDOW_SECONDS,
};

const BILLING_CREDITS_URL: &str = "https://cli-chat-proxy.grok.com/v1/billing?format=credits";
const BILLING_DEFAULT_URL: &str = "https://cli-chat-proxy.grok.com/v1/billing";
const GROK_CLI_AUTH_HEADER: &str = "xai-grok-cli";
const PREFERRED_ISSUER: &str = "https://auth.x.ai";
const CURSOR_AUTH_KEY: &str = "cursor::session";
const TOKEN_SKEW_MS: i64 = 5 * 60 * 1000;
const MONTHLY_WINDOW_SECONDS: i64 = 30 * 86_400;
const MAX_AUTH_FILE_BYTES: u64 = 256 * 1024;
const API_TIMEOUT_SECS: u64 = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct GrokSession {
    pub access_token: String,
    pub user_id: Option<String>,
    pub expires_at_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum GrokAuthRead {
    Missing,
    Error(String),
    CursorIssued,
    Ok(GrokSession),
}

pub(super) fn is_fresh(session: &GrokSession, now_ms: i64) -> bool {
    match session.expires_at_ms {
        None => true,
        Some(exp) => exp - now_ms > TOKEN_SKEW_MS,
    }
}

pub(super) fn read_auth(now_ms: i64) -> GrokAuthRead {
    let path = crate::config::support::engine_home(Some("GROK_HOME"), ".grok").join("auth.json");
    let Ok(meta) = std::fs::metadata(&path) else {
        return GrokAuthRead::Missing;
    };
    if meta.len() > MAX_AUTH_FILE_BYTES {
        return GrokAuthRead::Error("Grok auth file is invalid.".into());
    }
    match std::fs::read_to_string(&path) {
        Ok(raw) => parse_auth_json(&raw, now_ms),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => GrokAuthRead::Missing,
        Err(_) => GrokAuthRead::Error("Unable to read Grok auth file.".into()),
    }
}

fn is_preferred_key(key: &str) -> bool {
    key == PREFERRED_ISSUER || key.starts_with(&format!("{PREFERRED_ISSUER}::"))
}

fn session_from_entry(entry: &Value) -> Option<GrokSession> {
    let token = entry.get("key")?.as_str()?.trim();
    if token.is_empty() {
        return None;
    }
    let user_id = entry
        .get("user_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let expires_at_ms = entry.get("expires_at").and_then(timestamp_ms);
    Some(GrokSession {
        access_token: token.to_owned(),
        user_id,
        expires_at_ms,
    })
}

pub(super) fn parse_auth_json(raw: &str, now_ms: i64) -> GrokAuthRead {
    let trimmed = raw.trim_start_matches('\u{feff}');
    let Ok(parsed) = serde_json::from_str::<Value>(trimmed) else {
        return GrokAuthRead::Error("Grok auth file is invalid.".into());
    };
    let Some(map) = parsed.as_object() else {
        return GrokAuthRead::Error("Grok auth file is invalid.".into());
    };
    let mut preferred_seen = false;
    let mut expired_preferred: Option<GrokSession> = None;
    let mut fallback: Option<GrokSession> = None;
    let mut has_cursor = false;

    for (key, entry) in map {
        let preferred = is_preferred_key(key);
        preferred_seen |= preferred;
        let Some(session) = session_from_entry(entry) else {
            continue;
        };
        if key == CURSOR_AUTH_KEY {
            has_cursor = true;
            continue;
        }
        if preferred {
            if is_fresh(&session, now_ms) {
                return GrokAuthRead::Ok(session);
            }
            if expired_preferred.is_none() {
                expired_preferred = Some(session);
            }
            continue;
        }
        if fallback.is_none() {
            fallback = Some(session);
        }
    }

    if let Some(selected) = expired_preferred.or_else(|| (!preferred_seen).then_some(fallback).flatten()) {
        return GrokAuthRead::Ok(selected);
    }
    if has_cursor {
        return GrokAuthRead::CursorIssued;
    }
    GrokAuthRead::Missing
}

fn report(status: &str, error: Option<String>) -> ProviderLimits {
    ProviderLimits {
        id: "grok".into(),
        status: status.into(),
        plan: None,
        windows: Vec::new(),
        credits: None,
        using_overage: None,
        fetched_at: None,
        error,
        source: "Grok billing".into(),
    }
}

fn format_tier(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let stripped = trimmed
        .strip_prefix("SUBSCRIPTION_TIER_")
        .or_else(|| trimmed.strip_prefix("subscription_tier_"))
        .unwrap_or(trimmed);
    title_case(stripped)
}

fn parse_money_val(value: Option<&Value>) -> Option<f64> {
    let raw = value?.get("val")?;
    let num = match raw {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    num.is_finite().then_some(num)
}

fn resolve_billing_config(data: &Value) -> Option<&Value> {
    if let Some(config) = data.get("config").filter(|v| v.is_object()) {
        return Some(config);
    }
    const FLAT_FIELDS: [&str; 10] = [
        "creditUsagePercent",
        "currentPeriod",
        "billingPeriodStart",
        "billingPeriodEnd",
        "subscriptionTier",
        "monthlyLimit",
        "used",
        "onDemandCap",
        "onDemandUsed",
        "prepaidBalance",
    ];
    FLAT_FIELDS
        .iter()
        .any(|field| data.get(*field).is_some_and(|v| !v.is_null()))
        .then_some(data)
}

fn is_free_tier(tier: Option<&str>) -> bool {
    let lower = tier.unwrap_or_default().trim().to_ascii_lowercase();
    lower == "free" || lower == "subscription_tier_free"
}

fn period_end_ms(config: &Value) -> Option<i64> {
    config
        .get("currentPeriod")
        .and_then(|p| p.get("end"))
        .or_else(|| config.get("billingPeriodEnd"))
        .and_then(timestamp_ms)
        .filter(|ms| *ms > 0)
}

fn has_confirmed_weekly_period(config: &Value) -> bool {
    let Some(period) = config.get("currentPeriod").filter(|v| v.is_object()) else {
        return false;
    };
    if period.get("type").and_then(Value::as_str) != Some("USAGE_PERIOD_TYPE_WEEKLY") {
        return false;
    }
    let p_start = period.get("start").and_then(timestamp_ms);
    let b_start = config.get("billingPeriodStart").and_then(timestamp_ms);
    let p_end = period.get("end").and_then(timestamp_ms);
    let b_end = config.get("billingPeriodEnd").and_then(timestamp_ms);
    p_start.is_some() && p_start == b_start && p_end.is_some() && p_end == b_end
}

fn reports_positive_spend(config: &Value) -> bool {
    [config.get("onDemandUsed"), config.get("used")]
        .into_iter()
        .any(|v| parse_money_val(v).is_some_and(|n| n > 0.0))
}

fn omitted_percent_is_unreported(config: &Value) -> bool {
    if parse_money_val(config.get("onDemandCap")) == Some(0.0) {
        return reports_positive_spend(config);
    }
    [
        config.get("onDemandCap"),
        config.get("onDemandUsed"),
        config.get("prepaidBalance"),
        config.get("monthlyLimit"),
        config.get("used"),
    ]
    .into_iter()
    .any(|v| parse_money_val(v) == Some(0.0))
}

fn map_monthly_usage(config: &Value) -> Option<LimitWindow> {
    let limit = parse_money_val(config.get("monthlyLimit"))?;
    let used = parse_money_val(config.get("used"))?;
    if limit <= 0.0 {
        return None;
    }
    Some(LimitWindow {
        id: "monthly".into(),
        kind: KIND_OTHER.into(),
        label: Some("Monthly".into()),
        used_percent: clamp_f64((used / limit) * 100.0),
        window_seconds: Some(MONTHLY_WINDOW_SECONDS),
        resets_at: period_end_ms(config),
        status: None,
    })
}

fn map_weekly_credits(config: &Value, tier_override: Option<&str>) -> Option<LimitWindow> {
    let tier = tier_override.or_else(|| config.get("subscriptionTier").and_then(Value::as_str));
    let used_percent = match config.get("creditUsagePercent") {
        Some(Value::Number(n)) => n.as_f64().filter(|v| v.is_finite())?,
        Some(v) if !v.is_null() => return None,
        _ => {
            if is_free_tier(tier)
                || omitted_percent_is_unreported(config)
                || map_monthly_usage(config).is_some()
            {
                return None;
            }
            if has_confirmed_weekly_period(config) {
                0.0
            } else {
                return None;
            }
        }
    };
    Some(LimitWindow {
        id: "weekly".into(),
        kind: KIND_WEEKLY.into(),
        label: Some("Weekly".into()),
        used_percent: clamp_f64(used_percent),
        window_seconds: Some(WEEKLY_WINDOW_SECONDS),
        resets_at: period_end_ms(config),
        status: None,
    })
}

fn parse_billing_windows(
    credits_data: &Value,
    default_data: Option<&Value>,
) -> Option<(Option<String>, Vec<LimitWindow>)> {
    let config = resolve_billing_config(credits_data)?;
    let credits_tier = config
        .get("subscriptionTier")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let has_explicit_percent = config
        .get("creditUsagePercent")
        .and_then(Value::as_f64)
        .is_some_and(f64::is_finite);
    if has_explicit_percent || credits_tier.is_some() {
        if let Some(weekly) = map_weekly_credits(config, credits_tier) {
            return Some((format_tier(credits_tier), vec![weekly]));
        }
    }
    if let Some(monthly) = map_monthly_usage(config) {
        return Some((format_tier(credits_tier), vec![monthly]));
    }
    let fallback_cfg = default_data.and_then(|d| d.get("config").or(Some(d)))?;
    let fallback_tier = fallback_cfg
        .get("subscriptionTier")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let effective_tier = credits_tier.or(fallback_tier);
    let mut windows = Vec::new();
    if let Some(monthly) = map_monthly_usage(fallback_cfg) {
        windows.push(monthly);
    } else if !reports_positive_spend(fallback_cfg) {
        let mut merged = config.clone();
        if let (Some(obj), Some(fb_obj)) = (merged.as_object_mut(), fallback_cfg.as_object()) {
            for key in ["onDemandCap", "used"] {
                if !obj.contains_key(key) {
                    if let Some(val) = fb_obj.get(key) {
                        obj.insert(key.into(), val.clone());
                    }
                }
            }
        }
        if let Some(weekly) = map_weekly_credits(&merged, effective_tier) {
            windows.push(weekly);
        }
    }
    Some((format_tier(effective_tier), windows))
}

fn billing_headers(session: &GrokSession) -> Result<HeaderMap, String> {
    let mut headers = HeaderMap::new();
    let auth = HeaderValue::from_str(&format!("Bearer {}", session.access_token))
        .map_err(|_| "Invalid Grok session token.".to_owned())?;
    headers.insert(AUTHORIZATION, auth);
    headers.insert(
        "X-XAI-Token-Auth",
        HeaderValue::from_static(GROK_CLI_AUTH_HEADER),
    );
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    if let Some(uid) = &session.user_id {
        if let Ok(val) = HeaderValue::from_str(uid) {
            headers.insert("x-userid", val);
        }
    }
    Ok(headers)
}

async fn fetch_billing_json(url: &str, headers: &HeaderMap) -> Result<Value, ProviderLimits> {
    let response = net::get_with_proxy_policy(url, headers.clone(), API_TIMEOUT_SECS)
        .await
        .map_err(|err| match err {
            net::HttpFailure::Offline(detail) => report("offline", detail),
            net::HttpFailure::Error(msg) => report("error", Some(msg)),
        })?;
    let status = response.status().as_u16();
    if status == 401 || status == 403 {
        return Err(report(
            "signedOut",
            Some("Grok sign-in expired. Run grok to sign in again.".into()),
        ));
    }
    if status == 429 {
        return Err(report(
            "error",
            Some("Grok usage is rate limited right now.".into()),
        ));
    }
    if !(200..300).contains(&status) {
        return Err(report(
            "error",
            Some(format!("Grok usage request failed (HTTP {status}).")),
        ));
    }
    response
        .json::<Value>()
        .await
        .map_err(|_| report("error", Some("Grok returned unreadable billing data.".into())))
}

pub(super) async fn fetch_billing(session: &GrokSession) -> ProviderLimits {
    let headers = match billing_headers(session) {
        Ok(h) => h,
        Err(msg) => return report("error", Some(msg)),
    };
    let credits_data = match fetch_billing_json(BILLING_CREDITS_URL, &headers).await {
        Ok(v) => v,
        Err(row) => return row,
    };
    let initial = parse_billing_windows(&credits_data, None);
    let (plan, windows) = match initial {
        Some((plan, windows)) if !windows.is_empty() => (plan, windows),
        _ => {
            let default_data = match fetch_billing_json(BILLING_DEFAULT_URL, &headers).await {
                Ok(v) => v,
                Err(row) => return row,
            };
            match parse_billing_windows(&credits_data, Some(&default_data)) {
                Some(pair) => pair,
                None => {
                    return report(
                        "noQuota",
                        Some("Grok did not report a usage percentage for this account.".into()),
                    );
                }
            }
        }
    };
    if windows.is_empty() {
        let mut row = report(
            "noQuota",
            Some("Grok did not report a usage percentage for this account.".into()),
        );
        row.plan = plan;
        row.fetched_at = Some(system_now_ms());
        return row;
    }
    ProviderLimits {
        id: "grok".into(),
        status: "ok".into(),
        plan,
        windows,
        credits: None,
        using_overage: None,
        fetched_at: Some(system_now_ms()),
        error: None,
        source: "Grok billing".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: i64 = 1_790_000_000_000;

    #[test]
    fn auth_json_prefers_fresh_xai_over_cursor_and_detects_cursor_only() {
        let both = json!({
            "cursor::session": { "key": "cur-tok", "expires_at": "2030-01-01T00:00:00Z" },
            "https://auth.x.ai::abc": {
                "key": "xai-tok",
                "user_id": "uid-1",
                "email": "person@example.com",
                "expires_at": "2030-01-01T00:00:00Z"
            }
        })
        .to_string();
        assert_eq!(
            parse_auth_json(&both, NOW),
            GrokAuthRead::Ok(GrokSession {
                access_token: "xai-tok".into(),
                user_id: Some("uid-1".into()),
                expires_at_ms: Some(1_893_456_000_000),
            })
        );

        let cursor_only = json!({
            "cursor::session": { "key": "cur-tok" }
        })
        .to_string();
        assert_eq!(parse_auth_json(&cursor_only, NOW), GrokAuthRead::CursorIssued);

        let tokenless = json!({ "https://auth.x.ai": { "email": "a@b.c" } }).to_string();
        assert_eq!(parse_auth_json(&tokenless, NOW), GrokAuthRead::Missing);
    }

    #[test]
    fn billing_maps_weekly_monthly_and_avoids_synthesizing_free_zero() {
        let weekly = json!({
            "config": {
                "creditUsagePercent": 37.5,
                "subscriptionTier": "SUBSCRIPTION_TIER_GROK_PRO",
                "billingPeriodEnd": "2030-01-01T00:00:00Z"
            }
        });
        let (plan, windows) = parse_billing_windows(&weekly, None).unwrap();
        assert_eq!(plan.as_deref(), Some("Grok Pro"));
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].id, "weekly");
        assert_eq!(windows[0].used_percent, 37.5);

        let monthly = json!({
            "subscriptionTier": "supergrok",
            "monthlyLimit": { "val": "100" },
            "used": { "val": "25" }
        });
        let (plan, windows) = parse_billing_windows(&monthly, None).unwrap();
        assert_eq!(plan.as_deref(), Some("Supergrok"));
        assert_eq!(windows[0].id, "monthly");
        assert_eq!(windows[0].used_percent, 25.0);

        let free_omitted = json!({
            "subscriptionTier": "SUBSCRIPTION_TIER_FREE",
            "currentPeriod": {
                "type": "USAGE_PERIOD_TYPE_WEEKLY",
                "start": "2030-01-01T00:00:00Z",
                "end": "2030-01-08T00:00:00Z"
            },
            "billingPeriodStart": "2030-01-01T00:00:00Z",
            "billingPeriodEnd": "2030-01-08T00:00:00Z"
        });
        let (_, windows) = parse_billing_windows(&free_omitted, Some(&free_omitted)).unwrap();
        assert!(windows.is_empty());

        let confirmed_paid_zero = json!({
            "subscriptionTier": "pro",
            "currentPeriod": {
                "type": "USAGE_PERIOD_TYPE_WEEKLY",
                "start": "2030-01-01T00:00:00Z",
                "end": "2030-01-08T00:00:00Z"
            },
            "billingPeriodStart": "2030-01-01T00:00:00Z",
            "billingPeriodEnd": "2030-01-08T00:00:00Z"
        });
        let (_, windows) = parse_billing_windows(&confirmed_paid_zero, None).unwrap();
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].used_percent, 0.0);
    }
}
