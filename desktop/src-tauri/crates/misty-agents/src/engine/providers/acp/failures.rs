//! Why a turn failed, read from an agent's error or from its words alone.

use std::sync::LazyLock;

use misty_core::clock::now_ms;
use regex::Regex;

use crate::engine::output::{Failure, FailureClass};

use super::rpc::RpcError;

const BILLING: [&str; 13] = [
    "insufficient balance",
    "insufficient quota",
    "insufficient_quota",
    "insufficient credits",
    "insufficient account funds",
    "credit limit exceeded",
    "payment required",
    "account invoice is overdue",
    "billing_error",
    "billing_not_configured",
    "usage_not_included",
    "add or update your payment method",
    "does not yet include access to",
];
const LIMITS: [&str; 6] = [
    "rate limit",
    "rate_limit",
    "quota",
    "usage limit",
    "too many requests",
    "resource_exhausted",
];
const SIGN_IN: [&str; 6] = [
    "auth",
    "sign in",
    "signed in",
    "login",
    "api key",
    "api_key",
];

/// A wait that is longer than this was read wrong.
const LONGEST_WAIT_MS: f64 = 60.0 * 86_400_000.0;

static WAIT_LEAD: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:resets? (?:in|after)|(?:retry|try again) in|retry-after-ms=)\s*~?\s*")
        .ok()
});
static WAIT_PART: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(\d{1,9}(?:\.\d{1,12})?)\s*(milliseconds?|ms|days?|d|hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s)",
    )
    .ok()
});

fn unit_ms(unit: &str) -> f64 {
    let unit = unit.to_ascii_lowercase();
    match unit.as_str() {
        "ms" => 1.0,
        "m" => 60_000.0,
        _ if unit.starts_with("milli") => 1.0,
        _ if unit.starts_with("mi") => 60_000.0,
        _ if unit.starts_with('d') => 86_400_000.0,
        _ if unit.starts_with('h') => 3_600_000.0,
        _ => 1_000.0,
    }
}

/// How long to wait, as "2h30m0s" or "3 hours, and 5 minutes" at the start of `text`.
fn wait_at(text: &str) -> Option<f64> {
    let part = WAIT_PART.as_ref()?;
    let (mut rest, mut total) = (text, 0.0);
    while let Some(found) = part.captures(rest) {
        let after = &rest[found[0].len()..];
        if after.starts_with(|c: char| c.is_ascii_alphabetic()) {
            break;
        }
        total += found[1].parse::<f64>().ok()? * unit_ms(&found[2]);
        let after = after.trim_start();
        let after = after.strip_prefix(',').unwrap_or(after).trim_start();
        rest = after.strip_prefix("and ").unwrap_or(after).trim_start();
    }
    (total > 0.0 && total < LONGEST_WAIT_MS).then_some(total)
}

/// When a limit is over, if the words say how long that takes.
pub fn reset_at(words: &str) -> Option<i64> {
    let wait = WAIT_LEAD.as_ref()?.find_iter(words).find_map(|lead| {
        let rest = &words[lead.end()..];
        if lead.as_str().to_ascii_lowercase().contains("after-ms") {
            let digits = rest.find(|c: char| !c.is_ascii_digit());
            let wait: f64 = rest[..digits.unwrap_or(rest.len())].parse().ok()?;
            return (wait > 0.0 && wait < LONGEST_WAIT_MS).then_some(wait);
        }
        wait_at(rest)
    })?;
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a positive wait of at most two months"
    )]
    Some(now_ms().saturating_add(wait.ceil() as i64))
}

pub fn limit(words: &str) -> Failure {
    Failure::usage_limit(words, reset_at(words))
}

/// What kind of failure these words of an agent tell about.
pub fn from_words(words: &str) -> Failure {
    let lower = words.to_ascii_lowercase();
    let tells = |markers: &[&str]| markers.iter().any(|marker| lower.contains(marker));
    if tells(&BILLING) {
        Failure::new(FailureClass::ProviderError, words)
    } else if tells(&LIMITS) {
        limit(words)
    } else if tells(&SIGN_IN) {
        Failure::new(FailureClass::SignInNeeded, words)
    } else {
        Failure::new(FailureClass::ProviderError, words)
    }
}

pub fn of(error: &RpcError) -> Failure {
    let data = &error.data;
    let named = matches!(
        data["errorName"].as_str(),
        Some("provider.quota" | "provider.rate-limit")
    );
    let failure = if data["status"] == 402 {
        Failure::new(FailureClass::ProviderError, &error.message)
    } else {
        let told = from_words(&error.message);
        let bill = BILLING
            .iter()
            .any(|words| error.message.to_ascii_lowercase().contains(words));
        if named && !bill {
            let reset = data["resetsAt"].as_i64().or_else(|| {
                data["retryAfterMs"]
                    .as_i64()
                    .map(|wait| now_ms().saturating_add(wait))
            });
            Failure::usage_limit(&error.message, reset.or(told.reset_at_ms))
        } else {
            told
        }
    };
    failure.with_code(error.code.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wait_is_read_however_it_is_written() {
        assert_eq!(wait_at("2h30m0s."), Some(9_000_000.0));
        assert_eq!(wait_at("3 hours, and 5 minutes"), Some(11_100_000.0));
        assert_eq!(wait_at("500ms"), Some(500.0));
        assert_eq!(wait_at("2 months"), None);
        assert!(reset_at("Quota reached. Resets in 4m42s.").is_some());
        assert!(reset_at("429 slow down retry-after-ms=1500").is_some());
        assert_eq!(reset_at("Quota reached."), None);
    }

    #[test]
    fn an_unpaid_bill_is_no_limit() {
        let class = |words| from_words(words).class;
        assert_eq!(class("429 insufficient_quota"), FailureClass::ProviderError);
        assert_eq!(class("Too many requests"), FailureClass::UsageLimit);
        assert_eq!(class("No API key found"), FailureClass::SignInNeeded);
    }
}
