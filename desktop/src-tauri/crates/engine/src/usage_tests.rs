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

#[test]
fn snapshots_clamp_and_sort() {
    let snapshot = LimitSnapshot::new(
        1,
        vec![
            window("z", KIND_OTHER, 150.0, None),
            window("w", KIND_WEEKLY, f64::NAN, None),
            window("s", KIND_SESSION, -4.0, None),
        ],
    );
    let ids: Vec<&str> = snapshot.windows.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(ids, ["s", "w", "z"]);
    assert_eq!(snapshot.windows[0].used_percent, 0.0);
    assert_eq!(snapshot.windows[1].used_percent, 0.0);
    assert_eq!(snapshot.windows[2].used_percent, 100.0);
}

#[test]
fn updates_merge_by_id_and_keep_reset_times() {
    let previous = LimitSnapshot::new(
        1,
        vec![
            window("s", KIND_SESSION, 10.0, Some(500)),
            window("w", KIND_WEEKLY, 20.0, Some(900)),
        ],
    );
    let merged =
        apply_limits_update(Some(&previous), &[window("s", KIND_SESSION, 30.0, None)], 2).unwrap();
    assert_eq!(merged.checked_at_ms, 2);
    assert_eq!(merged.windows.len(), 2);
    assert_eq!(merged.windows[0].used_percent, 30.0);
    assert_eq!(merged.windows[0].resets_at, Some(500));
    assert_eq!(merged.windows[1].used_percent, 20.0);
}

#[test]
fn an_unchanged_update_keeps_the_previous_snapshot() {
    let previous = LimitSnapshot::new(1, vec![window("s", KIND_SESSION, 10.0, Some(5))]);
    let same =
        apply_limits_update(Some(&previous), &[window("s", KIND_SESSION, 10.0, None)], 7).unwrap();
    assert_eq!(same, previous);
    assert_eq!(
        apply_limits_update(Some(&previous), &[], 9).unwrap(),
        previous
    );
    assert_eq!(apply_limits_update(None, &[], 9), None);
}

#[test]
fn unsupported_engines_stay_unsupported() {
    let previous = LimitSnapshot::unavailable(1, UnavailableReason::Unsupported, None);
    let kept =
        apply_limits_update(Some(&previous), &[window("s", KIND_SESSION, 1.0, None)], 2).unwrap();
    assert_eq!(kept, previous);
}

#[test]
fn a_first_update_without_a_probe_has_windows() {
    let fresh = apply_limits_update(None, &[window("s", KIND_SESSION, 1.0, None)], 3).unwrap();
    assert_eq!(fresh.windows.len(), 1);
    assert_eq!(fresh.unavailable, None);
}

#[test]
fn a_failed_probe_keeps_what_was_published() {
    let published = LimitSnapshot::new(5, vec![window("s", KIND_SESSION, 40.0, None)]);
    let failed = LimitSnapshot::unavailable(6, UnavailableReason::ProbeFailed, None);
    assert_eq!(
        resolve_after_probe(Some(&published), Some(&failed)),
        Some(published.clone())
    );
    let older_probe = LimitSnapshot::new(3, vec![window("s", KIND_SESSION, 10.0, None)]);
    let resolved = resolve_after_probe(Some(&published), Some(&older_probe)).unwrap();
    assert_eq!(resolved.checked_at_ms, 5);
    assert_eq!(resolved.windows[0].used_percent, 40.0);
    let newer_probe = LimitSnapshot::new(9, vec![window("s", KIND_SESSION, 60.0, None)]);
    assert_eq!(
        resolve_after_probe(Some(&published), Some(&newer_probe)),
        Some(newer_probe.clone())
    );
    assert_eq!(resolve_after_probe(None, Some(&failed)), Some(failed));
}
