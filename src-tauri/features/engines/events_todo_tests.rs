use serde_json::{json, Value};

use super::*;

fn items(payload: &TodosPayload) -> Vec<(Option<&str>, &str, &str)> {
    payload
        .items
        .iter()
        .map(|item| {
            (
                item.id.as_deref(),
                item.content.as_str(),
                item.status.as_str(),
            )
        })
        .collect()
}

fn parsed(args: Value) -> TodosPayload {
    parse_todo_args(&args).unwrap_or_else(|| panic!("todos in {args}"))
}

#[test]
fn a_tool_that_runs_or_edits_something_is_never_a_todo_list() {
    for args in [
        json!({ "command": "ls", "todos": [] }),
        json!({ "file_path": "/a", "todos": [] }),
        json!({ "filePath": "/a", "todos": [] }),
        json!({ "pattern": "x", "todos": [] }),
        json!({}),
        json!({ "op": "shuffle" }),
    ] {
        assert!(parse_todo_args(&args).is_none(), "{args}");
    }
}

#[test]
fn a_whole_list_replaces_the_one_before_with_each_engine_s_words() {
    let payload = parsed(json!({ "todos": [
        { "content": "Read", "status": "completed", "id": "1" },
        { "text": "Write", "status": "in_progress", "taskId": "2" },
        { "title": "Test", "status": "blocked", "reason": "no CI" },
        { "task": "Ship", "status": "cancelled", "description": "later" },
        { "subject": "Tell", "status": "whatever", "phase": "End", "blocker": "x", "detail": "d" },
        { "content": "  " },
        { "status": "done" },
    ]}));
    assert!(payload.replace);
    assert_eq!(
        items(&payload),
        [
            (Some("1"), "Read", "complete"),
            (Some("2"), "Write", "active"),
            (None, "Test", "blocked"),
            (None, "Ship", "dropped"),
            (None, "Tell", "pending"),
        ]
    );
    assert_eq!(payload.items[2].reason.as_deref(), Some("no CI"));
    assert_eq!(payload.items[3].detail.as_deref(), Some("later"));
    assert_eq!(payload.items[4].phase.as_deref(), Some("End"));
    assert_eq!(payload.items[4].reason.as_deref(), Some("x"));
    assert_eq!(payload.items[4].detail.as_deref(), Some("d"));
}

#[test]
fn a_created_task_is_added_and_an_update_names_its_id() {
    let created = parsed(
        json!({ "subject": " Fix login ", "description": "the bug", "status": "in_progress" }),
    );
    assert!(!created.replace);
    assert_eq!(items(&created), [(None, "Fix login", "active")]);
    assert_eq!(created.items[0].detail.as_deref(), Some("the bug"));

    let updated = parsed(json!({ "taskId": "7", "status": "completed" }));
    assert_eq!(items(&updated), [(Some("7"), "", "complete")]);
    let renamed = parsed(json!({ "taskId": "7", "subject": "Fix logout", "detail": "d" }));
    assert_eq!(items(&renamed), [(Some("7"), "Fix logout", "")]);
    assert!(parse_todo_args(&json!({ "taskId": "7" })).is_none());
    assert!(parse_todo_args(&json!({ "taskId": "  ", "status": "done" })).is_none());
}

#[test]
fn a_phased_plan_is_built_and_changed_one_step_at_a_time() {
    let init = parsed(json!({ "op": "init", "list": [
        { "phase": "Build", "items": ["Compile", "Link"] },
        { "name": "Ship", "items": ["Upload", 3] },
    ]}));
    assert!(init.replace);
    assert_eq!(
        items(&init),
        [
            (None, "Compile", "pending"),
            (None, "Link", "pending"),
            (None, "Upload", "pending")
        ]
    );
    assert_eq!(init.items[2].phase.as_deref(), Some("Ship"));

    let appended = parsed(json!({ "op": "append", "items": ["Announce"] }));
    assert!(!appended.replace);
    assert_eq!(items(&appended), [(None, "Announce", "pending")]);
    let phased =
        parsed(json!({ "op": "append", "list": [{ "phase": "After", "items": ["Rest"] }] }));
    assert_eq!(phased.items[0].phase.as_deref(), Some("After"));

    for (op, status) in [
        ("start", "active"),
        ("done", "complete"),
        ("block", "blocked"),
        ("unblock", "pending"),
        ("drop", "dropped"),
    ] {
        let step = parsed(json!({ "op": op, "task": "Link", "phase": "Build",
            "blocker": "waiting", "i": "note" }));
        assert_eq!(items(&step), [(None, "Link", status)], "{op}");
        assert_eq!(step.items[0].reason.as_deref(), Some("waiting"));
        assert_eq!(step.items[0].detail.as_deref(), Some("note"));
    }
    assert!(parse_todo_args(&json!({ "op": "start" })).is_none());
    for op in ["rm", "clear"] {
        let cleared = parsed(json!({ "op": op }));
        assert!(cleared.replace && cleared.items.is_empty());
    }
}

#[test]
fn a_result_with_phases_is_the_whole_plan_for_any_tool() {
    let result = json!({ "details": { "phases": [
        { "name": "One", "tasks": [
            { "content": "a", "status": "done", "blocker": "b", "description": "d" },
            { "content": " " },
        ]},
        { "phase": "Two", "tasks": [{ "content": "c", "status": "abandoned" }] },
        { "name": "Empty" },
    ]}});
    let payload = parse_todo_result("anything", &result).unwrap();
    assert!(payload.replace);
    assert_eq!(
        items(&payload),
        [(None, "a", "complete"), (None, "c", "dropped")]
    );
    assert_eq!(payload.items[0].reason.as_deref(), Some("b"));
    assert_eq!(payload.items[0].detail.as_deref(), Some("d"));
    assert_eq!(payload.items[1].phase.as_deref(), Some("Two"));
    assert!(parse_todo_result("x", &json!({ "details": { "phases": [] } })).is_none());

    let created = parse_todo_result(
        "TaskCreate",
        &json!("Task #4 created successfully: Write docs"),
    )
    .unwrap();
    assert_eq!(items(&created), [(Some("4"), "Write docs", "pending")]);
    let numbered = parse_todo_result(
        "task_create",
        &json!({ "task": { "id": 9, "subject": "Ship" } }),
    )
    .unwrap();
    assert_eq!(items(&numbered), [(Some("9"), "Ship", "pending")]);
    assert!(parse_todo_result("task_create", &json!("Task #4 created successfully:")).is_none());
    assert!(parse_todo_result(
        "task_create",
        &json!("line\nTask #4 created successfully: x")
    )
    .is_none());
}

#[test]
fn plan_statuses_read_every_engine_s_words() {
    for (raw, status) in [
        (Some("inProgress"), "active"),
        (Some("running"), "active"),
        (Some("done"), "complete"),
        (Some("failed"), "blocked"),
        (Some("skipped"), "dropped"),
        (Some("canceled"), "dropped"),
        (Some("queued"), "pending"),
        (None, "pending"),
    ] {
        assert_eq!(plan_status(raw), status, "{raw:?}");
    }
}

#[test]
fn a_helper_s_title_and_summary_are_one_trimmed_line_cut_at_its_length() {
    assert_eq!(
        helper_title(&json!({ "prompt": "  first line\nsecond", "subagent_type": "x" })).as_deref(),
        Some("first line")
    );
    assert_eq!(
        helper_title(&json!({ "description": " ", "task": "Do it" })).as_deref(),
        Some("Do it")
    );
    assert_eq!(helper_title(&json!({})), None);

    let EngineEvent::Helper(started) =
        HelperEvent::started("h", HelperKind::Agent, Some("x".repeat(250)))
    else {
        panic!("a helper");
    };
    let title = started.title.unwrap();
    assert_eq!(title.chars().count(), 201);
    assert!(title.ends_with('…'));
    let EngineEvent::Helper(ended) =
        HelperEvent::ended("h", HelperKind::Task, HelperState::Done, Some("  ".into()))
    else {
        panic!("a helper");
    };
    assert_eq!(ended.summary, None);
}

#[test]
fn a_result_s_text_is_found_wherever_the_engine_put_it() {
    assert_eq!(result_text(&json!("plain")), "plain");
    assert_eq!(
        result_text(&json!([{ "type": "text", "text": "one" }, " ", { "content": "two" }])),
        "one\ntwo"
    );
    assert_eq!(result_text(&json!({ "text": " ", "output": "out" })), "out");
    assert_eq!(result_text(&json!({ "other": 1 })), "");
    assert_eq!(result_text(&json!(3)), "");
    assert!(result_failed(&json!({ "isError": true })));
    assert!(result_failed(&json!({ "is_error": true })));
    assert!(!result_failed(&json!({ "is_error": "yes" })));
}

#[test]
fn a_session_id_is_reported_only_when_it_says_something() {
    let mut out = Vec::new();
    push_session_id(&json!({ "session_id": " s-1 " }), "session_id", &mut out);
    push_session_id(&json!({ "session_id": "  " }), "session_id", &mut out);
    push_session_id(&json!({ "other": "s-2" }), "session_id", &mut out);
    assert_eq!(out.len(), 1);
    assert!(matches!(&out[0], EngineEvent::SessionId(id) if id == "s-1"));
    let whole = TodosPayload::whole(Vec::new(), Some("  ".into()));
    assert!(whole.replace && whole.explanation.is_none());
    assert_eq!(
        TodosPayload::whole(Vec::new(), Some(" why ".into()))
            .explanation
            .as_deref(),
        Some("why")
    );
}
