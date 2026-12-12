#![allow(
    clippy::disallowed_methods,
    reason = "tests make a throwaway Grok home"
)]
use super::*;

const SECRET: &str = "the person's private prompt text";

fn recorded_shape_with_text() -> String {
    serde_json::json!({
        "sessionId": "s1",
        "updatedAt": "2026-12-11T17:16:43+00:00",
        "session": {
            "inputTokens": 16315, "outputTokens": 109, "cachedReadTokens": 8192,
            "cacheCreationTokens": 0, "reasoningTokens": 108, "totalTokens": 16424,
            "modelCalls": 1, "costUsdTicks": 209960000, "turnCount": 1,
            "primaryModelId": "grok-4.7",
            "title": SECRET,
            "modelUsage": { "grok-4.7": { "inputTokens": 16315 } },
        },
        "turns": [{
            "turnNumber": 1, "inputTokens": 16315, "outputTokens": 109,
            "cachedReadTokens": 8192, "totalTokens": 16424,
            "prompt": SECRET, "outputTokens_note": SECRET,
            "reasoningTokens": SECRET,
        }],
        "lastMessage": SECRET,
    })
    .to_string()
}

#[test]
fn only_allowed_numbers_are_kept() {
    let usage = parse_grok_usage(&recorded_shape_with_text()).unwrap();
    assert_eq!(usage.session.get("inputTokens"), 16315);
    assert_eq!(usage.session.get("turnCount"), 1);
    assert!(!usage.session.numbers.contains_key("costUsdTicks"));
    assert_eq!(usage.session.get("reasoningTokens"), 108);
    assert_eq!(usage.turns.len(), 1);
    assert!(!usage.turns[0].numbers.contains_key("reasoningTokens"));
    let tokens = usage.session.tokens();
    assert_eq!(tokens.input_uncached, 16315 - 8192);
    assert_eq!(tokens.total, 16315 + 109);
}

#[test]
fn text_is_never_retained() {
    let usage = parse_grok_usage(&recorded_shape_with_text()).unwrap();
    let kept = serde_json::to_string(&usage).unwrap();
    assert!(!kept.contains(SECRET));
    assert!(!kept.contains("grok-4.7"));
    assert!(!kept.contains("2026-12-11"));
    for counts in std::iter::once(&usage.session).chain(usage.turns.iter()) {
        assert!(counts
            .numbers
            .keys()
            .all(|key| GROK_FIELDS.contains(&key.as_str())));
    }
}

#[test]
fn a_session_is_found_by_its_own_folder_only() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("sessions/%2Fwork/s-1");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("usage.json"), recorded_shape_with_text()).unwrap();
    let usage = grok_usage(home.path(), "s-1").unwrap();
    assert_eq!(usage.session.get("totalTokens"), 16424);
    assert!(grok_usage(home.path(), "../s-1").is_err());
    assert!(grok_usage(home.path(), "s-2").is_err());
    assert_eq!(
        agy_usage(home.path(), "s-1").unwrap_err().reason,
        UnavailableReason::Unsupported
    );
}
