use serde_json::json;

use super::parse::{
    build_conversation_turn_json, parse_claude_records, parse_codex_records, CliSessionEngine,
};
use crate::agents::recent_folders::resolve_contained_jsonl;

#[test]
fn parses_claude_turns_tools_and_redacts_secrets() {
    let token = ["gh", "p_abcdefghijklmnopqrstuvwxyz0123456789"].concat();
    let lines = vec![
        json!({
            "type": "user",
            "sessionId": "11111111-2222-3333-4444-555555555555",
            "cwd": "/Users/dev/app",
            "timestamp": "2026-04-01T10:00:00Z",
            "message": { "role": "user", "content": format!("Fix auth with {token}") }
        }),
        json!({
            "type": "assistant",
            "sessionId": "11111111-2222-3333-4444-555555555555",
            "timestamp": "2026-04-01T10:00:05Z",
            "message": {
                "id": "msg_1",
                "model": "claude-sonnet-4-5",
                "role": "assistant",
                "content": [
                    { "type": "tool_use", "id": "toolu_1", "name": "Read", "input": { "path": "src/auth.ts" } }
                ]
            }
        }),
        json!({
            "type": "user",
            "sessionId": "11111111-2222-3333-4444-555555555555",
            "timestamp": "2026-04-01T10:00:06Z",
            "message": {
                "role": "user",
                "content": [
                    { "type": "tool_result", "tool_use_id": "toolu_1", "content": "export const ok = true;" }
                ]
            }
        }),
        json!({
            "type": "assistant",
            "sessionId": "11111111-2222-3333-4444-555555555555",
            "timestamp": "2026-04-01T10:00:10Z",
            "message": {
                "id": "msg_2",
                "model": "claude-sonnet-4-5",
                "role": "assistant",
                "content": [{ "type": "text", "text": "Updated src/auth.ts." }]
            }
        }),
        json!({
            "type": "summary",
            "summary": "Fix auth flow"
        }),
    ];

    let parsed = parse_claude_records(&lines, None, 1000, 2000).unwrap();
    assert_eq!(parsed.session_id, "11111111-2222-3333-4444-555555555555");
    assert_eq!(parsed.cwd.as_deref(), Some("/Users/dev/app"));
    assert_eq!(parsed.title, "Fix auth flow");
    assert_eq!(parsed.turns.len(), 1);
    assert!(!parsed.turns[0].prompt.contains("ghp_"));
    assert_eq!(parsed.turns[0].tools.len(), 1);
    assert_eq!(
        parsed.turns[0].tools[0].result.as_deref(),
        Some("export const ok = true;")
    );
    assert_eq!(
        parsed.turns[0].assistant_parts,
        vec!["Updated src/auth.ts."]
    );
}

#[test]
fn parses_codex_rollout_deduping_event_and_response_items() {
    let lines = vec![
        json!({
            "timestamp": "2026-04-02T09:00:00Z",
            "type": "session_meta",
            "payload": {
                "id": "01a2662b-9001-71f1-a1fb-fa18b8e6e75c",
                "cwd": "/Users/dev/service",
                "source": "cli"
            }
        }),
        json!({
            "timestamp": "2026-04-02T09:00:01Z",
            "type": "event_msg",
            "payload": { "type": "user_message", "message": "Add health endpoint" }
        }),
        json!({
            "timestamp": "2026-04-02T09:00:01Z",
            "type": "response_item",
            "payload": {
                "type": "message",
                "role": "user",
                "content": [{ "type": "input_text", "text": "<environment_context>ctx</environment_context>\nAdd health endpoint" }]
            }
        }),
        json!({
            "timestamp": "2026-04-02T09:00:04Z",
            "type": "response_item",
            "payload": {
                "type": "function_call",
                "call_id": "call_1",
                "name": "shell",
                "arguments": "{\"cmd\":\"cargo check\"}"
            }
        }),
        json!({
            "timestamp": "2026-04-02T09:00:05Z",
            "type": "response_item",
            "payload": {
                "type": "function_call_output",
                "call_id": "call_1",
                "output": "Finished dev"
            }
        }),
        json!({
            "timestamp": "2026-04-02T09:00:07Z",
            "type": "response_item",
            "payload": {
                "type": "message",
                "role": "assistant",
                "content": [{ "type": "output_text", "text": "Added /healthz." }]
            }
        }),
    ];

    let parsed = parse_codex_records(&lines, None, 1000, 2000).unwrap();
    assert_eq!(parsed.session_id, "01a2662b-9001-71f1-a1fb-fa18b8e6e75c");
    assert_eq!(parsed.cwd.as_deref(), Some("/Users/dev/service"));
    assert_eq!(parsed.turns.len(), 1);
    assert_eq!(parsed.turns[0].prompt, "Add health endpoint");
    assert_eq!(parsed.turns[0].tools.len(), 1);
    assert_eq!(
        parsed.turns[0].tools[0].result.as_deref(),
        Some("Finished dev")
    );
    assert_eq!(parsed.turns[0].assistant_parts, vec!["Added /healthz."]);
}

#[test]
fn rejects_traversal_and_non_jsonl_relative_paths() {
    let root = std::env::temp_dir();
    assert!(resolve_contained_jsonl(&root, "../etc/passwd").is_err());
    assert!(resolve_contained_jsonl(&root, "/etc/passwd.jsonl").is_err());
    assert!(resolve_contained_jsonl(&root, "notes.txt").is_err());
    assert!(resolve_contained_jsonl(&root, "sub\\a.jsonl").is_err());
}

fn told(engine: CliSessionEngine, turn: &super::parse::ParsedTurn) -> Vec<serde_json::Value> {
    let (_, _, doc) = build_conversation_turn_json("ana", "conv", "space", engine, 0, turn);
    let doc: serde_json::Value = serde_json::from_str(&doc).unwrap();
    doc["events"].as_array().unwrap().clone()
}

#[test]
fn an_imported_claude_turn_keeps_its_order_and_its_steps() {
    let assistant = |id: &str, block: serde_json::Value| {
        json!({
            "type": "assistant",
            "timestamp": "2026-04-01T10:00:05Z",
            "message": { "id": id, "role": "assistant", "content": [block] }
        })
    };
    let result = |id: &str, words: &str, noted: serde_json::Value| {
        json!({
            "type": "user",
            "timestamp": "2026-04-01T10:00:06Z",
            "message": { "role": "user", "content": [
                { "type": "tool_result", "tool_use_id": id, "content": words }
            ] },
            "toolUseResult": noted
        })
    };
    let lines = vec![
        json!({
            "type": "user",
            "sessionId": "11111111-2222-3333-4444-555555555555",
            "timestamp": "2026-04-01T10:00:00Z",
            "message": { "role": "user", "content": "Fix the login" }
        }),
        assistant(
            "m1",
            json!({ "type": "tool_use", "id": "t1", "name": "TaskCreate", "input": { "subject": "Find it" } }),
        ),
        result(
            "t1",
            "Task #1 created successfully: Find it",
            json!({ "task": { "id": "1", "subject": "Find it" } }),
        ),
        assistant("m2", json!({ "type": "text", "text": "Looking." })),
        assistant(
            "m3",
            json!({ "type": "tool_use", "id": "t2", "name": "Read", "input": { "file_path": "a.ts" } }),
        ),
        result("t2", "ok", serde_json::Value::Null),
        json!({ "type": "system", "subtype": "compact_boundary", "compactMetadata": { "preTokens": 9, "postTokens": 3 } }),
        json!({
            "type": "user",
            "isCompactSummary": true,
            "timestamp": "2026-04-01T10:00:07Z",
            "message": { "role": "user", "content": "This session is being continued" }
        }),
        assistant(
            "m4",
            json!({ "type": "tool_use", "id": "t3", "name": "TaskUpdate", "input": { "taskId": "1", "status": "completed" } }),
        ),
        result(
            "t3",
            "Updated task #1 status",
            json!({ "success": true, "taskId": "1" }),
        ),
        assistant("m5", json!({ "type": "text", "text": "Fixed." })),
    ];
    let parsed = parse_claude_records(&lines, None, 1000, 2000).unwrap();
    assert_eq!(parsed.turns.len(), 1);
    let events = told(CliSessionEngine::Claude, &parsed.turns[0]);
    let kinds: Vec<_> = events
        .iter()
        .map(|event| event["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "accepted",
            "running",
            "message",
            "tool_call",
            "item",
            "message",
            "item",
            "completed"
        ]
    );
    let steps = &events[6]["payload"]["item"]["steps"];
    assert_eq!(steps[0]["text"], "Find it");
    assert_eq!(steps[0]["status"], "completed");
    assert_eq!(events[7]["payload"]["text"], "Looking.\n\nFixed.");
}

#[test]
fn an_imported_codex_turn_keeps_its_plan_and_tells_a_failed_command() {
    let item = |payload: serde_json::Value| json!({ "type": "response_item", "payload": payload });
    let lines = vec![
        json!({ "type": "session_meta", "payload": { "id": "01a2662b-9001-71f1-a1fb-fa18b8e6e75c" } }),
        json!({ "type": "event_msg", "payload": { "type": "user_message", "message": "Go" } }),
        json!({ "type": "event_msg", "payload": { "type": "agent_reasoning", "text": "Hm" } }),
        item(json!({ "type": "reasoning", "summary": [{ "type": "summary_text", "text": "Hm" }] })),
        item(json!({
            "type": "function_call",
            "call_id": "p",
            "name": "update_plan",
            "arguments": "{\"plan\":[{\"step\":\"Look\",\"status\":\"in_progress\"}]}"
        })),
        item(
            json!({ "type": "function_call", "call_id": "c", "name": "shell", "arguments": "{}" }),
        ),
        item(json!({
            "type": "function_call_output",
            "call_id": "c",
            "output": "{\"output\":\"no such file\",\"metadata\":{\"exit_code\":1}}"
        })),
    ];
    let parsed = parse_codex_records(&lines, None, 1000, 2000).unwrap();
    let turn = &parsed.turns[0];
    assert_eq!(turn.reasoning_parts, ["Hm"]);
    assert_eq!(turn.tools.len(), 1);
    assert_eq!(turn.tools[0].error.as_deref(), Some("no such file"));
    assert_eq!(turn.steps.as_ref().unwrap().0[0].text, "Look");
}
