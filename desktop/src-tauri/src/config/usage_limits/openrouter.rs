use std::path::{Path, PathBuf};

use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION};
use serde_json::Value;

use super::{
    clamp_f64, net, title_case, Credits, HttpLimits, HttpProviderFailure, LimitWindow, KIND_OTHER,
    KIND_WEEKLY, WEEKLY_WINDOW_SECONDS,
};
use misty_core::run_env::non_empty_env;

const KEY_INFO_URL: &str = "https://openrouter.ai/api/v1/key";
const CREDITS_URL: &str = "https://openrouter.ai/api/v1/credits";
const MAX_AUTH_FILE_BYTES: u64 = 256 * 1024;
const API_TIMEOUT_SECS: u64 = 10;
const CREDITS_TIMEOUT_SECS: u64 = 8;

fn read_channel_api_key() -> Option<String> {
    let config = crate::config::channels::read_config().ok()?;
    for engine in crate::config::channels::ENGINES {
        let Some(section) = config.section(engine) else {
            continue;
        };
        for id in section.ordered_ids() {
            let Some(raw) = section.providers.get(&id) else {
                continue;
            };
            let base = crate::config::provider_files::channel_field(engine, raw, "baseUrl");
            let is_openrouter = engine == "openrouter"
                || base.as_deref().is_some_and(|url| {
                    reqwest::Url::parse(url)
                        .ok()
                        .and_then(|u| u.host_str().map(str::to_owned))
                        .is_some_and(|host| {
                            host.eq_ignore_ascii_case("openrouter.ai")
                                || host.to_ascii_lowercase().ends_with(".openrouter.ai")
                        })
                });
            if !is_openrouter {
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

fn extract_key_from_json(raw: &str) -> Option<String> {
    let trimmed = raw.trim_start_matches('\u{feff}');
    let value: Value = serde_json::from_str(trimmed).ok()?;
    let obj = value.as_object()?;
    if let Some(section) = obj.get("openrouter").and_then(Value::as_object) {
        for key in ["key", "apiKey", "api_key", "token", "access"] {
            if let Some(tok) = section
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(tok.to_owned());
            }
        }
    }
    for key in ["OPENROUTER_API_KEY", "apiKey", "api_key", "key"] {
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

// Reads local OpenRouter/CLI auth config files directly.
#[allow(clippy::disallowed_methods)]
fn read_auth_file(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_AUTH_FILE_BYTES {
        return None;
    }
    let raw = std::fs::read_to_string(path).ok()?;
    extract_key_from_json(&raw)
}

fn read_api_key() -> Option<String> {
    if let Some(key) = non_empty_env("OPENROUTER_API_KEY") {
        return Some(key);
    }
    if let Some(key) = read_channel_api_key() {
        return Some(key);
    }
    let home = crate::config::support::home_dir();
    let mut candidates = vec![
        home.join(".config").join("openrouter").join("config.json"),
        home.join(".local")
            .join("share")
            .join("opencode")
            .join("auth.json"),
        home.join(".config").join("opencode").join("auth.json"),
    ];
    if let Some(xdg) = non_empty_env("XDG_CONFIG_HOME") {
        candidates.push(PathBuf::from(xdg).join("openrouter").join("config.json"));
    }
    for path in candidates {
        if let Some(key) = read_auth_file(&path) {
            return Some(key);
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

pub(super) fn parse_key_and_credits(
    key_body: &Value,
    credits_body: Option<&Value>,
) -> Option<HttpLimits> {
    let key_data = key_body
        .get("data")
        .and_then(Value::as_object)
        .or_else(|| key_body.as_object())?;

    let limit = number_value(key_data.get("limit")).filter(|v| *v > 0.0);
    let limit_remaining = number_value(key_data.get("limit_remaining"));
    let usage = number_value(key_data.get("usage"));
    let limit_reset = key_data.get("limit_reset").and_then(Value::as_str);
    let is_free = key_data.get("is_free_tier").and_then(Value::as_bool);

    let credits_data = credits_body.and_then(|body| {
        body.get("data")
            .and_then(Value::as_object)
            .or_else(|| body.as_object())
    });
    let total_credits =
        credits_data.and_then(|c| number_value(c.get("total_credits")).filter(|v| *v > 0.0));
    let total_usage = credits_data.and_then(|c| number_value(c.get("total_usage")));

    let mut windows = Vec::new();
    if let Some(lim) = limit {
        let used = match limit_remaining {
            Some(rem) => (lim - rem).max(0.0),
            None => usage.unwrap_or(0.0).max(0.0),
        };
        let used_percent = clamp_f64((used / lim) * 100.0);
        let (kind, window_seconds, label) =
            match limit_reset.map(str::to_ascii_lowercase).as_deref() {
                Some("daily") => (KIND_OTHER, Some(86_400), "Daily limit"),
                Some("weekly") => (KIND_WEEKLY, Some(WEEKLY_WINDOW_SECONDS), "Weekly limit"),
                Some("monthly") => (KIND_OTHER, Some(30 * 86_400), "Monthly limit"),
                _ => (KIND_OTHER, None, "Key limit"),
            };
        windows.push(LimitWindow {
            id: "key_limit".into(),
            kind: kind.into(),
            label: Some(label.into()),
            used_percent,
            window_seconds,
            resets_at: None,
            status: (limit_remaining.is_some_and(|r| r <= 0.0) || used_percent >= 100.0)
                .then(|| "rejected".into()),
        });
    }

    if let (Some(total), Some(spent)) = (total_credits, total_usage) {
        let used_percent = clamp_f64((spent.max(0.0) / total) * 100.0);
        windows.push(LimitWindow {
            id: "credits".into(),
            kind: KIND_OTHER.into(),
            label: Some("Credits".into()),
            used_percent,
            window_seconds: None,
            resets_at: None,
            status: (total - spent <= 0.0 || used_percent >= 100.0).then(|| "rejected".into()),
        });
    }

    let balance = match (total_credits, total_usage) {
        (Some(total), Some(spent)) => Some(format!("${:.2} left", (total - spent).max(0.0))),
        _ => match (limit_remaining, usage) {
            (Some(rem), _) => Some(format!("${:.2} left", rem.max(0.0))),
            (None, Some(spent)) => Some(format!("${:.2} spent", spent.max(0.0))),
            _ => None,
        },
    };

    if windows.is_empty() && balance.is_none() && is_free.is_none() {
        return None;
    }

    let plan = if is_free == Some(true) {
        title_case("free")
    } else {
        None
    };

    Some(HttpLimits {
        plan,
        windows,
        credits: balance.map(|bal| Credits {
            has_credits: true,
            unlimited: false,
            balance: Some(bal),
        }),
        using_overage: None,
        source: "OpenRouter API",
    })
}

pub async fn read_rate_limits() -> Result<HttpLimits, HttpProviderFailure> {
    let key = tokio::task::spawn_blocking(read_api_key)
        .await
        .ok()
        .flatten();
    let Some(key) = key else {
        return Err(HttpProviderFailure::NoCredentials(Some(
            "Set OPENROUTER_API_KEY or configure an OpenRouter channel to see usage.".into(),
        )));
    };

    let mut headers = HeaderMap::new();
    let auth = HeaderValue::from_str(&format!("Bearer {key}")).map_err(|_| {
        HttpProviderFailure::SignedOut(Some("OpenRouter API key is invalid.".into()))
    })?;
    headers.insert(AUTHORIZATION, auth);
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));

    let key_resp = net::get_with_proxy_policy(KEY_INFO_URL, headers.clone(), API_TIMEOUT_SECS)
        .await
        .map_err(|err| match err {
            net::HttpFailure::Offline(detail) => HttpProviderFailure::Offline(detail),
            net::HttpFailure::Error(msg) => HttpProviderFailure::Error(msg),
        })?;
    let status = key_resp.status().as_u16();
    if status == 401 || status == 403 {
        return Err(HttpProviderFailure::SignedOut(Some(
            "OpenRouter API key was rejected. Check your key.".into(),
        )));
    }
    if status == 429 {
        return Err(HttpProviderFailure::Error(
            "OpenRouter usage is rate limited right now.".into(),
        ));
    }
    if !(200..300).contains(&status) {
        return Err(HttpProviderFailure::Error(format!(
            "OpenRouter usage request failed (HTTP {status})."
        )));
    }
    let key_body: Value = key_resp.json().await.map_err(|_| {
        HttpProviderFailure::Error("OpenRouter returned unreadable key data.".into())
    })?;

    // Standard keys return 403 on `/credits`; ignore gracefully when unavailable.
    let credits_body =
        match net::get_with_proxy_policy(CREDITS_URL, headers, CREDITS_TIMEOUT_SECS).await {
            Ok(resp) if resp.status().is_success() => resp.json::<Value>().await.ok(),
            _ => None,
        };

    parse_key_and_credits(&key_body, credits_body.as_ref()).ok_or_else(|| {
        HttpProviderFailure::Error("OpenRouter returned unexpected usage data.".into())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_openrouter_key_limit_and_account_credits() {
        let key = json!({
            "data": {
                "label": "sk-or-v1-...",
                "limit": 10.0,
                "limit_remaining": 1.2,
                "limit_reset": "monthly",
                "usage": 8.8,
                "is_free_tier": false
            }
        });
        let credits = json!({
            "data": {
                "total_credits": 25.0,
                "total_usage": 12.5
            }
        });
        let parsed = parse_key_and_credits(&key, Some(&credits)).expect("parses");
        assert_eq!(parsed.windows.len(), 2);
        assert_eq!(parsed.windows[0].label.as_deref(), Some("Monthly limit"));
        assert!((parsed.windows[0].used_percent - 88.0).abs() < 1e-6);
        assert_eq!(parsed.windows[1].label.as_deref(), Some("Credits"));
        assert_eq!(parsed.windows[1].used_percent, 50.0);
        assert_eq!(
            parsed.credits.as_ref().and_then(|c| c.balance.as_deref()),
            Some("$12.50 left")
        );
    }

    #[test]
    fn parses_openrouter_unlimited_key_without_credits_endpoint() {
        let key = json!({
            "data": {
                "limit": null,
                "limit_remaining": null,
                "usage": 3.45,
                "is_free_tier": true
            }
        });
        let parsed = parse_key_and_credits(&key, None).expect("parses");
        assert!(parsed.windows.is_empty());
        assert_eq!(parsed.plan.as_deref(), Some("Free"));
        assert_eq!(
            parsed.credits.as_ref().and_then(|c| c.balance.as_deref()),
            Some("$3.45 spent")
        );
    }
}
