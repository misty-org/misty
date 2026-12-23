use serde_json::json;

use super::*;

#[test]
fn equal_frames_match() {
    let mut matcher = Matcher::default();
    let frame = json!({ "type": "user", "message": { "content": "hi" }, "n": [1, 2] });
    assert!(matcher.check(&frame, &frame).is_ok());
}

#[test]
fn a_difference_says_where() {
    let mut matcher = Matcher::default();
    let error = matcher
        .check(
            &json!({ "a": { "b": [1, 2] } }),
            &json!({ "a": { "b": [1, 3] } }),
        )
        .unwrap_err();
    assert_eq!(error.path, ".a.b[1]");
    assert_eq!(error.to_string(), "at .a.b[1]: expected 2, got 3");
    let error = matcher
        .check(&json!({ "a": 1 }), &json!({ "a": 1, "b": 2 }))
        .unwrap_err();
    assert_eq!(error.path, ".b");
    let error = matcher.check(&json!({ "a": 1 }), &json!({})).unwrap_err();
    assert_eq!(error.actual, "nothing");
}

#[test]
fn wildcards_match_by_shape() {
    let mut matcher = Matcher::default();
    let expected = json!({
        "id": "<uuid>", "seq": "<number>", "text": "<string>", "extra": "<any>"
    });
    assert!(matcher
        .check(
            &expected,
            &json!({ "id": "123e4567-e89b-12d3-a456-426614174000", "seq": 4, "text": "x", "extra": [1] })
        )
        .is_ok());
    assert!(matcher
        .check(
            &expected,
            &json!({ "id": "nope", "seq": 4, "text": "x", "extra": null })
        )
        .is_err());
}

#[test]
fn partial_objects_allow_more_keys() {
    let mut matcher = Matcher::default();
    assert!(matcher
        .check(
            &json!({ "$partial": true, "type": "control_request" }),
            &json!({ "type": "control_request", "request_id": "x" })
        )
        .is_ok());
}

#[test]
fn captures_feed_later_checks_and_inbound_frames() {
    let mut matcher = Matcher::default();
    matcher
        .check(
            &json!({ "type": "control_request", "request_id": "<capture:interrupt>" }),
            &json!({ "type": "control_request", "request_id": "req_42" }),
        )
        .unwrap();
    assert_eq!(matcher.captured("interrupt"), Some(&json!("req_42")));
    let inbound = matcher.materialize(&json!({
        "type": "control_response",
        "response": { "request_id": "<ref:interrupt>", "subtype": "success" }
    }));
    assert_eq!(inbound["response"]["request_id"], "req_42");
    assert!(matcher
        .check(
            &json!({ "again": "<ref:interrupt>" }),
            &json!({ "again": "req_42" })
        )
        .is_ok());
    assert!(matcher
        .check(
            &json!({ "again": "<capture:interrupt>" }),
            &json!({ "again": "other" })
        )
        .is_err());
}

#[test]
fn a_failed_check_keeps_no_captures() {
    let mut matcher = Matcher::default();
    assert!(matcher
        .check(
            &json!({ "a": "<capture:x>", "b": 1 }),
            &json!({ "a": 5, "b": 2 })
        )
        .is_err());
    assert_eq!(matcher.captured("x"), None);
}

#[test]
fn placeholders_fill_paths_both_ways() {
    let placeholders = Placeholders::new()
        .with("$FOLDER", "/private/tmp/scratch/run")
        .with("$HOME", "/Users/someone");
    let mut matcher = Matcher::new(placeholders.clone());
    assert!(matcher
        .check(
            &json!({ "cwd": "$FOLDER", "file": "$FOLDER/notes.txt" }),
            &json!({ "cwd": "/private/tmp/scratch/run", "file": "/private/tmp/scratch/run/notes.txt" })
        )
        .is_ok());
    assert_eq!(
        matcher.materialize(&json!({ "path": "$HOME/.claude" }))["path"],
        "/Users/someone/.claude"
    );
    assert_eq!(placeholders.fill("plain"), "plain");
}

#[test]
fn uuids_are_recognised() {
    assert!(is_uuid("123e4567-e89b-12d3-a456-426614174000"));
    assert!(!is_uuid("123e4567e89b12d3a456426614174000"));
    assert!(!is_uuid("123e4567-e89b-12d3-a456-42661417400g"));
}
