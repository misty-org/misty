use serde_json::{json, Value};

use super::*;
use crate::engine::items::ItemStatus;
use crate::engine::providers::antigravity::watch::{Desk, News, Order, DESK};

const ROOT: &str = "11111111-1111-4111-8111-111111111111";
const CHILD_A: &str = "22222222-2222-4222-8222-222222222222";
const CHILD_B: &str = "33333333-3333-4333-8333-333333333333";

fn with_desk(
    root: &str,
) -> (
    Speech,
    tokio::sync::mpsc::UnboundedReceiver<Order>,
    std::sync::Arc<std::sync::Mutex<Vec<News>>>,
) {
    let (desk, orders, news) = Desk::on_its_own(root);
    let speech = Speech {
        desk: Some(desk),
        ..Speech::default()
    };
    (speech, orders, news)
}

fn session_update(session: &str, update: Value) -> Value {
    json!({ "sessionId": session, "update": update })
}

fn drain_orders(orders: &mut tokio::sync::mpsc::UnboundedReceiver<Order>) -> Vec<Order> {
    let mut out = Vec::new();
    while let Ok(order) = orders.try_recv() {
        out.push(order);
    }
    out
}

#[test]
fn update_steps_tool_call_becomes_a_plan_update() {
    let mut speech = Speech::default();
    speech.begin_turn();
    let told = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "tool_call",
                "toolCallId": "call-steps",
                "kind": "other",
                "title": "Run update_steps",
                "rawInput": {
                    "steps": [
                        { "title": "Read files", "status": "done" },
                        { "title": "Edit code", "status": "in_progress" },
                        { "title": "Check build" }
                    ]
                }
            }),
        ),
    );
    assert_eq!(told.len(), 1);
    let Told::Update { update, .. } = &told[0] else {
        panic!("expected plan update");
    };
    assert_eq!(update["sessionUpdate"], "plan");
    assert_eq!(
        update["entries"],
        json!([
            { "content": "Read files", "status": "completed" },
            { "content": "Edit code", "status": "in_progress" },
            { "content": "Check build", "status": "pending" }
        ])
    );

    // Follow-up completion without steps emits nothing.
    let done = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": "call-steps",
                "status": "completed"
            }),
        ),
    );
    assert!(done.is_empty());
}

#[test]
fn client_view_file_repairs_served_reads_and_suppresses_spurious_failure() {
    let mut speech = Speech::default();
    speech.begin_turn();

    // Case 1: file asked before tool_call arrives (early)
    assert_eq!(speech.file_asked("/repo/a.rs", true), None);
    let told = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "tool_call",
                "toolCallId": "read-1",
                "kind": "read",
                "title": "Running client_view_file",
                "status": "in_progress",
                "locations": [{ "path": "/repo/a.rs" }]
            }),
        ),
    );
    let Told::Update { update, .. } = &told[0] else {
        panic!("expected update");
    };
    assert_eq!(update["status"], "completed");

    // Case 2: tool_call arrives first, then file_asked marks it served, then Antigravity fails it
    let _ = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "tool_call",
                "toolCallId": "read-2",
                "kind": "read",
                "title": "Run client_view_file?",
                "status": "in_progress",
                "rawInput": { "absolute_path": "/repo/b.rs" }
            }),
        ),
    );
    assert_eq!(
        speech.file_asked("/repo/b.rs", true).as_deref(),
        Some("read-2")
    );
    let failed = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": "read-2",
                "status": "failed",
                "rawOutput": "another step failed"
            }),
        ),
    );
    let Told::Update { update, .. } = &failed[0] else {
        panic!("expected repaired update");
    };
    assert_eq!(update["status"], "completed");
    assert!(update.get("rawOutput").is_none());
}

#[test]
fn single_helper_launch_detaches_and_routes_live_child_updates_without_file_duplicates() {
    let (mut speech, mut orders, news) = with_desk(ROOT);
    speech.begin_turn();

    let started = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "tool_call",
                "toolCallId": "launch-1",
                "kind": "other",
                "title": "Running invoke_subagent",
                "status": "in_progress",
                "rawInput": { "Role": "Reviewer", "Prompt": "Audit auth" }
            }),
        ),
    );
    assert_eq!(started.len(), 1);
    let sent = drain_orders(&mut orders);
    assert!(
        matches!(&sent[0], Order::Launch(workers) if workers.len() == 1 && workers[0].native == "launch-1" && workers[0].role == "Reviewer")
    );

    // Launch completes with conversationId -> detached with _meta.misty.goesOn and linked immediately.
    let detached = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": "launch-1",
                "status": "completed",
                "rawOutput": format!(
                    "Created the following subagents:\n{{\"conversationId\":\"{CHILD_A}\"}}"
                )
            }),
        ),
    );
    let Told::Update { update, .. } = &detached[0] else {
        panic!("expected update");
    };
    assert_eq!(update["_meta"]["misty"]["goesOn"], true);
    let sent = drain_orders(&mut orders);
    assert!(sent
        .iter()
        .any(|o| matches!(o, Order::Detached(n) if n == "launch-1")));
    assert!(sent.iter().any(
        |o| matches!(o, Order::Child { native, child } if native == "launch-1" && child == CHILD_A)
    ));

    // Live child tool update routed by `<uuid>:<call>` maps to helper:launch-1 and marks child as live.
    let live = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "tool_call",
                "toolCallId": format!("{CHILD_A}:tool-1"),
                "kind": "read",
                "title": "Read lib.rs",
                "status": "in_progress"
            }),
        ),
    );
    let Told::Update { session, .. } = &live[0] else {
        panic!("expected routed update");
    };
    assert_eq!(session.as_deref(), Some("helper:launch-1"));

    // Because CHILD_A sent live tools, a file-sourced tool_call for launch-1 is suppressed,
    // while a file-sourced agent_message and News::Ended still come through.
    news.lock().unwrap().extend([
        News::Step {
            native: "launch-1".to_owned(),
            update: json!({
                "sessionUpdate": "tool_call",
                "toolCallId": format!("{CHILD_A}:s1.0"),
                "kind": "read",
                "status": "in_progress"
            }),
        },
        News::Step {
            native: "launch-1".to_owned(),
            update: json!({
                "sessionUpdate": "agent_message",
                "content": { "type": "text", "text": "Looks clean." }
            }),
        },
        News::Ended {
            native: "launch-1".to_owned(),
            status: ItemStatus::Completed,
            answer: Some("Looks clean.".to_owned()),
        },
    ]);
    let from_desk = speech.read(DESK, &Value::Null);
    assert_eq!(from_desk.len(), 2);
    assert!(matches!(
        &from_desk[0],
        Told::Update { session: Some(s), update, .. }
            if s == "helper:launch-1" && update["sessionUpdate"] == "agent_message"
    ));
    assert!(matches!(
        &from_desk[1],
        Told::Ended { session, status: ItemStatus::Completed, answer: Some(a) }
            if session == "helper:launch-1" && a == "Looks clean."
    ));
}

#[test]
fn multi_helper_swarm_add_splits_into_synthetic_child_calls_and_detaches_each() {
    let (mut speech, mut orders, _news) = with_desk(ROOT);
    speech.begin_turn();

    let started = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "tool_call",
                "toolCallId": "swarm-call",
                "kind": "other",
                "title": "Running swarm",
                "status": "in_progress",
                "rawInput": {
                    "action": "add",
                    "name": "worker",
                    "brief": "Fix lint",
                    "tasks": ["crate-a", "crate-b"]
                }
            }),
        ),
    );
    // Parent call + 2 synthetic child calls (#1 and #2).
    assert_eq!(started.len(), 3);
    let ids: Vec<&str> = started
        .iter()
        .filter_map(|t| match t {
            Told::Update { update, .. } => update["toolCallId"].as_str(),
            _ => None,
        })
        .collect();
    assert_eq!(ids, ["swarm-call", "swarm-call#1", "swarm-call#2"]);

    let sent = drain_orders(&mut orders);
    let Order::Launch(workers) = &sent[0] else {
        panic!("expected Launch order");
    };
    assert_eq!(workers.len(), 2);
    assert_eq!(workers[0].name.as_deref(), Some("worker-1"));
    assert_eq!(workers[1].name.as_deref(), Some("worker-2"));

    // Completing swarm add detaches both synthetic calls (even with non-JSON stdout).
    let done = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": "swarm-call",
                "status": "completed",
                "rawOutput": format!(
                    "Created the following subagents:\n{{\"conversationId\":\"{CHILD_A}\"}}\n{{\"conversationId\":\"{CHILD_B}\"}}"
                )
            }),
        ),
    );
    assert_eq!(done.len(), 3);
    for child_update in &done[1..] {
        let Told::Update { update, .. } = child_update else {
            panic!("expected synthetic child update");
        };
        assert_eq!(update["_meta"]["misty"]["goesOn"], true);
    }
    let sent = drain_orders(&mut orders);
    assert!(sent
        .iter()
        .any(|o| matches!(o, Order::Child { native, child } if native == "swarm-call#1" && child == CHILD_A)));
    assert!(sent
        .iter()
        .any(|o| matches!(o, Order::Child { native, child } if native == "swarm-call#2" && child == CHILD_B)));
}

#[test]
fn background_command_stays_in_progress_until_desk_reports_completion() {
    let (mut speech, mut orders, news) = with_desk(ROOT);
    speech.begin_turn();

    let _ = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "tool_call",
                "toolCallId": "cmd-1",
                "kind": "execute",
                "status": "in_progress",
                "rawInput": { "CommandLine": "cargo build" }
            }),
        ),
    );
    let sent = drain_orders(&mut orders);
    assert!(matches!(
        &sent[0],
        Order::Command { native, line } if native == "cmd-1" && line == "cargo build"
    ));

    // Antigravity marks the tool completed when moving it to a background task.
    // Speech must keep it in_progress and clear the misleading background-task text.
    let bg = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": "cmd-1",
                "status": "completed",
                "rawOutput": "Tool is running as a background task with task id: task-42",
                "content": [{ "type": "content", "content": { "type": "text", "text": "Tool is running as a background task with task id: task-42" } }]
            }),
        ),
    );
    let Told::Update { update, .. } = &bg[0] else {
        panic!("expected command update");
    };
    assert_eq!(update["status"], "in_progress");
    assert!(update["rawOutput"].is_null());
    assert_eq!(update["content"], json!([]));
    let sent = drain_orders(&mut orders);
    assert!(sent.iter().any(
        |o| matches!(o, Order::Task { native, task } if native == "cmd-1" && task == "task-42")
    ));

    // Daemon commands are ignored by background tracking.
    let _ = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "tool_call",
                "toolCallId": "cmd-daemon",
                "kind": "execute",
                "status": "in_progress",
                "rawInput": { "CommandLine": "npm run dev", "IsDaemon": true }
            }),
        ),
    );
    assert!(drain_orders(&mut orders).is_empty());

    // When the desk reports completion of cmd-1, Speech emits the update and removes it from tracking.
    news.lock().unwrap().push(News::Command(json!({
        "sessionUpdate": "tool_call_update",
        "toolCallId": "cmd-1",
        "status": "completed",
        "rawOutput": { "stdout": "Finished\nCommand exited with code 0.", "exitCode": 0 }
    })));
    let finished = speech.read(DESK, &Value::Null);
    assert_eq!(finished.len(), 1);
    let Told::Update { update, .. } = &finished[0] else {
        panic!("expected command completion");
    };
    assert_eq!(update["toolCallId"], "cmd-1");
    assert_eq!(update["status"], "completed");

    // Duplicate News::Command for already-removed command is ignored.
    news.lock().unwrap().push(News::Command(json!({
        "sessionUpdate": "tool_call_update",
        "toolCallId": "cmd-1",
        "status": "completed"
    })));
    assert!(speech.read(DESK, &Value::Null).is_empty());
}

#[test]
fn edit_line_placement_is_preserved_across_null_and_object_meta_updates() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("demo.txt");
    std::fs::write(&file, "alpha\nbeta\ngamma\n").unwrap();

    let mut speech = Speech::default();
    speech.begin_turn();

    let first = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "tool_call",
                "toolCallId": "edit-1",
                "kind": "edit",
                "status": "in_progress",
                "rawInput": {
                    "TargetFile": file.to_str().unwrap(),
                    "TargetContent": "beta",
                    "ReplacementContent": "BETA"
                }
            }),
        ),
    );
    let Told::Update { update, .. } = &first[0] else {
        panic!("expected edit update");
    };
    assert_eq!(update["_meta"]["misty"]["lines"], json!([2]));

    // Subsequent update with `_meta: null` must keep `_meta.misty.lines`.
    let second = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": "edit-1",
                "status": "completed",
                "_meta": null
            }),
        ),
    );
    let Told::Update { update, .. } = &second[0] else {
        panic!("expected edit completion");
    };
    assert_eq!(update["_meta"]["misty"]["lines"], json!([2]));
}

#[test]
fn notices_classify_retry_and_provisional_failures_and_clear_on_progress() {
    let mut speech = Speech::default();
    speech.begin_turn();

    // Retry line becomes Told::Retry with incrementing attempt count.
    let retry = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "agent_message_chunk",
                "messageId": "m1",
                "content": { "type": "text", "text": "\n\u{26a0} Model produced invalid output.\n" }
            }),
        ),
    );
    assert!(matches!(
        &retry[0],
        Told::Retry { retry, .. } if retry.attempt == 1
    ));

    // Framed failure during an asked turn is held as provisional failure (no chunk emitted).
    let held = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "agent_message_chunk",
                "messageId": "m2",
                "content": {
                    "type": "text",
                    "text": "\n\u{26a0} There was a network issue connecting to the server, please try again.\n"
                }
            }),
        ),
    );
    assert!(held.is_empty());

    // Normal text afterwards clears the provisional failure.
    let _ = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "agent_message_chunk",
                "messageId": "m3",
                "content": { "type": "text", "text": "Recovered!" }
            }),
        ),
    );
    assert!(speech.failed().is_none());

    // Quota notice with no following text stays available via failed().
    let quota = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": "\u{26a0} Individual quota reached for this model." }
            }),
        ),
    );
    assert!(quota.is_empty());
    let failure = speech.failed().expect("expected quota failure");
    assert_eq!(failure.class, FailureClass::UsageLimit);
    assert_eq!(failure.code.as_deref(), Some("QUOTA_EXHAUSTED"));

    // Verify account notice maps to SignInNeeded with VALIDATION_REQUIRED.
    let _ = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({
                "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": "\u{26a0} Verification Required" }
            }),
        ),
    );
    let verify = speech.failed().expect("expected verification failure");
    assert_eq!(verify.class, FailureClass::SignInNeeded);
    assert_eq!(verify.code.as_deref(), Some("VALIDATION_REQUIRED"));
}

#[test]
fn desk_idle_emits_failed_working_idle_and_model_updates_config() {
    let (mut speech, mut orders, news) = with_desk(ROOT);
    speech.begin_turn();

    // usage_update signals Order::Replied.
    let _ = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({ "sessionUpdate": "usage_update", "used": 100 }),
        ),
    );
    let sent = drain_orders(&mut orders);
    assert!(matches!(&sent[0], Order::Replied));

    // Desk reports News::Idle with an error string + News::Model.
    news.lock().unwrap().extend([
        News::Model("gemini-3.8-pro".to_owned()),
        News::Idle(Some(
            "Error 429, Message: quota exceeded for model, Status: RESOURCE_EXHAUSTED".to_owned(),
        )),
    ]);
    let told = speech.read(DESK, &Value::Null);
    assert_eq!(told.len(), 4);
    assert!(matches!(
        &told[0],
        Told::Update { update, .. }
            if update["sessionUpdate"] == "config_option_update"
                && update["configOptions"][0]["currentValue"] == "gemini-3.8-pro"
    ));
    assert!(matches!(
        &told[1],
        Told::Failed(failure) if failure.class == FailureClass::UsageLimit
    ));
    assert!(matches!(&told[2], Told::Working));
    assert!(matches!(&told[3], Told::Idle));

    // Clean idle (no error) emits only Working + Idle.
    speech.begin_turn();
    let _ = speech.read(
        "session/update",
        &session_update(
            ROOT,
            json!({ "sessionUpdate": "usage_update", "used": 200 }),
        ),
    );
    news.lock().unwrap().push(News::Idle(None));
    let clean = speech.read(DESK, &Value::Null);
    assert_eq!(clean.len(), 2);
    assert!(matches!(&clean[0], Told::Working));
    assert!(matches!(&clean[1], Told::Idle));
}
