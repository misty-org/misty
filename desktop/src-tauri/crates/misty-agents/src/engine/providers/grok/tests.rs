#![allow(
    clippy::disallowed_methods,
    reason = "tests make a throwaway Grok home"
)]
use super::*;
use crate::engine::items::ItemStatus;
use crate::engine::providers::acp::dialect::Told;

#[test]
fn exit_requests_are_read_with_or_without_the_extension_mark() {
    assert!(is_exit_plan("_x.ai/exit_plan_mode"));
    assert!(is_exit_plan("x.ai/exit_plan_mode"));
    assert!(!is_exit_plan(ASK_METHOD));
}

#[test]
fn launch_puts_misty_s_own_rules_before_the_agent_command() {
    let extra: Vec<OsString> = vec!["--deny".into(), "Read(/x/**)".into()];
    let args: Vec<String> = args(true, Some("grok-4.7"), Some("high"), &extra)
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        args,
        [
            "--deny",
            "Read(/x/**)",
            "agent",
            "--no-leader",
            "--always-approve",
            "-m",
            "grok-4.7",
            "--effort",
            "high",
            "stdio"
        ]
    );
    assert!(env(true)
        .iter()
        .any(|(key, value)| key == "GROK_SANDBOX" && value == "workspace"));
    assert!(!env(false).iter().any(|(key, _)| key == "GROK_SANDBOX"));
}

#[test]
fn questions_keep_their_labels_and_answers_are_checked() {
    let questions = questions(&json!({ "questions": [
        { "question": "Which?", "options": [{ "label": "A", "description": "first" }], "multiSelect": true },
    ]}));
    assert_eq!(questions[0].header.as_deref(), Some("Q1"));
    assert!(questions[0].multiple);
    assert_eq!(
        questions[0].options[0].description.as_deref(),
        Some("first")
    );
    let asked = json!([{ "question": "Which?", "options": ["A"], "multiple": true }]);
    assert!(question_answer(&asked, Some(&json!({ "Which?": 3 }))).is_err());
    assert_eq!(
        question_answer(&asked, None).unwrap(),
        json!({ "outcome": "cancelled" })
    );
    assert_eq!(
        question_answer(&asked, Some(&json!({ "Which?": ["A", "both"] }))).unwrap(),
        json!({
            "outcome": "accepted",
            "answers": { "Which?": ["A"] },
            "annotations": { "Which?": { "notes": "both" } },
        })
    );
}

#[test]
fn an_empty_plan_still_opens_a_card() {
    let (plan, native) = plan_of(&json!({ "planContent": "  " }), "r");
    assert_eq!(plan, NO_PLAN);
    assert_eq!(native, "r");
}

#[test]
fn saved_plan_state_is_read_from_grok_s_own_flag_only() {
    let home = tempfile::tempdir().unwrap();
    let session = home.path().join("sessions/folder/s1");
    std::fs::create_dir_all(&session).unwrap();
    std::fs::write(session.join("plan_mode.json"), r#"{"active": true}"#).unwrap();
    assert!(saved_plan_on(home.path(), "s1"));
    assert!(!saved_plan_on(home.path(), "s2"));
    assert!(!saved_plan_on(home.path(), "../s1"));
    assert_eq!(
        super::home(&[("HOME".into(), "/h".into())]),
        Some(PathBuf::from("/h/.grok"))
    );
}

fn told(events: &mut events::Events, method: &str, update: Value) -> Vec<Told> {
    events.read(method, &json!({ "sessionId": "main", "update": update }))
}

#[test]
fn a_command_in_the_background_runs_until_grok_says_it_is_over() {
    let mut events = events::Events::default();
    let started = told(
        &mut events,
        "session/update",
        json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "completed",
            "rawOutput": { "type": "BackgroundTaskStarted", "task_id": "t1", "status": "running" } }),
    );
    let [Told::Update { update, .. }] = &started[..] else {
        panic!("{started:?}");
    };
    assert_eq!(update["status"], "in_progress");
    let over = told(
        &mut events,
        "x.ai/task_completed",
        json!({ "sessionUpdate": "task_completed",
            "task_snapshot": { "task_id": "t1", "exit_code": 0, "signal": null, "output": "ok" } }),
    );
    let [Told::Update { update, .. }] = &over[..] else {
        panic!("{over:?}");
    };
    assert_eq!(update["toolCallId"], "c1");
    assert_eq!(update["status"], "completed");
    assert_eq!(update["rawOutput"]["stdout"], "ok");
}

#[test]
fn a_helper_has_its_own_session_and_only_its_answer_is_shown() {
    let mut events = events::Events::default();
    let method = "x.ai/session_notification";
    told(
        &mut events,
        method,
        json!({ "sessionUpdate": "subagent_spawned", "subagent_id": "s1", "child_session_id": "s1" }),
    );
    let over = told(
        &mut events,
        method,
        json!({ "sessionUpdate": "subagent_finished", "subagent_id": "s1", "status": "completed",
            "output": "4\n\n<subagent_meta>id=s1</subagent_meta>" }),
    );
    let [Told::Ended {
        session,
        answer,
        status,
    }] = &over[..]
    else {
        panic!("{over:?}");
    };
    assert_eq!(session, "s1");
    assert_eq!(answer.as_deref(), Some("4"));
    assert_eq!(*status, ItemStatus::Completed);
}

#[test]
fn a_helper_grok_waits_for_is_not_in_the_background() {
    assert!(!subagent_in_background(
        &json!({ "background": false }),
        &Value::Null
    ));
    assert!(!subagent_in_background(
        &Value::Null,
        &json!({ "subagentBackground": false })
    ));
    assert!(subagent_in_background(&Value::Null, &Value::Null));
}
