use std::path::{Path, PathBuf};

use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION};
use serde_json::Value;

use super::{
    clamp_f64, net, timestamp_ms, Credits, HttpLimits, HttpProviderFailure, LimitWindow, KIND_OTHER,
};
use misty_core::run_env::non_empty_env;

const BILLING_USAGE_URL: &str = "https://huggingface.co/api/settings/billing/usage-v2";
const NANO_USD_DIVISOR: f64 = 1_000_000_000.0;
const MONTHLY_WINDOW_SECONDS: i64 = 30 * 86_400;
const MAX_TOKEN_FILE_BYTES: u64 = 64 * 1024;
const API_TIMEOUT_SECS: u64 = 10;

// Reads Hugging Face CLI's own fixed local token file directly.
#[allow(clippy::disallowed_methods)]
fn read_plain_token_file(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_TOKEN_FILE_BYTES {
        return None;
    }
    let raw = std::fs::read_to_string(path).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('{') {
        if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(trimmed) {
            for val in map.values() {
                if let Some(tok) = val.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                    return Some(tok.to_owned());
                }
            }
        }
        return None;
    }
    // `stored_tokens` may use `name:token` lines; take the first valid token.
    let first_line = trimmed.lines().next()?.trim();
    let token = match first_line.split_once(':') {
        Some((_, right)) if !right.trim().is_empty() => right.trim(),
        _ => first_line,
    };
    (!token.is_empty()).then(|| token.to_owned())
}

fn read_channel_token() -> Option<String> {
    let provider = crate::config::channels::resolve_provider("huggingface", None).ok()??;
    crate::config::provider_files::channel_field("huggingface", &provider, "apiKey").or_else(|| {
        provider
            .pointer("/env/HF_TOKEN")
            .or_else(|| provider.pointer("/settingsConfig/env/HF_TOKEN"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    })
}

fn read_token() -> Option<String> {
    for key in ["HF_TOKEN", "HUGGING_FACE_HUB_TOKEN", "HUGGINGFACE_API_KEY"] {
        if let Some(tok) = non_empty_env(key) {
            return Some(tok);
        }
    }
    if let Some(tok) = read_channel_token() {
        return Some(tok);
    }
    let mut candidates = Vec::new();
    if let Some(explicit) = non_empty_env("HF_TOKEN_PATH") {
        candidates.push(crate::config::support::expand_user_path(&explicit));
    }
    if let Some(hf_home) = non_empty_env("HF_HOME") {
        let base = crate::config::support::expand_user_path(&hf_home);
        candidates.push(base.join("token"));
        candidates.push(base.join("stored_tokens"));
    }
    if let Some(cache) = non_empty_env("XDG_CACHE_HOME") {
        let base = PathBuf::from(cache).join("huggingface");
        candidates.push(base.join("token"));
        candidates.push(base.join("stored_tokens"));
    }
    let home = crate::config::support::home_dir();
    candidates.push(home.join(".cache").join("huggingface").join("token"));
    candidates.push(
        home.join(".cache")
            .join("huggingface")
            .join("stored_tokens"),
    );
    candidates.push(home.join(".huggingface").join("token"));

    for path in candidates {
        if let Some(tok) = read_plain_token_file(&path) {
            return Some(tok);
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

fn usd_from(
    obj: &serde_json::Map<String, Value>,
    nano_keys: &[&str],
    usd_keys: &[&str],
) -> Option<f64> {
    for key in nano_keys {
        if let Some(nano) = number_value(obj.get(*key)) {
            return Some(nano / NANO_USD_DIVISOR);
        }
    }
    for key in usd_keys {
        if let Some(usd) = number_value(obj.get(*key)) {
            return Some(usd);
        }
    }
    None
}

pub(super) fn parse_usage(body: &Value) -> Option<HttpLimits> {
    let obj = body.as_object()?;
    let used_usd = usd_from(
        obj,
        &[
            "usedNanoUsd",
            "used_nano_usd",
            "usageNanoUsd",
            "usage_nano_usd",
        ],
        &["usedUsd", "used_usd", "usage"],
    )?;
    let included_usd = usd_from(
        obj,
        &[
            "includedNanoUsd",
            "included_nano_usd",
            "includedCreditsNanoUsd",
            "included_credits_nano_usd",
        ],
        &["includedUsd", "included_usd"],
    )
    .filter(|v| *v > 0.0);
    let limit_usd = usd_from(
        obj,
        &[
            "limitNanoUsd",
            "limit_nano_usd",
            "spendingLimitNanoUsd",
            "spending_limit_nano_usd",
            "maxNanoUsd",
        ],
        &["limitUsd", "limit_usd", "spendingLimitUsd"],
    )
    .filter(|v| *v > 0.0);

    let period_end = ["periodEnd", "period_end", "billingPeriodEnd"]
        .iter()
        .find_map(|key| obj.get(*key).and_then(timestamp_ms))
        .filter(|ms| *ms > 0);

    let mut windows = Vec::new();
    if let Some(included) = included_usd {
        let used_percent = clamp_f64((used_usd.max(0.0) / included) * 100.0);
        windows.push(LimitWindow {
            id: "included".into(),
            kind: KIND_OTHER.into(),
            label: Some("Included credit".into()),
            used_percent,
            window_seconds: Some(MONTHLY_WINDOW_SECONDS),
            resets_at: period_end,
            status: (used_usd >= included && limit_usd.is_none()).then(|| "rejected".into()),
        });
    }
    if let Some(limit) = limit_usd {
        let used_percent = clamp_f64((used_usd.max(0.0) / limit) * 100.0);
        windows.push(LimitWindow {
            id: "spend_limit".into(),
            kind: KIND_OTHER.into(),
            label: Some("Spend limit".into()),
            used_percent,
            window_seconds: Some(MONTHLY_WINDOW_SECONDS),
            resets_at: period_end,
            status: (used_usd >= limit).then(|| "rejected".into()),
        });
    }

    let balance = match included_usd {
        Some(included) if used_usd <= included => {
            Some(format!("${:.2} / ${:.2}", used_usd.max(0.0), included))
        }
        _ => Some(format!("${:.2} spent", used_usd.max(0.0))),
    };

    let using_overage = included_usd
        .is_some_and(|inc| used_usd > inc)
        .then_some(true);

    Some(HttpLimits {
        plan: None,
        windows,
        credits: Some(Credits {
            has_credits: true,
            unlimited: false,
            balance,
        }),
        using_overage,
        source: "Hugging Face billing",
    })
}

pub async fn read_rate_limits() -> Result<HttpLimits, HttpProviderFailure> {
    let token = tokio::task::spawn_blocking(read_token).await.ok().flatten();
    let Some(token) = token else {
        return Err(HttpProviderFailure::NoCredentials(Some(
            "Run hf auth login or set HF_TOKEN to see usage.".into(),
        )));
    };

    let mut headers = HeaderMap::new();
    let auth = HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| {
        HttpProviderFailure::SignedOut(Some("Hugging Face token is invalid.".into()))
    })?;
    headers.insert(AUTHORIZATION, auth);
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));

    let response = net::get_with_proxy_policy(BILLING_USAGE_URL, headers, API_TIMEOUT_SECS)
        .await
        .map_err(|err| match err {
            net::HttpFailure::Offline(detail) => HttpProviderFailure::Offline(detail),
            net::HttpFailure::Error(msg) => HttpProviderFailure::Error(msg),
        })?;
    let status = response.status().as_u16();
    if status == 401 || status == 403 {
        return Err(HttpProviderFailure::SignedOut(Some(
            "Hugging Face token was rejected. Check your token permissions.".into(),
        )));
    }
    if status == 429 {
        return Err(HttpProviderFailure::Error(
            "Hugging Face usage is rate limited right now.".into(),
        ));
    }
    if !(200..300).contains(&status) {
        return Err(HttpProviderFailure::Error(format!(
            "Hugging Face usage request failed (HTTP {status})."
        )));
    }
    let body: Value = response.json().await.map_err(|_| {
        HttpProviderFailure::Error("Hugging Face returned unreadable billing data.".into())
    })?;
    parse_usage(&body).ok_or_else(|| {
        HttpProviderFailure::Error("Hugging Face returned unexpected billing data.".into())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_huggingface_nano_usd_included_and_limit() {
        let body = json!({
            "usedNanoUsd": 1_500_000_000i64,
            "includedNanoUsd": 2_000_000_000i64,
            "limitNanoUsd": 10_000_000_000i64,
            "periodEnd": "2030-02-01T00:00:00Z"
        });
        let parsed = parse_usage(&body).expect("parses");
        assert_eq!(parsed.windows.len(), 2);
        assert_eq!(parsed.windows[0].id, "included");
        assert_eq!(parsed.windows[0].used_percent, 75.0);
        assert_eq!(parsed.windows[1].id, "spend_limit");
        assert_eq!(parsed.windows[1].used_percent, 15.0);
        assert_eq!(
            parsed.credits.as_ref().and_then(|c| c.balance.as_deref()),
            Some("$1.50 / $2.00")
        );
        assert_eq!(parsed.using_overage, None);
    }

    #[test]
    fn marks_overage_when_spend_exceeds_included_credit() {
        let body = json!({
            "usedNanoUsd": 2_400_000_000i64,
            "includedNanoUsd": 2_000_000_000i64
        });
        let parsed = parse_usage(&body).expect("parses");
        assert_eq!(parsed.windows[0].used_percent, 100.0);
        assert_eq!(parsed.windows[0].status.as_deref(), Some("rejected"));
        assert_eq!(parsed.using_overage, Some(true));
        assert_eq!(
            parsed.credits.as_ref().and_then(|c| c.balance.as_deref()),
            Some("$2.40 spent")
        );
    }
}
