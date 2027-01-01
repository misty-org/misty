use serde_json::{json, Value};

use super::*;
use crate::engine::output::TurnStatus;

pub(super) struct Chat {
    pub(super) state: State,
    pub(super) outputs: Vec<EngineOutput>,
    pub(super) asked: Vec<Effect>,
}

impl Chat {
    pub(super) fn new() -> Self {
        let mut chat = Self {
            state: State::new(ThreadId::from("thread"), Some("s1".into())),
            outputs: Vec::new(),
            asked: Vec::new(),
        };
        chat.start("t1", "go");
        chat
    }

    fn start(&mut self, turn: &str, text: &str) {
        let out = self.state.begin_turn(
            &TurnInput {
                turn: turn.into(),
                text: text.into(),
                attachments: Vec::new(),
                sender: "ana".into(),
                intent: InputIntent::TurnStart,
            },
            0,
        );
        self.outputs.extend(out);
    }

    pub(super) fn hear(&mut self, frame: Value) {
        for effect in self.state.on_frame(&frame, 1) {
            match effect {
                Effect::Out(output) => self.outputs.push(output),
                other => self.asked.push(other),
            }
        }
    }

    pub(super) fn call(&mut self, id: &str, name: &str, input: Value) {
        self.call_in(None, id, name, input);
    }

    fn call_in(&mut self, parent: Option<&str>, id: &str, name: &str, input: Value) {
        self.hear(
            json!({ "type": "assistant", "parent_tool_use_id": parent, "message": {
            "id": format!("m-{id}"),
            "content": [{ "type": "tool_use", "id": id, "name": name, "input": input }],
        } }),
        );
    }

    pub(super) fn result(&mut self, id: &str, text: &str, said: Value) {
        self.hear(
            json!({ "type": "user", "tool_use_result": said, "message": { "content": [
            { "type": "tool_result", "tool_use_id": id, "content": text },
        ] } }),
        );
    }

    pub(super) fn done(&mut self) {
        self.hear(json!({ "type": "result", "subtype": "success", "result": "ok" }));
    }

    /// The steps as they stand now, in the order they came.
    fn items(&self) -> Vec<Item> {
        let mut items: Vec<Item> = Vec::new();
        for item in self.outputs.iter().filter_map(EngineOutput::item) {
            match items.iter_mut().find(|kept| kept.id == item.id) {
                Some(kept) => *kept = item.clone(),
                None => items.push(item.clone()),
            }
        }
        items
    }

    pub(super) fn of(&self, kind: &str) -> Vec<Item> {
        let mut items = self.items();
        items.retain(|item| item.kind() == kind);
        items
    }

    fn turns(&self) -> usize {
        self.outputs
            .iter()
            .filter(|output| {
                matches!(output, EngineOutput::TurnUpdated(turn) if turn.status == TurnStatus::Running)
            })
            .count()
    }

    fn outcome(&self) -> Option<&TerminalOutcome> {
        self.outputs.iter().rev().find_map(|output| match output {
            EngineOutput::Terminal(end) => Some(&end.outcome),
            _ => None,
        })
    }

    fn failure(&self) -> &Failure {
        match self.outcome() {
            Some(TerminalOutcome::Failed { failure }) => failure,
            other => panic!("it didn't fail: {other:?}"),
        }
    }

    fn pending(&self) -> Vec<u32> {
        self.outputs
            .iter()
            .filter_map(|output| match output {
                EngineOutput::BackgroundWork { pending } => Some(*pending),
                _ => None,
            })
            .collect()
    }
}

fn notices(chat: &Chat) -> Vec<String> {
    chat.items()
        .into_iter()
        .filter_map(|item| match item.body {
            ItemBody::Notice { message, .. } => Some(message),
            _ => None,
        })
        .collect()
}

#[test]
fn a_tool_shows_words_and_an_edit_its_lines() {
    let mut chat = Chat::new();
    chat.call("r", "Read", json!({ "file_path": "/w/a" }));
    chat.result("r", "1\thello", json!({ "type": "text", "file": {} }));
    chat.call("e", "Edit", json!({ "file_path": "/w/a" }));
    chat.result(
        "e",
        "The file was updated.",
        json!({ "filePath": "/w/a", "structuredPatch": [{
            "oldStart": 1, "oldLines": 1, "newStart": 1, "newLines": 1, "lines": ["-a", "+b"],
        }] }),
    );
    let items = chat.items();
    let read = items.iter().find(|item| item.kind() == "tool").unwrap();
    assert!(
        matches!(&read.body, ItemBody::Tool { output: Some(Value::String(text)), .. }
        if text == "1\thello")
    );
    let edit = items
        .iter()
        .find(|item| matches!(item.body, ItemBody::FileChange { .. }))
        .unwrap();
    assert_eq!(edit.status, ItemStatus::Completed);
}

#[test]
fn a_helper_goes_on_in_its_turn_after_the_turn_ended() {
    let mut chat = Chat::new();
    chat.call(
        "a",
        "Agent",
        json!({ "description": "Look", "prompt": "Look around" }),
    );
    chat.result(
        "a",
        "Async agent launched successfully.\nagentId: x1",
        json!({ "isAsync": true, "status": "async_launched", "agentId": "x1" }),
    );
    let helper = &chat.of("subagent")[0];
    assert_eq!(helper.status, ItemStatus::Running);
    assert!(matches!(
        &helper.body,
        ItemBody::Subagent { result: None, .. }
    ));

    chat.done();
    assert_eq!(chat.of("subagent")[0].status, ItemStatus::Running);
    assert_eq!(chat.pending(), [1]);
    let told = |wanted: fn(&EngineOutput) -> bool| chat.outputs.iter().position(wanted).unwrap();
    assert!(
        told(|output| matches!(output, EngineOutput::BackgroundWork { .. }))
            < told(|output| matches!(output, EngineOutput::Terminal(_)))
    );

    // What it does later is still a part of the first turn.
    chat.call_in(Some("a"), "b", "Bash", json!({ "command": "ls" }));
    let step = chat.of("command").remove(0);
    assert_eq!(step.turn_id.as_str(), "t1");
    assert_eq!(step.parent_id.as_ref(), Some(&chat.of("subagent")[0].id));

    chat.hear(
        json!({ "type": "system", "subtype": "task_notification", "task_id": "x1",
        "tool_use_id": "a", "status": "completed", "summary": "All fine" }),
    );
    let helpers = chat.of("subagent");
    assert_eq!(helpers.len(), 1);
    assert_eq!(helpers[0].status, ItemStatus::Completed);
    assert!(
        matches!(&helpers[0].body, ItemBody::Subagent { result: Some(text), .. }
        if text == "All fine")
    );
    assert_eq!(chat.of("command")[0].status, ItemStatus::Completed);
    assert_eq!(chat.pending(), [1, 0]);
    assert_eq!(chat.turns(), 1);
}

#[test]
fn the_list_of_background_work_decides_what_goes_on() {
    let mut chat = Chat::new();
    chat.hear(json!({ "type": "system", "subtype": "background_tasks_changed", "tasks": [] }));
    for id in ["a", "b"] {
        chat.call(id, "Agent", json!({ "prompt": "Look" }));
        chat.hear(
            json!({ "type": "system", "subtype": "task_started", "task_id": format!("x{id}"),
            "tool_use_id": id, "task_type": "local_agent", "description": "Look" }),
        );
        chat.result(id, "", json!({ "isAsync": true }));
    }
    chat.hear(
        json!({ "type": "system", "subtype": "background_tasks_changed",
        "tasks": [{ "task_id": "xa" }] }),
    );
    chat.done();
    let states: Vec<ItemStatus> = chat.of("subagent").iter().map(|item| item.status).collect();
    assert_eq!(states, [ItemStatus::Running, ItemStatus::Completed]);

    let lost = chat.state.process_ended(2);
    chat.outputs.extend(lost);
    assert_eq!(chat.of("subagent")[0].status, ItemStatus::Interrupted);
    assert_eq!(chat.pending(), [0, 1, 0]);
}

#[test]
fn a_command_prints_while_it_runs_and_on_after_its_turn() {
    let mut chat = Chat::new();
    chat.call("c", "Bash", json!({ "command": "npm run dev" }));
    chat.hear(
        json!({ "type": "system", "subtype": "task_started", "task_id": "b1",
        "tool_use_id": "c", "task_type": "local_bash", "session_id": "s1" }),
    );
    assert!(matches!(&chat.asked[..], [Effect::Tail(wanted)]
        if wanted.task == "b1" && wanted.session == "s1"));
    let more = chat.state.command_output("c", "ready\n", 1);
    chat.outputs.extend(more);
    chat.result(
        "c",
        "Command running in background with ID: b1.",
        json!({ "backgroundTaskId": "b1" }),
    );
    chat.done();
    let more = chat.state.command_output("c", "bye\n", 2);
    assert!(matches!(&more[..], [EngineOutput::ItemDelta(delta)] if delta.chunk == "bye\n"));

    chat.hear(
        json!({ "type": "system", "subtype": "task_notification", "task_id": "b1",
        "tool_use_id": "c", "status": "failed", "summary": "It failed (exit code 3)" }),
    );
    let more = chat.state.command_output_ended("c", 3);
    chat.outputs.extend(more);
    let command = chat.of("command").remove(0);
    assert_eq!(command.status, ItemStatus::Failed);
    assert!(
        matches!(&command.body, ItemBody::Command { output: Some(text), exit_code: Some(3), .. }
        if text == "ready\nbye\n")
    );
    assert_eq!(chat.turns(), 1);
}

#[test]
fn a_finished_command_shows_its_own_result_and_nothing_twice() {
    let mut chat = Chat::new();
    chat.call("c", "Bash", json!({ "command": "ls" }));
    chat.hear(
        json!({ "type": "system", "subtype": "task_started", "task_id": "b1",
        "tool_use_id": "c", "task_type": "local_bash", "session_id": "s1" }),
    );
    let more = chat.state.command_output("c", "one\n", 1);
    chat.outputs.extend(more);
    chat.result("c", "one\ntwo", json!({ "stdout": "one\ntwo" }));
    assert!(chat.state.command_output("c", "two\n", 1).is_empty());
    assert!(
        matches!(&chat.of("command")[0].body, ItemBody::Command { output: Some(text), .. }
        if text == "one\ntwo")
    );
}

#[test]
fn a_skill_that_runs_as_a_helper_gets_its_own_row() {
    let mut chat = Chat::new();
    chat.call("s", "Skill", json!({ "skill": "review" }));
    // Its words can come before it is announced.
    chat.call_in(Some("forked-command-review"), "r", "Read", json!({}));
    assert_eq!(chat.of("tool").len(), 1);
    chat.hear(
        json!({ "type": "system", "subtype": "task_started", "task_id": "x1",
        "task_type": "local_agent", "description": "/review" }),
    );
    let helper = chat.of("subagent").remove(0);
    assert_eq!(chat.of("tool")[1].parent_id.as_ref(), Some(&helper.id));
    chat.result(
        "s",
        "Done",
        json!({ "status": "forked", "agentId": "x1", "result": "Looks good" }),
    );
    let helper = chat.of("subagent").remove(0);
    assert_eq!(helper.status, ItemStatus::Completed);
    assert!(
        matches!(&helper.body, ItemBody::Subagent { result: Some(text), .. }
        if text == "Looks good")
    );
}

#[test]
fn one_compaction_is_one_row() {
    let mut chat = Chat::new();
    chat.hear(
        json!({ "type": "system", "subtype": "status", "status": "compacting", "uuid": "u" }),
    );
    assert_eq!(chat.of("compaction")[0].status, ItemStatus::Running);
    chat.hear(
        json!({ "type": "system", "subtype": "status", "status": null,
        "compact_result": "success" }),
    );
    chat.hear(json!({ "type": "system", "subtype": "compact_boundary",
        "compact_metadata": { "pre_tokens": 900, "post_tokens": 100 } }));
    // A retry in between is no compaction to put the summary on.
    chat.hear(json!({ "type": "system", "subtype": "api_retry", "attempt": 1 }));
    chat.hear(json!({ "type": "user", "isSynthetic": true, "message": { "content": "In short" } }));
    let rows = chat.of("compaction");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, ItemStatus::Completed);
    assert!(matches!(&rows[0].body, ItemBody::Compaction {
        before_tokens: Some(900), after_tokens: Some(100), summary: Some(text) } if text == "In short"));

    chat.hear(
        json!({ "type": "system", "subtype": "status", "status": "compacting", "uuid": "v" }),
    );
    chat.hear(
        json!({ "type": "system", "subtype": "status", "status": null,
        "compact_result": "failed", "compact_error": "Too long" }),
    );
    assert_eq!(chat.of("compaction")[1].status, ItemStatus::Failed);
}

#[test]
fn retries_share_one_row_that_ends_when_claude_answers() {
    let mut chat = Chat::new();
    for attempt in 1..=3 {
        chat.hear(json!({ "type": "system", "subtype": "api_retry", "attempt": attempt }));
    }
    let row = chat.of("error").remove(0);
    assert_eq!(row.status, ItemStatus::Running);
    assert!(matches!(&row.body, ItemBody::Error { retry: Some(retry), .. } if retry.attempt == 3));
    chat.hear(json!({ "type": "stream_event", "event": {
        "type": "message_start", "message": { "id": "m" } } }));
    let rows = chat.of("error");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, ItemStatus::Completed);
}

#[test]
fn claude_s_own_notices_and_hooks_are_shown() {
    let mut chat = Chat::new();
    let say = |level: &str, text: &str, id: &str| {
        json!({ "type": "system", "subtype": "informational", "level": level, "content": text,
            "uuid": id })
    };
    chat.hear(say("info", "Quiet", "1"));
    chat.hear(say("notice", "Stop says: bye", "2"));
    chat.hear(say("warning", "Careful", "3"));
    chat.hear(say("warning", "Careful", "3"));
    chat.hear(
        json!({ "type": "user", "isSynthetic": true, "message": { "content": [
        { "type": "text", "text": "Stop hook feedback:\nRun the linter" }] } }),
    );
    assert_eq!(
        notices(&chat),
        [
            "Careful",
            "A Stop hook asked Claude to go on: Run the linter"
        ]
    );
    chat.hear(json!({ "type": "result", "subtype": "success", "result": "Careful" }));
    assert!(chat.of("assistant_message").is_empty());
}

#[test]
fn a_turn_that_says_it_went_well_can_still_have_failed() {
    let mut chat = Chat::new();
    chat.hear(
        json!({ "type": "result", "subtype": "success", "is_error": false,
        "terminal_reason": "malformed_tool_use_exhausted", "result": "" }),
    );
    assert_eq!(
        chat.failure().message,
        "Claude gave up after repeated malformed tool calls."
    );

    let mut chat = Chat::new();
    chat.hear(
        json!({ "type": "result", "subtype": "success", "is_error": true,
        "api_error_status": 529, "result": "API Error: 529" }),
    );
    assert_eq!(chat.failure().retryable, Some(true));
    assert_eq!(chat.failure().code.as_deref(), Some("api_error_529"));

    let mut chat = Chat::new();
    chat.hear(
        json!({ "type": "assistant", "error": "authentication_failed",
        "message": { "id": "m", "model": "<synthetic>", "content": [] } }),
    );
    chat.hear(json!({ "type": "result", "subtype": "success", "is_error": true, "result": "no" }));
    assert_eq!(chat.failure().class, FailureClass::SignInNeeded);

    let mut chat = Chat::new();
    chat.hear(json!({ "type": "rate_limit_event", "rate_limit_info": {
        "status": "rejected", "rateLimitType": "five_hour", "resetsAt": 60 } }));
    assert_eq!(notices(&chat).len(), 1);
    chat.hear(
        json!({ "type": "result", "subtype": "success", "is_error": true,
        "api_error_status": 429, "terminal_reason": "api_error", "result": "limit" }),
    );
    assert_eq!(chat.failure().class, FailureClass::UsageLimit);
    assert_eq!(chat.failure().reset_at_ms, Some(60_000));
}

#[test]
fn an_abort_is_no_success_and_a_steer_keeps_the_turn_open() {
    let aborted = json!({ "type": "result", "subtype": "success", "is_error": false,
        "terminal_reason": "aborted_streaming", "result": "" });
    let mut chat = Chat::new();
    let out = chat.state.steered("And this", &[], "ana", "u1", 1);
    chat.outputs.extend(out);
    chat.hear(aborted.clone());
    assert!(chat.outcome().is_none());
    chat.hear(json!({ "type": "command_lifecycle", "command_uuid": "u1", "state": "started" }));
    chat.hear(aborted);
    assert_eq!(chat.outcome(), Some(&TerminalOutcome::Interrupted));
    assert!(notices(&chat).is_empty());
}

#[test]
fn a_picture_sent_while_it_works_is_shown_with_the_message() {
    let mut chat = Chat::new();
    let picture = Attachment {
        name: "shot.png".into(),
        mime: Some("image/png".into()),
        path: None,
        data: None,
    };
    let sent = chat
        .state
        .steered("Like this", &[picture.clone()], "ana", "u1", 1);
    assert!(sent
        .iter()
        .filter_map(EngineOutput::item)
        .any(|item| matches!(
            &item.body,
            ItemBody::UserMessage { attachments, .. } if *attachments == [picture.clone()]
        )));
}

#[test]
fn a_message_claude_never_read_is_said_to_be_lost() {
    let mut chat = Chat::new();
    let out = chat.state.steered("And this", &[], "ana", "u1", 1);
    chat.outputs.extend(out);
    chat.hear(json!({ "type": "command_lifecycle", "command_uuid": "u1", "state": "queued" }));
    chat.state.book.set_stop(Stop::Interrupt);
    chat.hear(
        json!({ "type": "result", "subtype": "success", "terminal_reason": "aborted_tools" }),
    );
    assert!(chat.outputs.iter().any(|output| matches!(
        output,
        EngineOutput::SteerUpdated {
            status: SteerStatus::Cancelled,
            ..
        }
    )));
    assert_eq!(
        notices(&chat),
        ["Claude stopped before it read this message: And this"]
    );
}

#[test]
fn news_of_background_work_does_not_end_the_turn() {
    let mut chat = Chat::new();
    chat.hear(
        json!({ "type": "result", "subtype": "success", "num_turns": 0, "result": "",
        "origin": { "kind": "task-notification" } }),
    );
    assert!(chat.outcome().is_none());
    chat.done();
    chat.hear(
        json!({ "type": "system", "subtype": "task_notification", "task_id": "b9",
        "task_type": "local_bash", "status": "completed" }),
    );
    assert_eq!(chat.turns(), 1);
}

#[test]
fn a_second_thought_before_a_tool_is_said_aloud() {
    let think = |text: &str| {
        json!({ "type": "assistant", "message": { "id": "m", "model": "claude-opus-5-6",
            "content": [{ "type": "thinking", "thinking": text }] } })
    };
    let mut chat = Chat::new();
    chat.hear(think("Hm"));
    chat.hear(think("I'll look at the tests first."));
    chat.hear(
        json!({ "type": "assistant", "message": { "id": "m", "model": "claude-opus-5-6",
        "content": [{ "type": "tool_use", "id": "r", "name": "Read", "input": {} }] } }),
    );
    let kinds: Vec<&str> = chat.items().iter().map(Item::kind).collect();
    assert_eq!(
        kinds,
        [
            "user_message",
            "reasoning",
            "reasoning",
            "assistant_message",
            "tool"
        ]
    );
    assert!(thinks_aloud("claude-opus-5-1"));
    assert!(thinks_aloud("claude-sonnet-6-20270101"));
    assert!(!thinks_aloud("claude-opus-5-20260101"));
    assert!(!thinks_aloud("claude-3-5-sonnet-20241022"));
}

#[test]
fn a_helper_s_model_and_context_are_not_claude_s() {
    let mut chat = Chat::new();
    chat.hear(
        json!({ "type": "system", "subtype": "init", "session_id": "s1",
        "model": "claude-opus-5-6" }),
    );
    chat.hear(
        json!({ "type": "stream_event", "event": { "type": "message_start", "message": {
        "id": "m", "usage": { "input_tokens": 100, "output_tokens": 1 } } } }),
    );
    chat.call("a", "Agent", json!({ "prompt": "Look" }));
    chat.hear(
        json!({ "type": "assistant", "parent_tool_use_id": "a", "message": {
        "id": "h", "model": "claude-haiku-5", "content": [{ "type": "text", "text": "Hi" }] } }),
    );
    assert!(!chat.outputs.iter().any(
        |output| matches!(output, EngineOutput::SessionUpdated(session)
        if session.model.as_deref() == Some("claude-haiku-5"))
    ));
    chat.hear(
        json!({ "type": "result", "subtype": "success", "result": "ok",
        "usage": { "input_tokens": 900, "output_tokens": 5 },
        "modelUsage": {
            "claude-haiku-5": { "contextWindow": 200 },
            "claude-opus-5-6[1m]": { "contextWindow": 1000 },
        } }),
    );
    let usage = chat.outputs.iter().rev().find_map(|output| match output {
        EngineOutput::UsageUpdated(usage) => Some(usage),
        _ => None,
    });
    let usage = usage.unwrap();
    assert_eq!(usage.context_used, Some(100));
    assert_eq!(usage.context_window, Some(1000));
}

#[test]
fn an_ask_says_why_and_a_connector_names_its_tool() {
    let mut chat = Chat::new();
    chat.hear(
        json!({ "type": "control_request", "request_id": "q", "request": {
        "subtype": "can_use_tool", "tool_name": "Bash", "input": { "command": "rm a" },
        "decision_reason": "\u{1b}[31mIt deletes files\u{1b}[0m" } }),
    );
    for effect in chat.state.gate_result("q", GateVerdict::Ask, 1) {
        if let Effect::Out(output) = effect {
            chat.outputs.push(output);
        }
    }
    assert!(matches!(&chat.of("approval_request")[0].body,
        ItemBody::ApprovalRequest { reason: Some(text), .. } if text == "It deletes files"));

    chat.hear(json!({ "type": "assistant",
        "tool_use_meta": [{ "id": "n", "display_name": "Create page" }],
        "message": { "id": "m", "content": [
            { "type": "tool_use", "id": "n", "name": "mcp__notes__create", "input": {} }] } }));
    let tool = chat.of("tool").remove(0);
    assert_eq!(tool.title.as_deref(), Some("Create page"));
    assert!(matches!(&tool.body, ItemBody::Tool { name, .. } if name == "mcp__notes__create"));
}

#[test]
fn a_plugin_that_waits_in_the_terminal_ends_the_turn() {
    let mut chat = Chat::new();
    chat.hear(
        json!({ "type": "system", "subtype": "ui_panes", "focus_requested_id": "p",
        "panes": [{ "id": "p", "plugin": "picker" }] }),
    );
    assert!(chat.failure().message.contains("\"picker\""));
    assert!(matches!(&chat.asked[..], [Effect::Kill]));
}

#[test]
fn a_tool_that_runs_at_anthropic_shows_like_any_other() {
    let mut chat = Chat::new();
    let page = json!({ "type": "web_search_result", "title": "Rust", "url": "https://rust.dev" });
    chat.hear(json!({ "type": "assistant", "message": { "id": "m", "content": [
        { "type": "server_tool_use", "id": "s", "name": "web_search", "input": { "query": "rust" } },
        { "type": "web_search_tool_result", "tool_use_id": "s", "content": [page] },
        { "type": "mcp_tool_use", "id": "n", "name": "find", "server_name": "notes", "input": {} },
        { "type": "mcp_tool_result", "tool_use_id": "n", "is_error": true,
            "content": [{ "type": "text", "text": "Gone" }] },
        { "type": "server_tool_use", "id": "f", "name": "web_fetch", "input": {} },
    ] } }));
    chat.hear(json!({ "type": "user", "message": { "content": [
        { "type": "web_fetch_tool_result", "tool_use_id": "f",
            "content": { "type": "web_fetch_tool_result_error", "error_code": "unavailable" } },
    ] } }));
    let search = chat.of("search").remove(0);
    assert_eq!(search.status, ItemStatus::Completed);
    assert!(
        matches!(&search.body, ItemBody::Search { queries, results, .. }
        if queries == &["rust"] && results[0].location == "https://rust.dev")
    );
    let tools = chat.of("tool");
    assert!(
        matches!(&tools[0].body, ItemBody::Tool { server: Some(server), .. } if server == "notes")
    );
    assert!(tools.iter().all(|tool| tool.status == ItemStatus::Failed));
    assert!(
        matches!(&tools[1].body, ItemBody::Tool { output: Some(output), .. }
        if output["content"] == "unavailable")
    );
}

#[test]
fn a_cleared_chat_has_an_empty_context() {
    let mut chat = Chat::new();
    chat.hear(json!({ "type": "conversation_reset", "trigger": "clear" }));
    assert!(matches!(chat.outputs.last(),
        Some(EngineOutput::UsageUpdated(usage)) if usage.context_used == Some(0)));
}

#[test]
fn a_compaction_that_stops_without_a_word_is_over() {
    let mut chat = Chat::new();
    let status = |status: Value| json!({ "type": "system", "subtype": "status", "status": status });
    chat.hear(status(json!("compacting")));
    chat.hear(status(Value::Null));
    assert_eq!(chat.of("compaction")[0].status, ItemStatus::Interrupted);
    chat.hear(json!({ "type": "system", "subtype": "compact_boundary",
        "compact_metadata": { "pre_tokens": 9, "post_tokens": 3 } }));
    let rows = chat.of("compaction");
    assert_eq!((rows.len(), rows[0].status), (1, ItemStatus::Completed));
}
