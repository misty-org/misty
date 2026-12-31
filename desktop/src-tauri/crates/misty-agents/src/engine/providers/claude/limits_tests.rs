use serde_json::json;

use super::Limits;

#[test]
fn a_limit_is_told_once_and_counts_until_it_resets() {
    let mut limits = Limits::default();
    let rate = json!({ "status": "rejected", "rateLimitType": "five_hour", "resetsAt": 7_500 });
    assert_eq!(
        limits.note(&rate, 0).as_deref(),
        Some("Claude's usage limit is reached. This turn waits until the 5-hour limit resets in 2h 5m.")
    );
    assert!(limits.note(&rate, 1).is_none());
    assert_eq!(limits.blocked(1), Some(Some(7_500_000)));
    assert_eq!(limits.blocked(7_500_000), None);
}

#[test]
fn extra_usage_and_an_allowed_limit_block_nothing() {
    let mut limits = Limits::default();
    let paid = json!({
        "status": "rejected", "rateLimitType": "seven_day", "overageStatus": "allowed",
    });
    assert!(limits.note(&paid, 0).is_none());
    assert_eq!(limits.blocked(0), None);

    limits.note(
        &json!({ "status": "rejected", "rateLimitType": "seven_day" }),
        0,
    );
    assert_eq!(limits.blocked(0), Some(None));
    limits.note(
        &json!({ "status": "allowed", "rateLimitType": "five_hour" }),
        0,
    );
    assert_eq!(limits.blocked(0), Some(None));
    limits.note(
        &json!({ "status": "allowed", "rateLimitType": "seven_day" }),
        0,
    );
    assert_eq!(limits.blocked(0), None);
}
