// Bounded wait and stop adapted from T3 Code workflowAgent.ts (3230a8a3).
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
use serde_json::Value;
use std::time::Duration;
use tokio::time::Instant;

pub(super) const EXPIRED: &str = "The workflow step exceeded its time limit.";

// The queue notification carries only a capability requirement. Resolve the
// actual limit from the server-confirmed, owner-bound message after claim.
pub(super) fn limit(negotiated: bool, message: &Value) -> Result<Option<Duration>, String> {
    let body = &message["body"];
    let decoded = body
        .as_str()
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok());
    let requested = decoded.as_ref().unwrap_or(body).get("workflow_timeout_ms");
    match (negotiated, requested) {
        (false, None) => Ok(None),
        (true, Some(value))
            if message["client_nonce"]
                .as_str()
                .is_some_and(|v| v.starts_with("auto_")) =>
        {
            value
                .as_u64()
                .filter(|ms| (1000..=86_400_000).contains(ms))
                .map(|ms| Some(Duration::from_millis(ms)))
                .ok_or_else(|| "Invalid workflow time limit".to_owned())
        }
        _ => Err("Workflow time limit changed before claim".into()),
    }
}

// A single monotonic deadline covers launch, approvals and all streamed
// events. Neither activity nor an approval checkpoint extends the budget.
pub(super) struct StepClock {
    start: Instant,
    deadline: Option<Instant>,
}

impl StepClock {
    pub(super) fn start(limit: Option<Duration>) -> Self {
        let start = Instant::now();
        Self {
            start,
            deadline: limit.map(|d| start + d),
        }
    }

    pub(super) async fn expired(&self) {
        match self.deadline {
            Some(deadline) => tokio::time::sleep_until(deadline).await,
            None => std::future::pending().await,
        }
    }

    pub(super) fn elapsed_ms(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_negotiated_bounded_workflow_claims_get_a_deadline() {
        let mut message = json!({"client_nonce": "auto_entry","body":{"v":1,"text":"check"}});
        assert_eq!(limit(false, &message).unwrap(), None);
        assert!(limit(true, &message).is_err());
        for invalid in [
            json!(null),
            json!(-1),
            json!(999),
            json!(1000.5),
            json!("5000"),
            json!(86400001),
        ] {
            message["body"]["workflow_timeout_ms"] = invalid;
            assert!(limit(true, &message).is_err());
        }
        message["body"]["workflow_timeout_ms"] = json!(60000);
        assert!(limit(false, &message).is_err());
        assert_eq!(
            limit(true, &message).unwrap(),
            Some(Duration::from_secs(60))
        );
        message["body"] = Value::String(message["body"].to_string());
        assert_eq!(
            limit(true, &message).unwrap(),
            Some(Duration::from_secs(60))
        );
        message["client_nonce"] = json!("msg_other");
        assert!(limit(true, &message).is_err());
    }

    #[tokio::test]
    async fn resuming_a_stream_never_resets_the_deadline() {
        let clock = StepClock::start(Some(Duration::from_millis(10)));
        clock.expired().await;
        assert!(clock.elapsed_ms() >= 10);
        tokio::time::timeout(Duration::from_secs(1), clock.expired())
            .await
            .unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(5), StepClock::start(None).expired())
                .await
                .is_err()
        );
    }
}
