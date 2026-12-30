//! How triggers ask a service: through the same checks as a workflow's own requests, and never more often than the
//! service allows.

use serde_json::{json, Value};

use super::lock;
use crate::workflows::store::now;
use crate::workflows::web;
use crate::workflows::Inner;

/// How long to leave a service alone that says it is asked too often but not for how long.
const REST: i64 = 5 * 60_000;
const LONGEST_REST: i64 = 60 * 60_000;

pub(crate) enum Trouble {
    /// The service wants no questions until then.
    Wait(i64),
    Failed(String),
}

impl Trouble {
    pub(crate) fn words(self) -> String {
        match self {
            Self::Wait(_) => "The service was asked too often. Try again in a few minutes.".into(),
            Self::Failed(why) => why,
        }
    }
}

pub(crate) struct Answer {
    pub status: u16,
    pub body: Value,
    pub etag: Option<String>,
    /// The service's own clock.
    pub date: Option<i64>,
}

fn number(headers: &Value, name: &str) -> Option<i64> {
    headers[name]
        .as_str()?
        .trim()
        .parse::<f64>()
        .ok()
        .map(|number| number as i64)
}

/// When the service wants to be asked again: after its Retry-After, or once its allowance is full again.
fn rest_until(status: u16, headers: &Value) -> Option<i64> {
    let refused = matches!(status, 403 | 429 | 503);
    if let (true, Some(seconds)) = (refused, number(headers, "retry-after")) {
        return Some(now() + (seconds.max(1) * 1000).min(LONGEST_REST));
    }
    let reads = |names: [&str; 3]| names.into_iter().find_map(|name| number(headers, name));
    let left = reads([
        "x-ratelimit-remaining",
        "x-ratelimit-requests-remaining",
        "x-sentry-rate-limit-remaining",
    ]);
    if left == Some(0) {
        let full = reads([
            "x-ratelimit-reset",
            "x-ratelimit-requests-reset",
            "x-sentry-rate-limit-reset",
        ]);
        // Some say seconds and some milliseconds.
        let at = full.map_or(now() + REST, |at| {
            if at < 100_000_000_000 {
                at * 1000
            } else {
                at
            }
        });
        return Some(at.clamp(now() + 1000, now() + LONGEST_REST));
    }
    (status == 429).then(|| now() + REST)
}

impl Inner {
    fn rests(&self, account: &str) -> Option<i64> {
        lock(&self.triggers.holds)
            .get(account)
            .copied()
            .filter(|until| *until > now())
    }

    pub(super) fn rest(&self, account: &str, until: i64) {
        lock(&self.triggers.holds).insert(account.to_owned(), until);
    }

    /// Sends one request for an account. `service` is its name in what the person reads.
    pub(super) async fn ask_service(
        &self,
        account: &str,
        service: &str,
        mut asked: Value,
    ) -> Result<Answer, Trouble> {
        if let Some(until) = self.rests(account) {
            return Err(Trouble::Wait(until));
        }
        asked["timeoutMs"] = json!(30_000);
        let answer = web::send(asked, &[]).await.map_err(Trouble::Failed)?;
        let status = answer["status"].as_u64().unwrap_or(0) as u16;
        let headers = &answer["headers"];
        if let Some(until) = rest_until(status, headers) {
            self.rest(account, until);
            if status >= 400 {
                return Err(Trouble::Wait(until));
            }
        }
        match status {
            401 => {
                return Err(Trouble::Failed(format!(
                    "{service} didn't accept the account's key. Change it under Accounts."
                )))
            }
            500.. => return Err(Trouble::Failed(format!("{service} has trouble right now."))),
            _ => {}
        }
        use base64::Engine as _;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(answer["bodyBase64"].as_str().unwrap_or_default())
            .unwrap_or_default();
        Ok(Answer {
            status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            etag: headers["etag"].as_str().map(str::to_owned),
            date: headers["date"]
                .as_str()
                .and_then(|date| chrono::DateTime::parse_from_rfc2822(date).ok())
                .map(|date| date.timestamp_millis()),
        })
    }
}

/// Puts the moment a trigger was turned on into the service's own time, once. After that both clocks agree.
pub(super) fn set_clock(cursor: &mut Value, date: Option<i64>) {
    if cursor["clock"].is_i64() {
        return;
    }
    let ahead = date.map_or(0, |date| date - now());
    // A header has whole seconds, so a small difference says nothing.
    let ahead = if ahead.abs() < 2000 { 0 } else { ahead };
    cursor["clock"] = json!(ahead);
    cursor["start"] = json!(cursor["start"].as_i64().unwrap_or_else(now) + ahead);
}

/// From when on something counts as new: since the last look, and never before the trigger was turned on.
pub(super) fn since(cursor: &Value) -> i64 {
    let start = cursor["start"].as_i64().unwrap_or_else(now);
    cursor["since"]
        .as_i64()
        .map_or(start, |since| (since - super::OVERLAP).max(start))
}

/// The service's time now, as far as this computer can tell.
pub(super) fn service_now(cursor: &Value) -> i64 {
    now() + cursor["clock"].as_i64().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_service_that_wants_rest_gets_it() {
        let at = rest_until(429, &json!({ "retry-after": "30" })).unwrap();
        assert!((at - now() - 30_000).abs() < 1000);
        let soon = now() / 1000 + 60;
        let headers =
            json!({ "x-ratelimit-remaining": "0", "x-ratelimit-reset": soon.to_string() });
        assert_eq!(rest_until(200, &headers), Some(soon * 1000));
        assert_eq!(
            rest_until(200, &json!({ "x-ratelimit-remaining": "12" })),
            None
        );
        assert_eq!(rest_until(403, &json!({})), None);
    }

    #[test]
    fn nothing_before_the_start_is_new() {
        let mut cursor = json!({ "start": 1_000_000 });
        set_clock(&mut cursor, None);
        assert_eq!(since(&cursor), 1_000_000);
        cursor["since"] = json!(1_000_500);
        assert_eq!(since(&cursor), 1_000_000);
        cursor["since"] = json!(9_000_000);
        assert_eq!(since(&cursor), 9_000_000 - super::super::OVERLAP);
    }
}
