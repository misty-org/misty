use serde_json::{json, Value};

use super::super::tests::Chat;
use super::*;
use crate::engine::items::Item;

fn started(chat: &mut Chat) {
    chat.call("w", "Workflow", json!({ "script": "…" }));
    chat.hear(
        json!({ "type": "system", "subtype": "task_started", "task_id": "t",
        "tool_use_id": "w", "task_type": "local_workflow", "workflow_name": "review",
        "description": "Review the change" }),
    );
}

fn launch(chat: &mut Chat) {
    chat.result(
        "w",
        "Workflow launched",
        json!({ "taskType": "local_workflow", "runId": "r", "transcriptDir": "/home/projects/p" }),
    );
}

fn progress(chat: &mut Chat, entries: Value) {
    chat.hear(
        json!({ "type": "system", "subtype": "task_progress", "task_id": "t",
        "tool_use_id": "w", "workflow_progress": entries }),
    );
}

fn over(chat: &mut Chat, status: &str, entries: Value) {
    chat.hear(
        json!({ "type": "system", "subtype": "task_notification", "task_id": "t",
        "tool_use_id": "w", "status": status, "summary": "All done",
        "workflow_progress": entries }),
    );
}

fn phase(index: u64, title: &str) -> Value {
    json!({ "type": "workflow_phase", "index": index, "title": title })
}

fn member(index: u64, phase: u64, state: &str, more: Value) -> Value {
    let mut entry = json!({ "type": "workflow_agent", "index": index, "label": format!("m{index}"),
        "phaseIndex": phase, "state": state, "startedAt": 5, "agentId": format!("a{index}") });
    for (key, value) in more.as_object().unwrap() {
        entry[key] = value.clone();
    }
    entry
}

fn row(chat: &Chat, title: &str) -> Item {
    let rows = chat.of("subagent");
    let found = rows
        .iter()
        .find(|item| item.title.as_deref() == Some(title));
    found.unwrap_or_else(|| panic!("no {title}")).clone()
}

fn result(item: &Item) -> Option<&str> {
    match &item.body {
        ItemBody::Subagent { result, .. } => result.as_deref(),
        _ => None,
    }
}

fn says(chat: &mut Chat, agent: &str, line: Option<Value>) {
    let said = Said {
        workflow: "w".into(),
        index: 1,
        agent: agent.into(),
        line,
    };
    for effect in chat.state.member_said(&said, 1) {
        if let Effect::Out(output) = effect {
            chat.outputs.push(output);
        }
    }
}

#[test]
fn a_workflow_shows_its_phases_and_who_works_in_each() {
    let mut chat = Chat::new();
    started(&mut chat);
    launch(&mut chat);
    let run = row(&chat, "Workflow: review");
    assert_eq!(run.status, ItemStatus::Running);

    let scheduled = json!({ "type": "workflow_agent", "index": 2, "label": "m2",
        "phaseIndex": 1, "state": "start" });
    progress(
        &mut chat,
        json!([
            phase(1, "Look"),
            phase(2, "Check"),
            member(1, 1, "start", json!({ "promptPreview": "Find bugs" })),
            scheduled,
        ]),
    );
    let look = row(&chat, "Phase: Look");
    let first = row(&chat, "Look: m1");
    assert_eq!(look.parent_id.as_ref(), Some(&run.id));
    assert_eq!(first.parent_id.as_ref(), Some(&look.id));
    assert_eq!(first.status, ItemStatus::Running);
    assert_eq!(row(&chat, "Look: m2").status, ItemStatus::Pending);
    assert_eq!(look.status, ItemStatus::Running);
    assert_eq!(row(&chat, "Phase: Check").status, ItemStatus::Pending);

    // The turn ends, and the workflow goes on where it stands.
    chat.done();
    assert_eq!(row(&chat, "Workflow: review").status, ItemStatus::Running);
    assert_eq!(row(&chat, "Look: m1").status, ItemStatus::Running);
    progress(
        &mut chat,
        json!([
            member(1, 1, "done", json!({ "resultPreview": "Two" })),
            member(2, 1, "error", json!({})),
            member(3, 2, "start", json!({})),
        ]),
    );
    assert_eq!(result(&row(&chat, "Look: m1")), Some("Two"));
    assert_eq!(row(&chat, "Look: m2").status, ItemStatus::Failed);
    assert_eq!(row(&chat, "Phase: Look").status, ItemStatus::Completed);
    let third = row(&chat, "Check: m3");
    assert_eq!(
        (third.status, &third.turn_id),
        (ItemStatus::Running, &run.turn_id)
    );

    over(&mut chat, "completed", json!([]));
    assert!(chat
        .of("subagent")
        .iter()
        .all(|item| item.status.is_terminal()));
    assert_eq!(result(&row(&chat, "Workflow: review")), Some("All done"));
}

#[test]
fn late_news_changes_nothing_and_another_try_starts_over() {
    let mut chat = Chat::new();
    started(&mut chat);
    progress(
        &mut chat,
        json!([phase(1, "Look"), member(1, 1, "error", json!({}))]),
    );
    progress(&mut chat, json!([member(1, 1, "start", json!({}))]));
    assert_eq!(row(&chat, "Look: m1").status, ItemStatus::Failed);
    let again = json!({ "attempt": 2, "agentId": "b1" });
    progress(&mut chat, json!([member(1, 1, "start", again)]));
    let first = row(&chat, "Look: m1");
    assert_eq!(
        (first.status, first.completed_at_ms),
        (ItemStatus::Running, None)
    );
    progress(
        &mut chat,
        json!([member(1, 1, "done", json!({ "attempt": 1 }))]),
    );
    assert_eq!(row(&chat, "Look: m1").status, ItemStatus::Running);
}

#[test]
fn a_stopped_workflow_s_helpers_did_not_fail() {
    let mut chat = Chat::new();
    started(&mut chat);
    launch(&mut chat);
    progress(
        &mut chat,
        json!([
            phase(1, "Look"),
            member(1, 1, "error", json!({})),
            member(2, 1, "start", json!({}))
        ]),
    );
    over(
        &mut chat,
        "stopped",
        json!([
            member(1, 1, "error", json!({})),
            member(2, 1, "error", json!({}))
        ]),
    );
    assert_eq!(row(&chat, "Look: m1").status, ItemStatus::Failed);
    assert_eq!(row(&chat, "Look: m2").status, ItemStatus::Cancelled);
    assert_eq!(row(&chat, "Phase: Look").status, ItemStatus::Cancelled);
    assert_eq!(row(&chat, "Workflow: review").status, ItemStatus::Cancelled);
}

#[test]
fn what_a_helper_says_is_shown_inside_it() {
    let mut chat = Chat::new();
    started(&mut chat);
    progress(
        &mut chat,
        json!([phase(1, "Look"), member(1, 1, "start", json!({}))]),
    );
    assert!(chat.asked.is_empty());
    launch(&mut chat);
    let stop = match &chat.asked[..] {
        [Effect::Read(wanted)] => {
            assert_eq!((wanted.index, wanted.agent.as_str()), (1, "a1"));
            Arc::clone(&wanted.stop)
        }
        other => panic!("{other:?}"),
    };
    chat.done();

    let words = |id: &str, block: Value, stop: Value| {
        json!({ "type": "assistant", "uuid": id, "message": { "id": id, "stop_reason": stop,
            "content": [block] } })
    };
    let call =
        json!({ "type": "tool_use", "id": "c", "name": "Bash", "input": { "command": "ls" } });
    says(&mut chat, "a1", Some(words("1", call, json!("tool_use"))));
    let helper = row(&chat, "Look: m1").id;
    let command = chat.of("command").remove(0);
    assert_eq!(command.parent_id.as_ref(), Some(&helper));

    progress(
        &mut chat,
        json!([member(1, 1, "done", json!({ "resultPreview": "Tw" }))]),
    );
    assert!(stop.load(Ordering::SeqCst));
    let answer = json!({ "type": "text", "text": "Two bugs" });
    says(&mut chat, "a1", Some(words("2", answer, json!("end_turn"))));
    assert_eq!(result(&row(&chat, "Look: m1")), Some("Two bugs"));
    says(&mut chat, "someone", None);
    assert_eq!(chat.of("command")[0].status, ItemStatus::Running);
    says(&mut chat, "a1", None);
    assert_eq!(chat.of("command")[0].status, ItemStatus::Completed);
}

#[test]
fn a_workflow_that_never_started_failed() {
    let mut chat = Chat::new();
    started(&mut chat);
    chat.hear(json!({ "type": "user", "message": { "content": [
        { "type": "tool_result", "tool_use_id": "w", "is_error": true, "content": "Bad script" },
    ] } }));
    let run = row(&chat, "Workflow: review");
    assert_eq!(
        (run.status, result(&run)),
        (ItemStatus::Failed, Some("Bad script"))
    );
}
