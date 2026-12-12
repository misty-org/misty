use engine::output::{Failure, FailureClass};
use engine::{ThreadId, TurnId};
use serde_json::json;

use super::*;

fn ended(outcome: TerminalOutcome, disposition: Disposition) -> TurnTerminal {
    TurnTerminal {
        thread_id: ThreadId::from("thread"),
        turn_id: TurnId::from("turn"),
        outcome,
        disposition,
        prompt_dropped: false,
    }
}

#[test]
fn an_answered_stop_keeps_the_session_and_a_broken_one_does_not() {
    assert!(keeps_session(&ended(
        TerminalOutcome::Completed,
        Disposition::Reusable
    )));
    assert!(keeps_session(&ended(
        TerminalOutcome::Interrupted,
        Disposition::Reusable
    )));
    assert!(keeps_session(&ended(
        TerminalOutcome::Cancelled,
        Disposition::Reusable
    )));
    assert!(!keeps_session(&ended(
        TerminalOutcome::Interrupted,
        Disposition::Broken
    )));
    let failure = Failure::new(FailureClass::ProviderError, "no");
    assert!(!keeps_session(&ended(
        TerminalOutcome::Failed { failure },
        Disposition::Reusable
    )));
}

#[test]
fn options_come_from_the_runs_engine_settings() {
    let body = json!({
        "engine": { "id": "codex", "caps": { "turnTokens": 5000, "turnCostUsd": 1.5 }, "resume_after_limit": true },
        "prompt": "hi",
    });
    let options = RunnerOptions::of("run-1", &body);
    assert_eq!(options.caps.turn_tokens, Some(5000));
    assert_eq!(options.caps.turn_cost_usd, Some(1.5));
    assert!(options.waker.is_some());
    let plain = RunnerOptions::of("run-1", &json!({ "engine": { "id": "codex" } }));
    assert!(plain.caps.is_empty());
    assert!(plain.waker.is_none());
}

#[test]
fn a_thread_run_never_resumes_itself_after_a_limit() {
    let body = json!({
        "engine": { "id": "claude", "resume_after_limit": true },
        "conversation_id": "thread-1",
        "agent_memory": { "space_id": "space-1", "conversation_id": "channel-1" },
    });
    assert!(RunnerOptions::of("run-1", &body).waker.is_none());
    let again = json!({ "engine": { "id": "claude", "resume_after_limit": true }, "resumed_from": "run-0" });
    assert!(RunnerOptions::of("run-1", &again).waker.is_none());
}

#[test]
fn the_resumed_turn_says_why_it_starts() {
    let body = resume_body(
        "run-1",
        json!({ "prompt": "write it", "attachments": [{ "name": "a.png" }], "engine": { "id": "claude", "fresh": true } }),
    );
    assert_eq!(body["prompt"], RESUME_AFTER_LIMIT_PROMPT);
    assert_eq!(body["attachments"], json!([]));
    assert_eq!(body["engine"]["fresh"], false);
    assert_eq!(body["resumed_from"], "run-1");
}
