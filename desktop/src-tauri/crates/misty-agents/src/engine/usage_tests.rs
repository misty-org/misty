use serde_json::json;

use super::*;

fn window(id: &str, kind: &str, used: f64, resets_at: Option<i64>) -> LimitWindow {
    LimitWindow {
        id: id.into(),
        kind: kind.into(),
        label: None,
        used_percent: used,
        window_seconds: None,
        resets_at,
        status: None,
    }
}

#[test]
fn total_never_adds_reasoning_again() {
    let usage = TokenUsage::from_buckets(100, 50, 10, 40, 30);
    assert_eq!(usage.total, 200);
    assert_eq!(usage.reasoning, 30);
}

#[test]
fn usage_adds_up_and_keeps_the_latest_context() {
    let mut total = TokenUsage::from_buckets(1, 2, 3, 4, 0);
    let mut next = TokenUsage::from_buckets(10, 0, 0, 5, 1);
    next.context_used = Some(900);
    next.context_window = Some(200_000);
    next.cost_usd = Some(0.25);
    total.add(&next);
    assert_eq!(total.total, 25);
    assert_eq!(total.context_used, Some(900));
    assert_eq!(total.cost_usd, Some(0.25));
    total.add(&TokenUsage {
        cost_usd: Some(0.5),
        ..TokenUsage::default()
    });
    assert_eq!(total.cost_usd, Some(0.75));
    assert_eq!(total.context_window, Some(200_000));
}

#[test]
fn token_counts_ignore_junk() {
    assert_eq!(token_count(&json!(12)), 12);
    assert_eq!(token_count(&json!(12.9)), 12);
    assert_eq!(token_count(&json!(-3)), 0);
    assert_eq!(token_count(&json!("12")), 0);
    assert_eq!(token_count(&json!(null)), 0);
}

#[test]
fn limit_windows_match_engine_config_json() {
    let value = serde_json::to_value(window("five_hour", KIND_SESSION, 12.5, Some(99))).unwrap();
    assert_eq!(
        value,
        json!({
            "id": "five_hour", "kind": "session", "label": null, "usedPercent": 12.5,
            "windowSeconds": null, "resetsAt": 99
        })
    );
}
