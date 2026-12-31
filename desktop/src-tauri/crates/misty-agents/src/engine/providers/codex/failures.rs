//! What Codex's errors mean, and which limit was reached.

use serde_json::Value;

use crate::engine::output::{Failure, FailureClass};

use super::protocol as wire;

pub(super) const OVERLOADED: &str = "serverOverloaded";
pub(super) const MOST_OVERLOAD_TRIES: u32 = 5;
const RATE_LIMITED: &str =
    "The provider is limiting how often Codex may ask. Try again in a moment.";

pub(super) fn overload_wait_ms(attempt: u32) -> i64 {
    2_000_i64
        .saturating_mul(1 << attempt.saturating_sub(1).min(10))
        .min(30_000)
}

/// Codex's name for the error, and the HTTP status behind it.
fn code_of(error: &wire::TurnError) -> (Option<String>, Option<i64>) {
    let info = error
        .codex_error_info
        .as_ref()
        .and_then(|info| serde_json::to_value(info).ok());
    match info {
        Some(Value::String(code)) => (Some(code), None),
        Some(Value::Object(fields)) => match fields.into_iter().next() {
            Some((code, detail)) => {
                let status = detail["httpStatusCode"].as_i64();
                (Some(code), status)
            }
            None => (None, None),
        },
        _ => (None, None),
    }
}

fn words(error: &wire::TurnError) -> &str {
    error
        .additional_details
        .as_deref()
        .map(str::trim)
        .filter(|details| !details.is_empty())
        .or_else(|| Some(error.message.trim()).filter(|message| !message.is_empty()))
        .unwrap_or("Codex reported a failed turn.")
}

pub(super) fn failure_of(
    error: &wire::TurnError,
    limits: Option<&wire::RateLimitSnapshot>,
) -> Failure {
    let (code, status) = code_of(error);
    let message = words(error);
    let limit = || Failure::usage_limit(message, reset_of(limits));
    let failure = match code.as_deref() {
        Some("usageLimitExceeded" | "rateLimitExceeded") => limit(),
        Some("unauthorized") => Failure::new(FailureClass::SignInNeeded, message),
        Some("responseTooManyFailedAttempts") if status == Some(429) => limit(),
        _ if status == Some(429) => {
            if limits.is_some_and(is_full)
                || message
                    .to_ascii_lowercase()
                    .contains("hit your usage limit")
            {
                limit()
            } else {
                Failure {
                    retryable: Some(true),
                    ..Failure::new(FailureClass::ProviderError, RATE_LIMITED)
                }
            }
        }
        Some(
            "responseStreamDisconnected"
            | "responseStreamConnectionFailed"
            | "httpConnectionFailed",
        ) if status.is_none() => Failure::new(FailureClass::TransportError, message),
        _ => Failure::new(FailureClass::ProviderError, message),
    };
    match code {
        Some(code) => failure.with_code(code),
        None => failure,
    }
}

/// The error told while the turn ran often says more than the one it ends with.
pub(super) fn fuller(told: Option<Failure>, ended: Option<Failure>) -> Option<Failure> {
    match (told, ended) {
        (Some(told), Some(ended)) => {
            let vague = ended.code.is_none()
                || ended.code.as_deref() == Some("other")
                || ended.code == told.code;
            Some(if vague { told } else { ended })
        }
        (told, ended) => ended.or(told),
    }
}

/// "Reconnecting... 2/5"
pub(super) fn retry_count(message: &str) -> Option<(u32, u32)> {
    message.match_indices('/').find_map(|(at, _)| {
        let before = message[..at].trim_end();
        let digits = before.len() - before.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let after = message[at + 1..].trim_start();
        let end = after
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(after.len());
        Some((
            before[before.len() - digits..].parse().ok()?,
            after[..end].parse().ok()?,
        ))
    })
}

fn full_resets(snapshot: &wire::RateLimitSnapshot) -> Vec<Option<i64>> {
    let mut full: Vec<Option<i64>> = [snapshot.primary.as_ref(), snapshot.secondary.as_ref()]
        .into_iter()
        .flatten()
        .filter(|window| window.used_percent >= 100)
        .map(|window| window.resets_at)
        .collect();
    if let Some(own) = snapshot
        .individual_limit
        .as_ref()
        .filter(|own| own.remaining_percent <= 0)
    {
        full.push(Some(own.resets_at).filter(|at| *at > 0));
    }
    full
}

fn is_full(snapshot: &wire::RateLimitSnapshot) -> bool {
    !full_resets(snapshot).is_empty()
}

/// When every full limit is open again. None when Codex didn't say for one of them.
pub(super) fn reset_of(snapshot: Option<&wire::RateLimitSnapshot>) -> Option<i64> {
    let full = full_resets(snapshot?);
    let known: Option<Vec<i64>> = full.into_iter().collect();
    known?.into_iter().max().map(|seconds| seconds * 1000)
}

/// Codex sends only what changed. Limits of another model are not the chat's own.
pub(super) fn merge_limits(
    kept: &mut Option<wire::RateLimitSnapshot>,
    update: &wire::RateLimitSnapshot,
) -> bool {
    if update.limit_id.as_deref().is_some_and(|id| id != "codex") {
        return false;
    }
    let update = update.clone();
    let Some(old) = kept.take() else {
        *kept = Some(update);
        return true;
    };
    *kept = Some(wire::RateLimitSnapshot {
        credits: update.credits.or(old.credits),
        individual_limit: update.individual_limit.or(old.individual_limit),
        limit_id: update.limit_id.or(old.limit_id),
        limit_name: update.limit_name.or(old.limit_name),
        normal_model_slug: update.normal_model_slug.or(old.normal_model_slug),
        plan_type: update.plan_type.or(old.plan_type),
        primary: update.primary.or(old.primary),
        rate_limit_reached_type: update
            .rate_limit_reached_type
            .or(old.rate_limit_reached_type),
        secondary: update.secondary.or(old.secondary),
        spend_control_reached: update.spend_control_reached.or(old.spend_control_reached),
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn error(info: Value) -> wire::TurnError {
        serde_json::from_value(json!({ "message": "It failed", "codexErrorInfo": info })).unwrap()
    }

    fn full(resets: [Option<i64>; 2]) -> wire::RateLimitSnapshot {
        let window = |resets_at| wire::RateLimitWindow {
            resets_at,
            used_percent: 100,
            window_duration_mins: None,
        };
        wire::RateLimitSnapshot {
            primary: Some(window(resets[0])),
            secondary: Some(window(resets[1])),
            ..Default::default()
        }
    }

    #[test]
    fn errors_are_told_apart_by_code_and_status() {
        let class = |info, limits| failure_of(&error(info), limits).class;
        let limits = full([Some(5), Some(9)]);
        assert_eq!(
            class(json!("rateLimitExceeded"), None),
            FailureClass::UsageLimit
        );
        assert_eq!(
            class(
                json!({ "responseTooManyFailedAttempts": { "httpStatusCode": 429 } }),
                None
            ),
            FailureClass::UsageLimit
        );
        let limited = json!({ "httpConnectionFailed": { "httpStatusCode": 429 } });
        assert_eq!(class(limited.clone(), None), FailureClass::ProviderError);
        assert_eq!(class(limited, Some(&limits)), FailureClass::UsageLimit);
        assert_eq!(
            class(json!({ "responseStreamDisconnected": {} }), None),
            FailureClass::TransportError
        );
        assert_eq!(
            failure_of(&error(json!(OVERLOADED)), None).code.as_deref(),
            Some(OVERLOADED)
        );
    }

    #[test]
    fn a_reset_is_named_only_when_every_full_limit_says_when() {
        assert_eq!(reset_of(Some(&full([Some(5), Some(9)]))), Some(9_000));
        assert_eq!(reset_of(Some(&full([Some(5), None]))), None);
        assert_eq!(reset_of(Some(&Default::default())), None);
        assert_eq!(reset_of(None), None);
    }

    #[test]
    fn an_update_keeps_what_it_leaves_out() {
        let mut kept = Some(full([Some(5), Some(9)]));
        let update = wire::RateLimitSnapshot {
            primary: Some(wire::RateLimitWindow {
                resets_at: Some(7),
                used_percent: 1,
                window_duration_mins: None,
            }),
            ..Default::default()
        };
        assert!(merge_limits(&mut kept, &update));
        let kept_now = kept.as_ref().unwrap();
        assert_eq!(kept_now.primary.as_ref().unwrap().used_percent, 1);
        assert!(kept_now.secondary.is_some());
        let other = wire::RateLimitSnapshot {
            limit_id: Some("other-model".into()),
            ..Default::default()
        };
        assert!(!merge_limits(&mut kept, &other));
    }

    #[test]
    fn a_retry_count_is_read_from_codexs_words() {
        assert_eq!(retry_count("Reconnecting... 2/5"), Some((2, 5)));
        assert_eq!(retry_count("see https://a.b/c then 3 / 4"), Some((3, 4)));
        assert_eq!(retry_count("Reconnecting"), None);
    }

    #[test]
    fn waits_grow_and_stop_growing() {
        assert_eq!(overload_wait_ms(1), 2_000);
        assert_eq!(overload_wait_ms(3), 8_000);
        assert_eq!(overload_wait_ms(5), 30_000);
    }
}
