use serde_json::{json, Value};

use super::{changes_steps, Steps};
use crate::engine::items::TodoStatus::{self, Completed, Pending, Running};

fn shown(steps: &Steps) -> Vec<(&str, TodoStatus)> {
    steps
        .list()
        .iter()
        .map(|step| (step.text.as_str(), step.status))
        .collect()
}

#[test]
fn tasks_are_added_changed_and_deleted() {
    let mut steps = Steps::default();
    let made = json!({ "task": { "id": "1", "subject": "Find the bug" } });
    assert!(steps.apply("TaskCreate", &json!({ "subject": "Find the bug" }), &made));
    // A helper's result has only words.
    assert!(steps.apply(
        "TaskCreate",
        &json!({ "subject": "Fix it" }),
        &json!("Task #2 created successfully: Fix it"),
    ));
    assert!(steps.apply(
        "TaskUpdate",
        &json!({ "taskId": "1", "status": "in_progress" }),
        &json!({ "success": true, "taskId": "1" }),
    ));
    assert_eq!(
        shown(&steps),
        [("Find the bug", Running), ("Fix it", Pending)]
    );
    assert!(steps.apply(
        "TaskUpdate",
        &json!({ "taskId": "2", "status": "deleted" }),
        &json!("Updated task #2 deleted"),
    ));
    assert_eq!(shown(&steps), [("Find the bug", Running)]);
}

#[test]
fn a_refused_change_leaves_the_list_alone() {
    let mut steps = Steps::default();
    steps.apply(
        "TaskCreate",
        &Value::Null,
        &json!("Task #1 created successfully: One"),
    );
    let input = json!({ "taskId": "1", "status": "completed" });
    assert!(!steps.apply("TaskUpdate", &input, &json!({ "success": false })));
    assert!(!steps.apply("TaskUpdate", &input, &json!("Task not found")));
    assert_eq!(shown(&steps), [("One", Pending)]);
}

#[test]
fn the_desktop_list_moves_on_and_is_checked_off() {
    let plan = "mcp__ccd_turn__update_plan";
    let mut steps = Steps::default();
    assert!(steps.apply(
        plan,
        &json!({ "intro": "I'm fixing it.", "items": [
            { "content": "Look", "status": "in_progress" },
            { "content": "Fix", "status": "pending" },
            { "content": "Try", "status": "pending" },
        ] }),
        &json!("Plan shown (3 steps)."),
    ));
    assert_eq!(steps.head(), Some("I'm fixing it."));
    assert!(steps.apply(plan, &json!({ "advance": true }), &Value::Null));
    assert_eq!(
        shown(&steps),
        [("Look", Completed), ("Fix", Running), ("Try", Pending)]
    );
    assert!(steps.apply(plan, &json!({ "done": [2], "start": 3 }), &Value::Null));
    assert_eq!(
        shown(&steps),
        [("Look", Completed), ("Fix", Completed), ("Try", Running)]
    );
    assert!(steps.apply("mcp__ccd_turn__wrap_up", &json!({}), &Value::Null));
    assert!(steps.list().iter().all(|step| step.status == Completed));
}

#[test]
fn only_calls_about_steps_count() {
    assert!(changes_steps("TaskUpdate"));
    assert!(!changes_steps("Task"));
    assert!(!changes_steps("TaskStop"));
}
