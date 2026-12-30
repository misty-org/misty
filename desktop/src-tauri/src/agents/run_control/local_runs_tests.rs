use super::*;

#[test]
fn a_run_in_progress_is_still_going_and_one_nobody_knows_is_missing() {
    assert_eq!(follow_state(&[], true), "running");
    assert_eq!(follow_state(&[], false), "missing");
    let ended = [json!({ "type": "invocation.completed", "state": "completed" })];
    assert_eq!(follow_state(&ended, false), "completed");
}

#[test]
fn a_window_cannot_end_a_run_or_raise_a_card() {
    for kind in [
        "invocation.completed",
        "invocation.failed",
        "invocation.canceled",
        "app.request",
    ] {
        assert!(!publishable(kind), "{kind}");
    }
    for kind in ["screen.request", "plan.proposed", "assistant.message"] {
        assert!(publishable(kind), "{kind}");
    }
}

#[test]
fn events_say_how_a_run_ended_and_are_kept_per_run() {
    keep("kept", &json!({ "type": "response.delta", "delta": "Hi" }));
    assert_eq!(ended_state(log().events.get("kept").unwrap()), None);
    keep(
        "kept",
        &json!({ "type": "invocation.completed", "state": "completed" }),
    );
    assert_eq!(
        ended_state(log().events.get("kept").unwrap()),
        Some("completed")
    );
    assert!(!log().events.contains_key("other"));
}
