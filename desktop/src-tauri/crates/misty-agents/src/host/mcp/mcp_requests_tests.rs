use std::collections::BTreeSet;

use crate::tools::{catalog, input_schema, ActionSpec, HostAction, TeamAction as Team};
use serde_json::{json, Map, Value};

use super::{ask, changes_nothing, is_decided_as_it_comes};

/// Any value that a field takes.
fn some_value(field: &str, schema: &Value) -> Value {
    if let Some(first) = schema["enum"].get(0) {
        return first.clone();
    }
    match schema["type"].as_str() {
        Some("integer") => json!(3),
        Some("boolean") => json!(true),
        Some("array") => json!([some_value(field, &schema["items"])]),
        Some("object") => json!({ "part": "x" }),
        _ => json!(format!("{field}-value")),
    }
}

fn plain_tools() -> Vec<(&'static ActionSpec, HostAction, Map<String, Value>)> {
    let mut tools = Vec::new();
    for spec in catalog() {
        let Some(action) = spec.id.as_host_action() else {
            continue;
        };
        let schema = input_schema(spec);
        let all: Map<String, Value> = spec
            .allowed_fields
            .iter()
            .map(|field| {
                let value = some_value(field, &schema["properties"][field]);
                ((*field).to_owned(), value)
            })
            .collect();
        if ask(action, &Value::Object(all.clone())).is_some() {
            tools.push((spec, action, all));
        }
    }
    tools
}

/// A field that an agent can give and that changes nothing is a promise the tool doesn't keep.
#[test]
fn every_field_a_plain_tool_takes_reaches_the_server() {
    // What these fields do is done here and not by the server, or picks out one of two requests.
    let here: BTreeSet<(&str, &str)> = [
        ("teams.comment_edit", "taskId"),
        ("teams.comment_delete", "taskId"),
        ("spaces.member_ban", "op"),
        // The page's permissions look at it first. The server finds the thread's real channel by itself.
        ("spaces.thread_read", "channelId"),
        ("chats.read", "limit"),
        // The value they are tried with is what they mean when they are left out.
        ("spaces.pin", "pinned"),
        ("teams.label_manage", "op"),
        ("bots.job_history", "limit"),
        ("teams.label_manage", "labelId"),
        ("teams.task_move", "columnId"),
        ("teams.task_move", "afterTaskId"),
        ("spaces.thread_follow", "op"),
        ("teams.inbox_archive", "all"),
        // The page's permissions look at it first. The server finds the message's real Space by itself.
        ("me.scheduled_update", "spaceId"),
        ("me.scheduled_delete", "spaceId"),
        ("me.scheduled_send_now", "spaceId"),
    ]
    .into();
    let tools = plain_tools();
    // `teams_get` is made of two answers, and `mcp_teams_tests` covers it.
    assert!(tools.len() >= 56, "only {} plain tools", tools.len());
    let mut dropped = Vec::new();
    for (spec, action, all) in tools {
        let whole = ask(action, &Value::Object(all.clone()));
        // A request's own ID is what a repeat is known by, before anything is sent.
        for field in spec
            .allowed_fields
            .iter()
            .filter(|field| **field != "requestId")
        {
            let mut without = all.clone();
            without.remove(*field);
            let used = ask(action, &Value::Object(without)) != whole;
            let name = spec.full_name();
            let allowed = here.contains(&(name.as_str(), *field));
            if !used && !allowed {
                dropped.push(format!("{name} {field}"));
            }
        }
    }
    assert_eq!(dropped, Vec::<String>::new());
}

#[test]
fn fields_that_pick_a_request_are_in_the_one_they_pick() {
    let request = |tool: &str, args: Value| {
        let (domain, action) = tool.split_once('.').unwrap();
        let spec = crate::tools::lookup(domain, action).unwrap();
        ask(spec.id.as_host_action().unwrap(), &args).unwrap()
    };
    let jobs = request("bots.job_history", json!({ "botId": "b", "limit": 5 }));
    assert_eq!(jobs.path, "/me/bots/b/jobs?limit=5");

    let label = json!({ "spaceId": "s", "op": "update", "labelId": "l", "tone": 2 });
    let label = request("teams.label_manage", label);
    assert_eq!(
        (label.method.as_str(), label.path.as_str()),
        ("PATCH", "/spaces/s/task-labels/l")
    );
    assert_eq!(label.body, Some(json!({ "tone": 2 })));

    for (tool, args, method, path) in [
        (
            "member_ban",
            json!({ "op": "ban", "userId": "u" }),
            "POST",
            "/bans",
        ),
        (
            "member_ban",
            json!({ "op": "unban", "userId": "u" }),
            "DELETE",
            "/bans/u",
        ),
        ("role_save", json!({ "name": "Team" }), "POST", "/roles"),
        (
            "role_save",
            json!({ "name": "Team", "roleId": "r" }),
            "PATCH",
            "/roles/r",
        ),
    ] {
        let mut args = args;
        args["spaceId"] = json!("s");
        let asked = request(&format!("spaces.{tool}"), args);
        assert_eq!(asked.method.as_str(), method);
        assert_eq!(asked.path, format!("/spaces/s{path}"));
    }

    let within = json!({ "spaceId": "s", "taskId": "t", "columnId": "c", "afterTaskId": "" });
    let within = request("teams.task_move", within);
    assert_eq!(
        (within.method.as_str(), within.path.as_str()),
        ("PATCH", "/spaces/s/tasks/t")
    );
    assert_eq!(within.body, Some(json!({ "column_id": "c", "after": "" })));
    let away = request(
        "teams.task_move",
        json!({ "spaceId": "s", "taskId": "t", "teamId": "u" }),
    );
    assert_eq!(
        (away.method.as_str(), away.path.as_str()),
        ("POST", "/spaces/s/tasks/t/move")
    );
    assert_eq!(away.body, Some(json!({ "team_id": "u" })));
}

#[test]
fn a_board_can_be_sent_back_as_it_was_read() {
    let setup = json!({
        "spaceId": "s",
        "teamId": "t",
        "columns": [
            { "id": "c2", "name": "Done", "kind": "done", "position": 1 },
            { "id": "", "name": "Todo", "kind": "todo", "position": 0 },
        ],
        "fields": [{ "name": "Size", "kind": "number", "position": 0 }],
    });
    let sent = ask(
        HostAction::Team(crate::tools::TeamAction::SetupUpdate),
        &setup,
    )
    .unwrap();
    assert_eq!(
        (sent.method.as_str(), sent.path.as_str()),
        ("PATCH", "/spaces/s/teams/t/setup")
    );
    let wanted = json!({
        "columns": [{ "name": "Todo", "kind": "todo" }, { "id": "c2", "name": "Done", "kind": "done" }],
        "fields": [{ "name": "Size", "kind": "number" }],
    });
    assert_eq!(sent.body, Some(wanted));
}

#[test]
fn a_message_is_words_in_the_chat_it_is_for() {
    let send = |args: Value| ask(HostAction::SpacesMessageSend, &args).unwrap();
    let general = send(json!({ "spaceId": "s", "channelId": "general", "text": "Hi" }));
    assert_eq!(general.path, "/spaces/s/messages");
    let content = json!([{ "type": "text", "text": "Hi" }]);
    assert_eq!(general.body, Some(json!({ "content": content })));
    let reply = json!({ "spaceId": "s", "channelId": "c", "text": "Hi", "replyToMessageId": "m" });
    let reply = send(reply);
    assert_eq!(reply.path, "/spaces/s/conversations/c/messages");
    assert_eq!(
        reply.body,
        Some(json!({ "content": content, "reply_to_message_id": "m" }))
    );
}

#[test]
fn an_id_never_leads_to_another_place() {
    for id in ["..", ".", "../../me/bots", "a/b", "a?x=1", "a#b", "a b"] {
        let task = json!({ "spaceId": "s", "taskId": id });
        let task = ask(HostAction::Team(crate::tools::TeamAction::TaskGet), &task).unwrap();
        let whole = reqwest::Url::parse(&format!("https://misty.test{}", task.path)).unwrap();
        let parts: Vec<_> = whole.path_segments().unwrap().collect();
        assert_eq!(parts.len(), 4, "{id:?} became {}", whole.path());
        assert_eq!(&parts[..3], ["spaces", "s", "tasks"], "{id:?}");
        assert_eq!((whole.query(), whole.fragment()), (None, None), "{id:?}");
    }
}

#[test]
fn a_change_has_to_say_what_changes() {
    let update = |args: Value| {
        ask(
            HostAction::Team(crate::tools::TeamAction::TaskUpdate),
            &args,
        )
        .unwrap()
    };
    let same = json!({ "spaceId": "s", "taskId": "t", "revision": 4 });
    assert!(changes_nothing(&update(same)));
    let done = json!({ "spaceId": "s", "taskId": "t", "revision": 4, "status": "done" });
    assert!(!changes_nothing(&update(done)));
    // Taking something away is a change.
    let nobody = json!({ "spaceId": "s", "taskId": "t", "assigneeUserId": "" });
    assert!(!changes_nothing(&update(nobody)));
}

#[test]
fn only_a_lookup_of_one_kind_is_decided_as_it_comes() {
    let space = json!({ "spaceId": "sp_1", "taskId": "t_1", "query": "pay", "title": "Pay" });
    for action in [
        HostAction::SpacesList,
        HostAction::SpacesMessagesSearch,
        HostAction::Team(Team::TaskGet),
        HostAction::Team(Team::TaskList),
    ] {
        assert!(is_decided_as_it_comes(action, &space), "{action:?}");
    }
    for action in [
        HostAction::Team(Team::TaskCreate),
        HostAction::Team(Team::SetupGet),
        HostAction::MemoryRecall,
        HostAction::FilesRead,
    ] {
        assert!(!is_decided_as_it_comes(action, &space), "{action:?}");
    }
}
