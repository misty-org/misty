use serde_json::{json, Value};

use super::*;

fn call(name: &str, id: &str, args: Value, patch: bool, result: Option<Value>) -> EngineEvent {
    EngineEvent::Message {
        role: "tool".into(),
        text: name.into(),
        path: None,
        todos: None,
        args: Some(args),
        result,
        patch,
        tool_call_id: Some(id.into()),
    }
}

fn shape(out: &[EngineEvent]) -> Vec<Value> {
    out.iter()
        .map(|event| match event {
            EngineEvent::Helper(helper) => serde_json::to_value(helper).unwrap(),
            EngineEvent::Message { text, .. } => json!({ "tool": text }),
            other => json!({ "other": format!("{other:?}") }),
        })
        .collect()
}

#[test]
fn an_agent_tool_starts_a_helper_right_after_its_call_and_ends_it_with_its_result() {
    let helpers = Helpers::default();
    let mut out = vec![
        call("Bash", "b1", json!({ "command": "ls" }), false, None),
        call(
            "Task",
            "t1",
            json!({ "description": "Scan the repo\nmore" }),
            false,
            None,
        ),
    ];
    helpers.follow_tools(&mut out, 0);
    let seen = shape(&out);
    assert_eq!(seen.len(), 3);
    assert_eq!(seen[1], json!({ "tool": "Task" }));
    assert_eq!(seen[2]["phase"], "started");
    assert_eq!(seen[2]["id"], "t1");
    assert_eq!(seen[2]["kind"], "agent");
    assert_eq!(seen[2]["title"], "Scan the repo");

    let mut out = vec![call(
        "Agent",
        "t1",
        json!({}),
        true,
        Some(json!({ "content": "Found 3 files" })),
    )];
    helpers.follow_tools(&mut out, 0);
    let seen = shape(&out);
    assert_eq!(seen[1]["phase"], "ended");
    assert_eq!(seen[1]["state"], "done");
    assert_eq!(seen[1]["summary"], "Found 3 files");

    let mut out = vec![call(
        "Task",
        "t2",
        json!({}),
        true,
        Some(json!({ "is_error": true, "content": "boom" })),
    )];
    helpers.follow_tools(&mut out, 0);
    assert_eq!(shape(&out)[1]["state"], "failed");
}

#[test]
fn only_agent_tools_with_an_id_after_the_start_are_followed() {
    let helpers = Helpers::default();
    let mut out = vec![
        call("Task", "early", json!({ "description": "x" }), false, None),
        call("Read", "r1", json!({}), false, None),
        EngineEvent::Message {
            role: "tool".into(),
            text: "Task".into(),
            path: None,
            todos: None,
            args: None,
            result: None,
            patch: false,
            tool_call_id: None,
        },
        call("Task", "late", json!({}), true, None),
    ];
    helpers.follow_tools(&mut out, 1);
    assert_eq!(out.len(), 4, "{:?}", shape(&out));

    let mut out = vec![call(
        "Task",
        "late",
        json!({ "prompt": "Keep going" }),
        true,
        None,
    )];
    helpers.follow_tools(&mut out, 0);
    let seen = shape(&out);
    assert_eq!(seen[1]["phase"], "updated");
    assert_eq!(seen[1]["state"], "working");
    assert_eq!(seen[1]["title"], "Keep going");
}

#[test]
fn a_background_agent_keeps_working_after_its_call_returns_until_its_task_ends() {
    let helpers = Helpers::default();
    let mut out = vec![call(
        "Task",
        "bg",
        json!({ "description": "Watch CI", "run_in_background": true }),
        false,
        None,
    )];
    helpers.follow_tools(&mut out, 0);
    let mut out = vec![call(
        "Task",
        "bg",
        json!({}),
        true,
        Some(json!("Started in the background")),
    )];
    helpers.follow_tools(&mut out, 0);
    let seen = shape(&out);
    assert_eq!(seen[1]["phase"], "updated");
    assert_eq!(seen[1]["state"], "working");

    let mut out = Vec::new();
    helpers.follow_task(
        "task_notification",
        &json!({ "tool_use_id": "bg", "status": "completed", "summary": "CI is green" }),
        &mut out,
    );
    let seen = shape(&out);
    assert_eq!(seen[0]["phase"], "ended");
    assert_eq!(seen[0]["state"], "done");
    assert_eq!(seen[0]["summary"], "CI is green");

    let mut out = vec![call("Task", "bg", json!({}), true, Some(json!("late")))];
    helpers.follow_tools(&mut out, 0);
    assert_eq!(
        shape(&out)[1]["phase"],
        "ended",
        "forgotten once its task ended"
    );
}

#[test]
fn a_task_s_events_follow_the_tool_that_started_it() {
    let helpers = Helpers::default();
    let mut out = Vec::new();
    helpers.follow_task(
        "task_started",
        &json!({ "task_id": "k1", "tool_use_id": "tool-9", "description": "Review" }),
        &mut out,
    );
    helpers.follow_task(
        "task_progress",
        &json!({ "task_id": "k1", "prompt": "Reading files" }),
        &mut out,
    );
    helpers.follow_task(
        "task_updated",
        &json!({ "task_id": "k1", "patch": { "status": "running" } }),
        &mut out,
    );
    helpers.follow_task(
        "task_updated",
        &json!({ "task_id": "k1", "patch": {} }),
        &mut out,
    );
    helpers.follow_task(
        "task_updated",
        &json!({ "task_id": "k1", "patch": { "status": "killed" } }),
        &mut out,
    );
    let seen = shape(&out);
    let phases: Vec<&str> = seen.iter().map(|h| h["phase"].as_str().unwrap()).collect();
    assert_eq!(phases, ["started", "updated", "updated", "ended"]);
    assert!(seen.iter().all(|h| h["id"] == "tool-9"));
    assert_eq!(seen[0]["kind"], "agent");
    assert_eq!(seen[1]["title"], "Reading files");
    assert_eq!(seen[3]["state"], "stopped");
}

#[test]
fn a_shell_task_is_a_task_and_its_ending_says_how_it_went() {
    let helpers = Helpers::default();
    let mut out = Vec::new();
    helpers.follow_task(
        "task_started",
        &json!({ "task_id": "sh1", "task_type": "local_bash", "description": "npm test" }),
        &mut out,
    );
    helpers.follow_task(
        "task_notification",
        &json!({ "task_id": "sh1", "status": "failed" }),
        &mut out,
    );
    helpers.follow_task(
        "task_notification",
        &json!({ "task_id": "sh2", "status": "error" }),
        &mut out,
    );
    helpers.follow_task(
        "task_notification",
        &json!({ "task_id": "sh3", "status": "cancelled" }),
        &mut out,
    );
    helpers.follow_task(
        "task_started",
        &json!({ "task_id": "ag", "task_type": "local_agent" }),
        &mut out,
    );
    helpers.follow_task("task_started", &json!({ "description": "no id" }), &mut out);
    helpers.follow_task("something_else", &json!({ "task_id": "sh1" }), &mut out);
    let seen = shape(&out);
    assert_eq!(seen.len(), 5);
    assert_eq!(seen[0]["kind"], "task");
    assert_eq!(seen[0]["id"], "sh1");
    assert_eq!(seen[1]["state"], "failed");
    assert_eq!(seen[2]["state"], "failed");
    assert_eq!(seen[3]["state"], "stopped");
    assert_eq!(seen[4]["kind"], "agent");
}

#[test]
fn a_plan_asks_for_review_with_the_answers_claude_expects() {
    assert!(plan_request("r1", &json!({})).is_none());
    assert!(plan_request("r1", &json!({ "plan": "   " })).is_none());
    let input = json!({ "plan": "\n## Ship the beta\n\n1. Fix the build" });
    let Some(EngineEvent::PlanReviewReady { record, context }) = plan_request("r1", &input) else {
        panic!("a plan to review");
    };
    assert_eq!(record.plan_id, "claude/r1");
    assert_eq!(record.native_plan_id.as_deref(), Some("r1"));
    assert_eq!(record.title, "Ship the beta");
    assert_eq!(record.content, "## Ship the beta\n\n1. Fix the build");
    assert_eq!(record.review_kind, PlanReviewKind::NativeRequest);
    assert_eq!(context["route"], "stdin");
    assert_eq!(context["contentHash"], record.content_hash);
    let approve = &context["frames"]["approve"];
    assert_eq!(approve["type"], "control_response");
    assert_eq!(approve["response"]["request_id"], "r1");
    assert_eq!(approve["response"]["response"]["behavior"], "allow");
    assert_eq!(approve["response"]["response"]["updatedInput"], input);
    let changes = &context["frames"]["changes"]["response"]["response"];
    assert_eq!(changes["behavior"], "deny");
    assert!(changes["message"]
        .as_str()
        .unwrap()
        .contains(crate::engines::PLAN_FEEDBACK_PLACEHOLDER));

    let Some(EngineEvent::PlanReviewReady { record, .. }) =
        plan_request("r2", &json!({ "plan": "####\n" }))
    else {
        panic!("a plan to review");
    };
    assert_eq!(record.title, "Claude Code plan");
}
