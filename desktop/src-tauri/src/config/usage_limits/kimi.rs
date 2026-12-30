use std::path::{Path, PathBuf};

use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, USER_AGENT};
use serde_json::Value;

use super::{
    clamp_f64, clamp_percent, net, timestamp_ms, title_case, HttpLimits, HttpProviderFailure,
    LimitWindow, KIND_OTHER, KIND_SESSION, KIND_WEEKLY, SESSION_WINDOW_SECONDS,
    WEEKLY_WINDOW_SECONDS,
};
use misty_core::run_env::non_empty_env;

const DEFAULT_USAGE_URL: &str = "https://api.kimi.com/coding/v1/usages";
const ALLOWED_HOSTS: [&str; 2] = ["api.kimi.com", "api.kimi.ai"];
const MONTHLY_WINDOW_SECONDS: i64 = 30 * 86_400;
const MAX_AUTH_FILE_BYTES: u64 = 256 * 1024;
const API_TIMEOUT_SECS: u64 = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
struct KimiCredentials {
    token: String,
    usage_url: String,
}

fn usage_url_from_base(base: Option<&str>) -> String {
    let Some(raw) = base.map(str::trim).filter(|s| !s.is_empty()) else {
        return DEFAULT_USAGE_URL.into();
    };
    let Ok(parsed) = reqwest::Url::parse(raw) else {
        return DEFAULT_USAGE_URL.into();
    };
    if parsed.scheme() != "https" {
        return DEFAULT_USAGE_URL.into();
    }
    let Some(host) = parsed.host_str() else {
        return DEFAULT_USAGE_URL.into();
    };
    if !ALLOWED_HOSTS
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
    {
        return DEFAULT_USAGE_URL.into();
    }
    let trimmed = raw.trim_end_matches('/');
    if trimmed.ends_with("/usages") {
        trimmed.to_owned()
    } else if trimmed.ends_with("/coding/v1") {
        format!("{trimmed}/usages")
    } else if trimmed.ends_with("/coding") {
        format!("{trimmed}/v1/usages")
    } else {
        DEFAULT_USAGE_URL.into()
    }
}

fn parse_credentials_json(raw: &str) -> Option<KimiCredentials> {
    let trimmed = raw.trim_start_matches('\u{feff}');
    let value: Value = serde_json::from_str(trimmed).ok()?;
    let obj = value.as_object()?;
    let token = [
        "access_token",
        "accessToken",
        "api_key",
        "apiKey",
        "token",
        "key",
    ]
    .iter()
    .find_map(|key| obj.get(*key).and_then(Value::as_str))
    .map(str::trim)
    .filter(|s| !s.is_empty())?
    .to_owned();
    let base = obj
        .get("base_url")
        .or_else(|| obj.get("baseUrl"))
        .and_then(Value::as_str);
    Some(KimiCredentials {
        token,
        usage_url: usage_url_from_base(base),
    })
}

fn parse_config_toml(raw: &str) -> Option<KimiCredentials> {
    let doc: toml::Value = raw.parse().ok()?;
    let providers = doc.get("providers")?.as_table()?;
    for key in ["kimi-for-coding", "kimi-code", "kimi"] {
        let Some(entry) = providers.get(key).and_then(toml::Value::as_table) else {
            continue;
        };
        let token = entry
            .get("api_key")
            .or_else(|| entry.get("access_token"))
            .and_then(toml::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(token) = token {
            let base = entry.get("base_url").and_then(toml::Value::as_str);
            return Some(KimiCredentials {
                token: token.to_owned(),
                usage_url: usage_url_from_base(base),
            });
        }
    }
    None
}

// Reads Kimi CLI's own fixed local credential/config file directly.
#[allow(clippy::disallowed_methods)]
fn read_file_capped(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_AUTH_FILE_BYTES {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

fn read_channel_credentials() -> Option<KimiCredentials> {
    if let Ok(Some(provider)) = crate::config::channels::resolve_provider("kimi", None) {
        if let Some(key) = crate::config::provider_files::channel_field("kimi", &provider, "apiKey")
        {
            let base = crate::config::provider_files::channel_field("kimi", &provider, "baseUrl");
            return Some(KimiCredentials {
                token: key,
                usage_url: usage_url_from_base(base.as_deref()),
            });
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
            let is_kimi = base.as_deref().is_some_and(|url| {
                reqwest::Url::parse(url)
                    .ok()
                    .and_then(|u| u.host_str().map(str::to_owned))
                    .is_some_and(|h| ALLOWED_HOSTS.iter().any(|a| h.eq_ignore_ascii_case(a)))
            });
            if !is_kimi {
                continue;
            }
            if let Ok(Some(resolved)) = crate::config::channels::resolve_provider(engine, Some(&id))
            {
                if let Some(key) =
                    crate::config::provider_files::channel_field(engine, &resolved, "apiKey")
                {
                    return Some(KimiCredentials {
                        token: key,
                        usage_url: usage_url_from_base(base.as_deref()),
                    });
                }
            }
        }
    }
    None
}

fn read_credentials() -> Option<KimiCredentials> {
    if let Some(key) = non_empty_env("KIMI_API_KEY").or_else(|| non_empty_env("KIMI_CODE_API_KEY"))
    {
        return Some(KimiCredentials {
            token: key,
            usage_url: DEFAULT_USAGE_URL.into(),
        });
    }
    if let Some(creds) = read_channel_credentials() {
        return Some(creds);
    }
    let home = crate::config::support::home_dir();
    let mut dirs = Vec::new();
    if let Some(dir) = non_empty_env("KIMI_CODE_HOME") {
        dirs.push(crate::config::support::expand_user_path(&dir));
    }
    if let Some(dir) = non_empty_env("KIMI_HOME") {
        dirs.push(crate::config::support::expand_user_path(&dir));
    }
    dirs.push(home.join(".kimi-code"));
    dirs.push(home.join(".kimi"));
    for dir in dirs {
        for rel in [
            PathBuf::from("credentials").join("kimi-code.json"),
            PathBuf::from("credentials.json"),
            PathBuf::from("auth.json"),
        ] {
            if let Some(raw) = read_file_capped(&dir.join(rel)) {
                if let Some(creds) = parse_credentials_json(&raw) {
                    return Some(creds);
                }
            }
        }
        if let Some(raw) = read_file_capped(&dir.join("config.toml")) {
            if let Some(creds) = parse_config_toml(&raw) {
                return Some(creds);
            }
        }
    }
    None
}

fn number_value(value: Option<&Value>) -> Option<f64> {
    let raw = match value? {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    raw.is_finite().then_some(raw)
}

fn compute_used_percent(obj: &serde_json::Map<String, Value>) -> Option<f64> {
    if let Some(ratio) = number_value(obj.get("used_ratio").or_else(|| obj.get("usedRatio"))) {
        let pct = if ratio <= 1.0 && ratio >= 0.0 {
            ratio * 100.0
        } else {
            ratio
        };
        return Some(clamp_f64(pct));
    }
    if let Some(pct) = obj
        .get("usedPercent")
        .or_else(|| obj.get("used_percent"))
        .and_then(clamp_percent)
    {
        return Some(pct);
    }
    let limit = number_value(obj.get("limit"))?;
    if limit <= 0.0 {
        return None;
    }
    if let Some(used) = number_value(obj.get("used")) {
        return Some(clamp_f64((used / limit) * 100.0));
    }
    if let Some(remaining) = number_value(obj.get("remaining")) {
        return Some(clamp_f64(((limit - remaining) / limit) * 100.0));
    }
    None
}

fn window_seconds_from_meta(window: &serde_json::Map<String, Value>) -> Option<i64> {
    let duration = number_value(window.get("duration"))?;
    if duration <= 0.0 {
        return None;
    }
    let unit = window
        .get("timeUnit")
        .or_else(|| window.get("time_unit"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_ascii_uppercase();
    let mult = if unit.contains("SECOND") {
        1.0
    } else if unit.contains("MINUTE") {
        60.0
    } else if unit.contains("HOUR") {
        3600.0
    } else if unit.contains("DAY") {
        86_400.0
    } else {
        60.0
    };
    Some((duration * mult).round() as i64)
}

fn classify_window(seconds: Option<i64>) -> (&'static str, &'static str, &'static str, i64) {
    match seconds {
        Some(s) if s <= 6 * 3600 => ("five_hour", KIND_SESSION, "5-hour", SESSION_WINDOW_SECONDS),
        Some(s) if s <= 10 * 86_400 => ("weekly", KIND_WEEKLY, "Weekly", WEEKLY_WINDOW_SECONDS),
        Some(s) => (
            "monthly",
            KIND_OTHER,
            "Monthly",
            s.max(MONTHLY_WINDOW_SECONDS),
        ),
        None => ("weekly", KIND_WEEKLY, "Weekly", WEEKLY_WINDOW_SECONDS),
    }
}

fn reset_from(obj: &serde_json::Map<String, Value>) -> Option<i64> {
    ["resetTime", "reset_time", "resetsAt", "resets_at"]
        .iter()
        .find_map(|key| obj.get(*key).and_then(timestamp_ms))
        .filter(|ms| *ms > 0)
}

pub(super) fn parse_usages(body: &Value) -> Option<HttpLimits> {
    let obj = body.as_object()?;
    let plan = obj
        .get("user")
        .and_then(|u| u.get("membership"))
        .and_then(|m| m.get("level"))
        .and_then(Value::as_str)
        .map(|s| s.strip_prefix("LEVEL_").unwrap_or(s))
        .or_else(|| obj.get("plan").and_then(Value::as_str))
        .and_then(title_case);

    let mut windows: Vec<LimitWindow> = Vec::new();
    let mut push_unique = |win: LimitWindow| {
        if !windows.iter().any(|existing| existing.id == win.id) {
            windows.push(win);
        }
    };

    // Shape A: `limits` array + top-level `usage`.
    if let Some(limits) = obj.get("limits").and_then(Value::as_array) {
        for item in limits {
            let Some(item_obj) = item.as_object() else {
                continue;
            };
            let detail = item_obj
                .get("detail")
                .and_then(Value::as_object)
                .unwrap_or(item_obj);
            let Some(used_percent) = compute_used_percent(detail) else {
                continue;
            };
            let seconds = item_obj
                .get("window")
                .and_then(Value::as_object)
                .and_then(window_seconds_from_meta);
            let (id, kind, label, default_secs) = classify_window(seconds);
            push_unique(LimitWindow {
                id: id.into(),
                kind: kind.into(),
                label: Some(label.into()),
                used_percent,
                window_seconds: Some(seconds.unwrap_or(default_secs)),
                resets_at: reset_from(detail).or_else(|| reset_from(item_obj)),
                status: (used_percent >= 100.0).then(|| "rejected".into()),
            });
        }
    }

    if let Some(usage) = obj.get("usage").and_then(Value::as_object) {
        if let Some(used_percent) = compute_used_percent(usage) {
            let seconds = usage
                .get("window")
                .and_then(Value::as_object)
                .and_then(window_seconds_from_meta);
            let (id, kind, label, default_secs) = classify_window(seconds);
            push_unique(LimitWindow {
                id: id.into(),
                kind: kind.into(),
                label: Some(label.into()),
                used_percent,
                window_seconds: Some(seconds.unwrap_or(default_secs)),
                resets_at: reset_from(usage),
                status: (used_percent >= 100.0).then(|| "rejected".into()),
            });
        }
    }

    // Shape B: named horizon fields (`limit_5h`, `limit_7d`, `limit_month_total` / `fiveHour`, `weekly`, `monthly`).
    let named_specs: [(&[&str], &str, &str, &str, i64); 3] = [
        (
            &["limit_5h", "fiveHour", "five_hour"],
            "five_hour",
            KIND_SESSION,
            "5-hour",
            SESSION_WINDOW_SECONDS,
        ),
        (
            &["limit_7d", "weekly", "sevenDay", "seven_day"],
            "weekly",
            KIND_WEEKLY,
            "Weekly",
            WEEKLY_WINDOW_SECONDS,
        ),
        (
            &["limit_month_total", "limit_month_code", "monthly"],
            "monthly",
            KIND_OTHER,
            "Monthly",
            MONTHLY_WINDOW_SECONDS,
        ),
    ];
    for (keys, id, kind, label, secs) in named_specs {
        for key in keys {
            let Some(entry) = obj.get(*key).and_then(Value::as_object) else {
                continue;
            };
            let Some(used_percent) = compute_used_percent(entry) else {
                continue;
            };
            push_unique(LimitWindow {
                id: id.into(),
                kind: kind.into(),
                label: Some(label.into()),
                used_percent,
                window_seconds: Some(secs),
                resets_at: reset_from(entry),
                status: (used_percent >= 100.0).then(|| "rejected".into()),
            });
            break;
        }
    }

    windows.sort_by_key(|w| match w.id.as_str() {
        "five_hour" => 0,
        "weekly" => 1,
        _ => 2,
    });

    if windows.is_empty() {
        return None;
    }

    Some(HttpLimits {
        plan,
        windows,
        credits: None,
        using_overage: None,
        source: "Kimi Code API",
    })
}

pub async fn read_rate_limits() -> Result<HttpLimits, HttpProviderFailure> {
    let creds = tokio::task::spawn_blocking(read_credentials)
        .await
        .ok()
        .flatten();
    let Some(creds) = creds else {
        return Err(HttpProviderFailure::NoCredentials(Some(
            "Sign in with kimi login or set KIMI_API_KEY to see usage.".into(),
        )));
    };

    let mut headers = HeaderMap::new();
    let auth = HeaderValue::from_str(&format!("Bearer {}", creds.token))
        .map_err(|_| HttpProviderFailure::SignedOut(Some("Kimi credential is invalid.".into())))?;
    headers.insert(AUTHORIZATION, auth);
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    headers.insert(USER_AGENT, HeaderValue::from_static("kimi-cli/1.0"));

    let response = net::get_with_proxy_policy(&creds.usage_url, headers, API_TIMEOUT_SECS)
        .await
        .map_err(|err| match err {
            net::HttpFailure::Offline(detail) => HttpProviderFailure::Offline(detail),
            net::HttpFailure::Error(msg) => HttpProviderFailure::Error(msg),
        })?;
    let status = response.status().as_u16();
    if status == 401 || status == 403 {
        return Err(HttpProviderFailure::SignedOut(Some(
            "Kimi sign-in expired. Run kimi login to sign in again.".into(),
        )));
    }
    if status == 429 {
        return Err(HttpProviderFailure::Error(
            "Kimi usage is rate limited right now.".into(),
        ));
    }
    if !(200..300).contains(&status) {
        return Err(HttpProviderFailure::Error(format!(
            "Kimi usage request failed (HTTP {status})."
        )));
    }
    let body: Value = response
        .json()
        .await
        .map_err(|_| HttpProviderFailure::Error("Kimi returned unreadable usage data.".into()))?;
    parse_usages(&body)
        .ok_or_else(|| HttpProviderFailure::Error("Kimi returned unexpected usage data.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_kimi_limits_and_usage_response() {
        let body = json!({
            "user": { "email": "person@example.com", "membership": { "level": "LEVEL_ADVANCED" } },
            "usage": { "limit": "100", "used": "45", "remaining": "55", "resetTime": "2030-01-08T00:00:00Z" },
            "limits": [
                {
                    "window": { "duration": 300, "timeUnit": "TIME_UNIT_MINUTE" },
                    "detail": { "limit": "100", "used": "88", "remaining": "12", "resetTime": "2030-01-01T05:00:00Z" }
                }
            ]
        });
        let parsed = parse_usages(&body).expect("parses");
        assert_eq!(parsed.plan.as_deref(), Some("Advanced"));
        assert_eq!(parsed.windows.len(), 2);
        assert_eq!(parsed.windows[0].id, "five_hour");
        assert_eq!(parsed.windows[0].used_percent, 88.0);
        assert_eq!(parsed.windows[1].id, "weekly");
        assert_eq!(parsed.windows[1].used_percent, 45.0);
    }

    #[test]
    fn parses_kimi_ratio_horizons_and_validates_base_host() {
        let body = json!({
            "limit_5h": { "used_ratio": 0.25, "reset_time": "2030-01-01T05:00:00Z" },
            "limit_7d": { "used_ratio": 0.5, "reset_time": "2030-01-08T00:00:00Z" },
            "limit_month_total": { "used_ratio": 0.72, "reset_time": "2030-02-01T00:00:00Z" }
        });
        let parsed = parse_usages(&body).expect("parses");
        assert_eq!(parsed.windows.len(), 3);
        assert_eq!(parsed.windows[0].used_percent, 25.0);
        assert_eq!(parsed.windows[1].used_percent, 50.0);
        assert_eq!(parsed.windows[2].used_percent, 72.0);
        assert_eq!(
            usage_url_from_base(Some("https://evil.example/coding/v1")),
            DEFAULT_USAGE_URL
        );
        assert_eq!(
            usage_url_from_base(Some("https://api.kimi.ai/coding/")),
            "https://api.kimi.ai/coding/v1/usages"
        );
    }
}
