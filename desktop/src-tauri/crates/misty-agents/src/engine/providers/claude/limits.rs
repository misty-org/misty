//! The usage limits Claude Code says are reached, and how a turn ended.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

/// A reset further away than this is no wait anybody plans for.
const LONGEST_WAIT_MS: i64 = 8 * 24 * 60 * 60 * 1_000;

#[derive(Debug, Default)]
pub(super) struct Limits {
    /// When each limit that is reached resets, if Claude Code says so.
    reached: HashMap<String, Option<i64>>,
    told: HashSet<(String, Option<i64>)>,
}

fn label(kind: &str) -> Option<&'static str> {
    match kind {
        "five_hour" => Some("5-hour"),
        "seven_day" => Some("7-day"),
        "seven_day_opus" => Some("7-day Opus"),
        "seven_day_sonnet" => Some("7-day Sonnet"),
        "seven_day_overage_included" => Some("7-day model"),
        "overage" => Some("extra usage"),
        _ => None,
    }
}

fn wait(ms: i64) -> Option<String> {
    if !(1..=LONGEST_WAIT_MS).contains(&ms) {
        return None;
    }
    let minutes = (ms + 59_999) / 60_000;
    Some(match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h {minutes}m"),
    })
}

impl Limits {
    /// Takes in what Claude Code says about a limit. Gives the words for the person the first time it is reached.
    pub fn note(&mut self, rate: &Value, now: i64) -> Option<String> {
        let kind = rate["rateLimitType"].as_str();
        let status = rate["status"].as_str().unwrap_or("");
        let paid = matches!(
            rate["overageStatus"].as_str(),
            Some("allowed" | "allowed_warning")
        ) || rate["isUsingOverage"].as_bool() == Some(true)
            || rate["overageInUse"].as_bool() == Some(true);
        if status != "rejected" || paid {
            if paid || matches!(status, "allowed" | "allowed_warning") {
                match kind {
                    Some(kind) => {
                        self.reached.remove(kind);
                    }
                    None => self.reached.clear(),
                }
            }
            return None;
        }
        let kind = kind.unwrap_or("unknown");
        let reset = rate["resetsAt"]
            .as_i64()
            .and_then(|seconds| seconds.checked_mul(1_000));
        self.reached.insert(kind.to_owned(), reset);
        if !self.told.insert((kind.to_owned(), reset)) {
            return None;
        }
        let name = label(kind).map_or_else(|| "limit".to_owned(), |label| format!("{label} limit"));
        let after = reset
            .and_then(|reset| wait(reset.saturating_sub(now)))
            .map_or_else(String::new, |wait| format!(" in {wait}"));
        Some(format!(
            "Claude's usage limit is reached. This turn waits until the {name} resets{after}."
        ))
    }

    /// Whether a limit is reached now, and when the last one resets, if all of them say so.
    pub fn blocked(&self, now: i64) -> Option<Option<i64>> {
        let open: Vec<Option<i64>> = self
            .reached
            .values()
            .copied()
            .filter(|reset| reset.is_none_or(|reset| reset > now))
            .collect();
        if open.is_empty() {
            return None;
        }
        let known: Option<Vec<i64>> = open.into_iter().collect();
        Some(known.and_then(|resets| resets.into_iter().max()))
    }
}

/// Why a turn failed, for the reasons Claude Code gives that are failures even where it says the turn went well.
pub(super) fn failed_because(reason: &str) -> Option<&'static str> {
    Some(match reason {
        "api_error" => "Claude gave up after repeated API errors.",
        "malformed_tool_use_exhausted" => "Claude gave up after repeated malformed tool calls.",
        "budget_exhausted" => "Claude stopped because this turn's budget is used up.",
        "structured_output_retry_exhausted" => {
            "Claude couldn't give its answer in the form that was asked for."
        }
        "tool_deferred_unavailable" => {
            "Claude couldn't go on with a tool call because the tool isn't available anymore."
        }
        "turn_setup_failed" => "Claude couldn't start the turn.",
        "blocking_limit" | "prompt_too_long" => {
            "This chat is too long for the model. Compact it with /compact, or start a new one."
        }
        "rapid_refill_breaker" => {
            "Claude stopped because the chat filled up again right after it was compacted."
        }
        "image_error" => "Claude stopped because it couldn't read a picture in this chat.",
        "model_error" => "Claude stopped because the model reported an error.",
        _ => return None,
    })
}

#[cfg(test)]
#[path = "limits_tests.rs"]
mod tests;
