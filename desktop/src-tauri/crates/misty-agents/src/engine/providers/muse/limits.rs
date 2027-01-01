//! Muse's usage limits, and what kind of failure its words tell about.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::engine::output::{Failure, FailureClass};
use crate::engine::providers::acp::failures::{from_words, reset_at};
use crate::engine::usage::{LimitWindow, KIND_SESSION, KIND_WEEKLY};

const WEEK_SECONDS: i64 = 7 * 24 * 60 * 60;
const FULL: f64 = 100.0;

static TOO_MANY: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\b429\b").ok());
static NAMED_RESET: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\bresets at (\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:\d{2}))",
    )
    .ok()
});

/// The windows of `usage/changed`. Times come in milliseconds and leave in seconds.
pub fn windows(params: &Value) -> Vec<LimitWindow> {
    let window = |key: &str, kind: &str, seconds: Option<i64>| -> Option<LimitWindow> {
        let told = params.get(key)?;
        Some(LimitWindow {
            id: format!("muse/{kind}"),
            kind: kind.to_owned(),
            label: None,
            used_percent: told["usedPercent"].as_f64()?.clamp(0.0, FULL),
            window_seconds: seconds.or_else(|| {
                told["windowDurationMins"]
                    .as_i64()
                    .map(|minutes| minutes.saturating_mul(60))
            }),
            resets_at: told["resetsAtMs"].as_i64().map(|ms| ms / 1000),
            status: None,
        })
    };
    [
        window("window", KIND_SESSION, None),
        window("weekly", KIND_WEEKLY, Some(WEEK_SECONDS)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn named_reset(words: &str) -> Option<i64> {
    let found = NAMED_RESET.as_ref()?.captures(words)?;
    chrono::DateTime::parse_from_rfc3339(&found[1])
        .ok()
        .map(|time| time.timestamp_millis())
}

fn is_limit(words: &str) -> bool {
    let lower = words.to_ascii_lowercase();
    TOO_MANY
        .as_ref()
        .is_some_and(|pattern| pattern.is_match(words))
        && (lower.contains("quota") || lower.contains("usage limit"))
}

/// Why a turn failed. A limit is over only once every full window is, so the latest time counts.
pub fn failure_of(
    error: &Value,
    reason: Option<&str>,
    limits: &[LimitWindow],
    now: i64,
) -> Failure {
    let words = error["message"]
        .as_str()
        .or(reason)
        .map(str::trim)
        .filter(|words| !words.is_empty())
        .unwrap_or("Muse ended the turn with an error.");
    let kind = error["kind"].as_str().filter(|kind| !kind.is_empty());
    let mut failure = if error["quota"].is_object() || is_limit(words) {
        let reset = limits
            .iter()
            .filter(|window| window.used_percent >= FULL)
            .filter_map(|window| window.resets_at.map(|seconds| seconds.saturating_mul(1000)))
            .chain(error["quota"]["resetsAtMs"].as_i64())
            .chain(named_reset(words))
            .filter(|at| *at > now)
            .max()
            .or_else(|| reset_at(words));
        Failure::usage_limit(words, reset)
    } else {
        let told = from_words(&format!("{} {words}", kind.unwrap_or("")));
        // Too many requests at once isn't a used up plan, and Muse says which of the two it is.
        let class = match told.class {
            FailureClass::SignInNeeded => FailureClass::SignInNeeded,
            _ => FailureClass::ProviderError,
        };
        Failure {
            retryable: error["retryable"].as_bool(),
            ..Failure::new(class, words)
        }
    };
    failure.code = kind.map(str::to_owned);
    failure
}
