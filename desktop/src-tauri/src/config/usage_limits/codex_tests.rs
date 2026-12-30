use super::*;

const NOW: i64 = 1_790_000_000_000;

#[test]
fn classifies_session_and_weekly_by_length_not_slot() {
    let result = json!({
        "rateLimits": {
            "limitId": "codex", "limitName": null, "planType": "pro",
            "primary": { "usedPercent": 71, "windowDurationMins": 10080, "resetsAt": 1_790_183_600 },
            "secondary": { "usedPercent": 8.5, "windowDurationMins": 300, "resetsAt": 1_790_014_520 },
            "credits": { "hasCredits": true, "unlimited": false, "balance": "12.50" }
        },
        "rateLimitsByLimitId": null,
        "rateLimitResetCredits": null
    });
    let limits = parse_read(&result, NOW).expect("parses");
    assert_eq!(limits.plan.as_deref(), Some("Pro"));
    let session = &limits.windows[0];
    assert_eq!(
        (session.id.as_str(), session.kind.as_str()),
        ("session", "session")
    );
    assert_eq!(session.used_percent, 8.5);
    assert_eq!(session.window_seconds, Some(18_000));
    assert_eq!(session.resets_at, Some(1_790_014_520_000));
    let weekly = &limits.windows[1];
    assert_eq!(
        (weekly.id.as_str(), weekly.kind.as_str()),
        ("weekly", "weekly")
    );
    assert_eq!(weekly.used_percent, 71.0);
    assert_eq!(
        limits.credits,
        Some(Credits {
            has_credits: true,
            unlimited: false,
            balance: Some("12.50".into())
        })
    );
}

#[test]
fn weekly_only_in_primary_is_weekly_and_other_buckets_are_labelled() {
    let result = json!({
        "rateLimits": {
            "planType": "free",
            "primary": { "usedPercent": 46, "windowDurationMins": 10080, "resetsAt": null },
            "secondary": null
        },
        "rateLimitsByLimitId": {
            "codex": { "primary": { "usedPercent": 46, "windowDurationMins": 10080 } },
            "codex_spark": { "limitName": "Spark",
                             "primary": { "usedPercent": 3, "windowDurationMins": 300 } }
        }
    });
    let limits = parse_read(&result, NOW).expect("parses");
    let ids: Vec<&str> = limits.windows.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(ids, ["weekly", "codex_spark:session"]);
    assert_eq!(limits.windows[1].label.as_deref(), Some("Spark"));
    assert_eq!(limits.windows[0].resets_at, None);
    assert_eq!(limits.plan.as_deref(), Some("Free"));
}

#[test]
fn unknown_lengths_and_missing_snapshot() {
    let result = json!({ "rateLimits": {
        "primary": { "usedPercent": 5, "windowDurationMins": 1440 },
        "secondary": { "usedPercent": 6 }
    }});
    let limits = parse_read(&result, NOW).expect("parses");
    let ids: Vec<&str> = limits.windows.iter().map(|w| w.id.as_str()).collect();
    assert_eq!(ids, ["other:86400", "other:secondary"]);
    assert!(parse_read(&json!(null), NOW).is_none());
    assert!(parse_read(&json!({ "rateLimits": null }), NOW).is_none());
}

#[test]
fn reads_updates_in_both_spellings() {
    let notification = json!({ "rateLimits": {
        "limitId": "codex", "planType": null,
        "primary": { "usedPercent": 12, "windowDurationMins": 300, "resetsAt": 1_790_000_100 },
        "secondary": null
    }});
    let update = parse_update(&notification, NOW).expect("parses");
    assert_eq!(update.windows[0].id, "session");
    assert_eq!(update.plan, None);
    let token_count = json!({ "rate_limits": {
        "primary": { "used_percent": 40.0, "window_minutes": 10080, "resets_in_seconds": 60 }
    }});
    let legacy = parse_update(&token_count, NOW).expect("parses");
    assert_eq!(legacy.windows[0].id, "weekly");
    assert_eq!(legacy.windows[0].resets_at, Some(NOW + 60_000));
    assert!(parse_update(&json!({ "rate_limits": { "primary": null } }), NOW).is_none());
}

#[test]
fn errors_map_to_a_status_without_detail() {
    assert_eq!(
        classify_error(
            &json!({ "code": -32600, "message": "ChatGPT authentication required to read rate limits" })
        ),
        CodexFailure::SignedOut
    );
    assert_eq!(
        classify_error(&json!({ "message": "error sending request: connection refused" })),
        CodexFailure::Offline(None)
    );
    assert_eq!(
        classify_error(&json!({
            "message": "failed to fetch codex rate limits: error sending request for url (https://chatgpt.com/backend-api/wham/usage)"
        })),
        CodexFailure::Offline(None)
    );
    assert_eq!(
        classify_error(&json!({ "message": "HTTP 407 Proxy Authentication Required" })),
        CodexFailure::Error(net::PROXY_AUTH_MESSAGE.into())
    );
    assert_eq!(
        classify_error(&json!({ "message": "" })),
        CodexFailure::Error("Codex couldn't read the limits.".into())
    );
}

#[test]
fn parses_codex_banked_reset_credits_and_sorts_by_earliest_expiry() {
    let result = json!({
        "rateLimits": {
            "limitId": "codex",
            "planType": "plus",
            "rateLimitReachedType": "primary",
            "primary": { "usedPercent": 100, "windowDurationMins": 300, "resetsAt": 1_790_010_000 },
            "secondary": { "usedPercent": 45, "windowDurationMins": 10080, "resetsAt": 1_790_500_000 }
        },
        "rateLimitResetCredits": {
            "availableCount": 2,
            "credits": [
                {
                    "id": "credit-later",
                    "resetType": "codexRateLimits",
                    "status": "available",
                    "grantedAt": 1_790_000_000,
                    "expiresAt": 1_795_000_000,
                    "title": "Later reset"
                },
                {
                    "id": "credit-used",
                    "resetType": "codexRateLimits",
                    "status": "redeemed",
                    "grantedAt": 1_789_000_000,
                    "expiresAt": 1_791_000_000
                },
                {
                    "id": "credit-soonest",
                    "resetType": "codexRateLimits",
                    "status": "available",
                    "grantedAt": 1_790_000_100,
                    "expiresAt": 1_792_000_000,
                    "title": "Soonest reset"
                }
            ]
        }
    });
    let limits = parse_read(&result, NOW).expect("parses");
    assert_eq!(limits.windows[0].status.as_deref(), Some("rejected"));
    let rc = limits.reset_credits.expect("has reset credits");
    assert_eq!(rc.available_count, 2);
    let list = rc.credits.expect("has detail list");
    assert_eq!(list[0].id, "credit-soonest");
    assert_eq!(list[1].id, "credit-later");
    assert_eq!(list[2].id, "credit-used");
    assert_eq!(list[0].expires_at, Some(1_792_000_000_000));
}

#[test]
fn parses_codex_auth_json_and_consume_outcomes() {
    let auth = parse_auth_json(r#"{"tokens":{"access_token":"tok-abc","account_id":"acct-123"}}"#)
        .expect("parses auth");
    assert_eq!(auth.access_token, "tok-abc");
    assert_eq!(auth.account_id.as_deref(), Some("acct-123"));
    assert_eq!(
        parse_consume_outcome(&json!({ "outcome": "reset" })),
        Some(CodexResetOutcome::Reset)
    );
    assert_eq!(
        parse_consume_outcome(&json!({ "outcome": "noCredit" })),
        Some(CodexResetOutcome::NoCredit)
    );
    assert_eq!(
        parse_consume_outcome(&json!({ "outcome": "nothingToReset" })),
        Some(CodexResetOutcome::NothingToReset)
    );
    assert_eq!(
        parse_consume_outcome(&json!({ "outcome": "alreadyRedeemed" })),
        Some(CodexResetOutcome::AlreadyRedeemed)
    );
}
