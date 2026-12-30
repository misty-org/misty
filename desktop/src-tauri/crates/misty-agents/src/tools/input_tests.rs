use serde_json::json;

use super::{check_input, input_schema};
use crate::tools::{catalog, lookup};

fn check(tool: &str, input: serde_json::Value) -> Result<(), String> {
    let (domain, action) = tool.split_once('.').expect("a full name");
    check_input(lookup(domain, action).expect("a known tool"), &input)
}

#[test]
fn what_a_tool_takes_goes_through() {
    let task = json!({
        "spaceId": "s", "teamId": "t", "title": "Ship it", "status": "todo", "priority": "high",
        "labelIds": ["l1"], "fields": { "f1": "Large" }, "estimate": 3, "dueOn": null,
    });
    assert_eq!(check("teams.task_create", task), Ok(()));
    assert_eq!(check("spaces.list", json!(null)), Ok(()));
    assert_eq!(check("spaces.list", json!({})), Ok(()));
    // An empty file and a passage that is taken out say something.
    assert_eq!(
        check("files.write", json!({ "path": "a.txt", "content": "" })),
        Ok(())
    );
    let edit = json!({ "path": "a.txt", "oldText": "x", "newText": "" });
    assert_eq!(check("files.edit", edit), Ok(()));
    let change = json!({ "items": [
        { "op": "create", "kind": "event", "title": "Call", "start_at": "2026-03-09T14:00:00Z" },
        { "op": "trash", "id": "e1" },
    ] });
    assert_eq!(check("calendar.change", change), Ok(()));
}

#[test]
fn a_wrong_input_says_what_is_wrong_with_it() {
    let says = |tool: &str, input: serde_json::Value, words: &str| {
        let why = check(tool, input).expect_err(words);
        assert!(why.contains(words), "{why:?} doesn't say {words:?}");
    };
    says(
        "spaces.info",
        json!({ "spaceId": "  " }),
        "'spaceId' is empty",
    );
    says(
        "spaces.info",
        json!({ "spaceId": null }),
        "Missing required field 'spaceId'",
    );
    says("spaces.info", json!([]), "Expected JSON object");
    says(
        "spaces.info",
        json!({ "spaceId": "s", "space": "s" }),
        "Unknown field 'space'",
    );
    says(
        "spaces.messages_read",
        json!({ "spaceId": "s", "channelId": "c", "limit": "5" }),
        "'limit' has to be a whole number",
    );
    let task = |status: &str| json!({ "spaceId": "s", "taskId": "t", "status": status });
    says(
        "teams.task_update",
        task("doing"),
        "'status' has to be one of: triage, backlog, todo",
    );
    let labels = json!({ "spaceId": "s", "taskId": "t", "labelIds": "l1" });
    says("teams.task_update", labels, "'labelIds' has to be a list");
    let fields = json!({ "spaceId": "s", "taskId": "t", "fields": { "size": 3 } });
    says("teams.task_update", fields, "'fields.size' has to be text");
    let tone = json!({ "spaceId": "s", "op": "create", "name": "Bug", "tone": 9 });
    says("teams.label_manage", tone, "'tone' has to be 7 or less");
    says(
        "calendar.change",
        json!({ "items": [] }),
        "'items' has nothing in it",
    );
    says(
        "calendar.change",
        json!({ "items": [{ "title": "Call" }] }),
        "'items[0]' needs 'op'",
    );
    let item = json!({ "items": [{ "op": "create", "startAt": "2026-03-09T14:00:00Z" }] });
    says("calendar.change", item, "'items[0]' has no 'startAt'");
    let seven: Vec<_> = (0..7)
        .map(|n| json!({ "agent": "a", "title": n.to_string(), "task": "x" }))
        .collect();
    says(
        "agents.start",
        json!({ "tasks": seven }),
        "'tasks' takes 6 at most",
    );
}

/// An agent sees one line for each field at most, so a schema stays small enough to be sent with every tool.
#[test]
fn every_schema_is_plain_and_small() {
    let mut whole = 0;
    for spec in catalog() {
        let schema = input_schema(spec).to_string();
        whole += schema.len();
        assert!(
            schema.len() < 6_000,
            "{} takes {} characters",
            spec.full_name(),
            schema.len()
        );
    }
    assert!(whole < 140_000, "all schemas take {whole} characters");
}

#[test]
fn an_edit_step_may_go_by_an_older_name_but_not_by_an_unknown_one() {
    let edit = |domain: &str, step: serde_json::Value| {
        check(
            &format!("{domain}.edit"),
            json!({ "spaceId": "s", "artifactId": "a", "ops": [step] }),
        )
    };
    assert!(edit("sheets", json!({ "op": "sheet_add", "title": "Next" })).is_ok());
    assert!(edit("sheets", json!({ "op": "add_sheet", "title": "Next" })).is_ok());
    assert!(edit(
        "docs",
        json!({ "action": "insertText", "payload": { "text": "Hi" } })
    )
    .is_ok());
    assert!(edit("slides", json!({ "type": "setNotes", "slide": 0 })).is_ok());
    for step in [
        json!({ "op": "explode" }),
        json!({ "text": "Hi" }),
        json!("insert"),
    ] {
        assert!(edit("docs", step.clone()).is_err(), "{step}");
    }
}
