use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::translate::State;
use super::{build_command, JsonlSession};
use crate::engine::engine::EngineKind;
use crate::engine::gate::AskEverything;
use crate::engine::harness::{EngineSession, OpenSession, RuntimePolicy, Selection, TurnInput};
use crate::engine::ids::{ThreadId, TurnId};
use crate::engine::items::{FileChangeKind, InputIntent, Item, ItemBody, ItemStatus};
use crate::engine::modes::MistyMode;
use crate::engine::output::{DeltaField, EngineOutput, TerminalOutcome};
use crate::engine::process::Setup;
use crate::engine::providers::pi::Effect;
use crate::engine::transport::{CommandSpec, ProcessControl, Spawned, Spawner};

#[test]
fn amp_stream_json_replay_emits_session_deltas_tools_usage_and_terminal() {
    let mut state = State::new(EngineKind::AMP, ThreadId::from("thr-amp"), None);
    let input = TurnInput {
        turn: TurnId::from("turn-1"),
        text: "Fix bug".into(),
        attachments: Vec::new(),
        sender: "user".into(),
        intent: InputIntent::TurnStart,
    };
    let mut all = state.begin_turn(&input, 1000);
    let lines = [
        r#"{"type":"system","subtype":"init","session_id":"cur-sess-1","model":"claude-4-sonnet"}"#,
        r#"{"type":"content_block_delta","delta":{"thinking":"Checking files"}}"#,
        r#"{"type":"tool_call","subtype":"started","call_id":"call-1","name":"read_file","input":{"path":"src/main.rs"}}"#,
        r#"{"type":"tool_call","subtype":"completed","call_id":"call-1","result":{"ok":true}}"#,
        r#"{"type":"content_block_delta","delta":{"text":"Fixed "}}"#,
        r#"{"type":"content_block_delta","delta":{"text":"the bug."}}"#,
        r#"{"type":"result","subtype":"success","session_id":"cur-sess-1","usage":{"input_tokens":120,"output_tokens":45},"total_cost_usd":0.002}"#,
    ];
    for (idx, line) in lines.iter().enumerate() {
        all.extend(state.on_message(&serde_json::from_str(line).unwrap(), 1001 + idx as i64));
    }

    assert_eq!(state.native_session(), Some("cur-sess-1"));
    assert!(all.iter().any(|out| matches!(
        out,
        EngineOutput::SessionUpdated(rec)
            if rec.native_session_id.as_deref() == Some("cur-sess-1")
                && rec.model.as_deref() == Some("claude-4-sonnet")
    )));
    assert!(all.iter().any(|out| matches!(
        out,
        EngineOutput::ItemDelta(delta)
            if delta.field == DeltaField::Text && delta.chunk == "the bug."
    )));
    assert!(all.iter().any(|out| matches!(
        out,
        EngineOutput::ItemUpserted(item)
            if matches!(&item.body, ItemBody::Tool { name, output: Some(_), .. } if name == "read_file")
                && item.status == ItemStatus::Completed
    )));
    assert!(all.iter().any(|out| matches!(
        out,
        EngineOutput::UsageUpdated(usage)
            if usage.input_uncached == 120 && usage.output == 45
    )));
    assert!(all.iter().any(|out| matches!(
        out,
        EngineOutput::Terminal(term) if term.outcome == TerminalOutcome::Completed
    )));
}

#[test]
fn pi_rpc_replay_translates_message_updates_tools_and_agent_end() {
    let mut state = State::new(EngineKind::PI, ThreadId::from("thr-pi"), None);
    let input = TurnInput {
        turn: TurnId::from("turn-pi-1"),
        text: "Run tests".into(),
        attachments: Vec::new(),
        sender: "user".into(),
        intent: InputIntent::TurnStart,
    };
    let mut all = state.begin_turn(&input, 2000);
    let lines = [
        r#"{"type":"session_start","sessionId":"pi-sess-7","model":"claude-sonnet-4"}"#,
        r#"{"type":"tool_execution_start","toolCallId":"t1","toolName":"bash","args":{"cmd":"cargo test"}}"#,
        r#"{"type":"tool_execution_end","toolCallId":"t1","result":{"exit":0},"isError":false}"#,
        r#"{"type":"message_update","assistantMessageEvent":{"type":"text_delta","delta":"All tests pass."}}"#,
        r#"{"type":"agent_end","usage":{"inputTokens":80,"outputTokens":20}}"#,
    ];
    for (idx, line) in lines.iter().enumerate() {
        all.extend(state.on_message(&serde_json::from_str(line).unwrap(), 2001 + idx as i64));
    }

    assert_eq!(state.native_session(), Some("pi-sess-7"));
    assert!(all.iter().any(|out| matches!(
        out,
        EngineOutput::ItemUpserted(item)
            if matches!(&item.body, ItemBody::AssistantMessage { text, streaming: false } if text == "All tests pass.")
    )));
    assert!(all.iter().any(|out| matches!(
        out,
        EngineOutput::Terminal(term) if term.outcome == TerminalOutcome::Completed
    )));
}

fn pi_state() -> State {
    let mut state = State::new(EngineKind::PI, ThreadId::from("thr-pi"), None);
    let input = TurnInput {
        turn: TurnId::from("turn-1"),
        text: "Go".into(),
        attachments: Vec::new(),
        sender: "user".into(),
        intent: InputIntent::TurnStart,
    };
    state.begin_turn(&input, 1);
    state
}

fn told(state: &mut State, lines: &[Value]) -> Vec<EngineOutput> {
    lines
        .iter()
        .flat_map(|line| state.on_message(line, 2))
        .collect()
}

/// The last a step was shown as.
fn last<'a>(all: &'a [EngineOutput], kind: &str) -> &'a Item {
    all.iter()
        .rev()
        .filter_map(EngineOutput::item)
        .find(|item| item.kind() == kind)
        .unwrap_or_else(|| panic!("no {kind}"))
}

fn words(text: &str) -> Value {
    json!([{ "type": "text", "text": text }])
}

#[test]
fn pi_commands_stream_what_is_new_and_keep_their_exit_code() {
    let mut state = pi_state();
    let update = |text: &str, total: u64| json!({ "type": "tool_execution_update", "toolCallId": "c", "toolName": "bash", "partialResult": { "content": words(text), "details": { "truncation": { "totalBytes": total } } } });
    let all = told(
        &mut state,
        &[
            json!({ "type": "tool_execution_start", "toolCallId": "c", "toolName": "bash", "args": { "command": "make" } }),
            update("one\n", 4),
            update("one\ntwo\n", 8),
            update("one\ntwo\n", 8),
            json!({ "type": "tool_execution_end", "toolCallId": "c", "toolName": "bash", "isError": true, "result": { "content": words("one\ntwo\n\nCommand exited with code 2") } }),
        ],
    );
    let chunks: Vec<&str> = all
        .iter()
        .filter_map(|out| match out {
            EngineOutput::ItemDelta(delta) if delta.field == DeltaField::Output => {
                Some(delta.chunk.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(chunks, ["one\n", "two\n"]);
    let item = last(&all, "command");
    assert_eq!(item.status, ItemStatus::Failed);
    assert!(matches!(
        &item.body,
        ItemBody::Command { command, exit_code: Some(2), failed_output: true, .. } if command == "make"
    ));
}

#[test]
fn pi_edits_show_their_diff_and_failures_their_reason() {
    let mut state = pi_state();
    let patch = "--- a.ts\n+++ a.ts\n@@ -1 +1,2 @@\n-old\n+new\n+more\n";
    let all = told(
        &mut state,
        &[
            json!({ "type": "tool_execution_start", "toolCallId": "e", "toolName": "edit", "args": { "path": "a.ts" } }),
            json!({ "type": "tool_execution_end", "toolCallId": "e", "toolName": "edit", "result": { "content": words("Done"), "details": { "patch": patch } } }),
        ],
    );
    assert!(matches!(
        &last(&all, "file_change").body,
        ItemBody::FileChange { additions: Some(2), deletions: Some(1), diff: Some(diff), changes, .. }
            if diff == patch && changes[0].kind == FileChangeKind::Update
    ));

    let all = told(
        &mut state,
        &[
            json!({ "type": "tool_execution_start", "toolCallId": "w", "toolName": "write", "args": { "path": "b.ts", "content": "a\nb\n" } }),
            json!({ "type": "tool_execution_end", "toolCallId": "w", "toolName": "write", "result": { "content": words("Wrote b.ts") } }),
        ],
    );
    assert!(matches!(
        &last(&all, "file_change").body,
        ItemBody::FileChange { diff: Some(diff), .. } if diff == "@@ -0,0 +1,2 @@\n+a\n+b\n"
    ));

    let all = told(
        &mut state,
        &[
            json!({ "type": "tool_execution_start", "toolCallId": "f", "toolName": "edit", "args": { "path": "c.ts" } }),
            json!({ "type": "tool_execution_end", "toolCallId": "f", "toolName": "edit", "isError": true, "result": { "content": words("No such text") } }),
        ],
    );
    let failed = last(&all, "tool");
    assert_eq!(failed.status, ItemStatus::Failed);
    assert!(matches!(
        &failed.body,
        ItemBody::Tool { name, output: Some(output), .. } if name == "edit" && output["content"] == "No such text"
    ));
}

#[test]
fn pi_results_are_plain_text_and_stopped_steps_are_interrupted() {
    let mut state = pi_state();
    let start = json!({ "type": "tool_execution_start", "toolCallId": "r", "toolName": "read", "args": { "path": "a" } });
    let end = json!({ "type": "tool_execution_end", "toolCallId": "r", "toolName": "read", "result": { "content": words("hi") } });
    let all = told(&mut state, &[start, end]);
    assert!(matches!(
        &last(&all, "tool").body,
        ItemBody::Tool { output: Some(output), .. } if output == "hi"
    ));

    let start = json!({ "type": "tool_execution_start", "toolCallId": "s", "toolName": "bash", "args": { "command": "sleep 9" } });
    told(&mut state, &[start]);
    state.mark_stopped();
    let end = json!({ "type": "tool_execution_end", "toolCallId": "s", "toolName": "bash", "isError": true, "result": { "content": words("Command aborted") } });
    let all = told(&mut state, &[end]);
    assert_eq!(last(&all, "command").status, ItemStatus::Interrupted);
}

#[test]
fn pi_text_ends_as_pi_settled_on_it() {
    let mut state = pi_state();
    let event = |kind: &str, at: u64, more: Value| {
        let mut event = json!({ "type": kind, "contentIndex": at });
        for (key, value) in more.as_object().unwrap() {
            event[key] = value.clone();
        }
        json!({ "type": "message_update", "assistantMessageEvent": event })
    };
    let all = told(
        &mut state,
        &[
            event("thinking_start", 0, json!({})),
            event("thinking_end", 0, json!({ "content": "Hmm" })),
            event("text_start", 1, json!({})),
            event("text_delta", 1, json!({ "delta": "lost" })),
            event("text_start", 1, json!({})),
            event("text_delta", 1, json!({ "delta": "Hel" })),
            event("text_end", 1, json!({ "content": "Hello" })),
            event("text_delta", 2, json!({ "delta": "Next" })),
        ],
    );
    assert!(matches!(
        &last(&all, "reasoning").body,
        ItemBody::Reasoning { text, streaming: false } if text == "Hmm"
    ));
    let texts: Vec<&str> = all
        .iter()
        .filter_map(EngineOutput::item)
        .filter_map(|item| match &item.body {
            ItemBody::AssistantMessage {
                text,
                streaming: false,
            } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["Hello"]);
}

#[test]
fn pi_compaction_retries_and_context_are_shown() {
    let mut state = pi_state();
    state.pi_context_window(Some(200_000));
    let all = told(
        &mut state,
        &[
            json!({ "type": "message_end", "message": { "role": "assistant", "stopReason": "error", "errorMessage": "Busy", "usage": { "input": 5, "totalTokens": 900 } } }),
            json!({ "type": "auto_retry_start", "attempt": 1, "maxAttempts": 3, "delayMs": 100, "errorMessage": "Busy" }),
        ],
    );
    let retry = last(&all, "error");
    assert_eq!(retry.status, ItemStatus::Running);
    assert!(matches!(
        &retry.body,
        ItemBody::Error { retry: Some(retry), .. }
            if retry.attempt == 1 && retry.max_attempts == Some(3) && retry.at_ms == Some(102)
    ));
    assert!(all.iter().any(|out| matches!(
        out,
        EngineOutput::UsageUpdated(usage)
            if usage.context_used == Some(900) && usage.context_window == Some(200_000)
    )));

    let all = told(
        &mut state,
        &[
            json!({ "type": "auto_retry_end", "success": true, "attempt": 1 }),
            json!({ "type": "compaction_start", "reason": "threshold" }),
            json!({ "type": "compaction_end", "result": { "summary": "So far", "tokensBefore": 900, "estimatedTokensAfter": 90 } }),
            json!({ "type": "agent_settled" }),
        ],
    );
    assert_eq!(last(&all, "error").status, ItemStatus::Completed);
    let compacted = last(&all, "compaction");
    assert_eq!(compacted.status, ItemStatus::Completed);
    assert!(matches!(
        &compacted.body,
        ItemBody::Compaction { before_tokens: Some(900), after_tokens: Some(90), summary: Some(text) } if text == "So far"
    ));
    assert!(all.iter().any(|out| matches!(
        out,
        EngineOutput::Terminal(end) if end.outcome == TerminalOutcome::Completed
    )));
}

#[test]
fn pi_tries_again_in_one_row_and_says_why_it_gave_up() {
    let mut state = pi_state();
    let all = told(
        &mut state,
        &[
            json!({ "type": "auto_retry_start", "attempt": 1, "maxAttempts": 2, "errorMessage": "Busy" }),
            json!({ "type": "auto_retry_start", "attempt": 2, "maxAttempts": 2, "errorMessage": "Busy" }),
            json!({ "type": "auto_retry_end", "success": false, "attempt": 2, "finalError": "Still busy" }),
            json!({ "type": "agent_settled" }),
        ],
    );
    let rows: std::collections::HashSet<_> = all
        .iter()
        .filter_map(EngineOutput::item)
        .filter(|item| item.kind() == "error")
        .map(|item| item.id.clone())
        .collect();
    assert_eq!(rows.len(), 1);
    let row = last(&all, "error");
    assert_eq!(row.status, ItemStatus::Failed);
    assert!(matches!(
        &row.body,
        ItemBody::Error { failure, retry: Some(retry) }
            if failure.message == "Still busy" && retry.attempt == 2
    ));
}

#[test]
fn what_a_pi_extension_tells_late_belongs_to_the_turn_before() {
    let mut state = pi_state();
    let late = json!({ "type": "extension_error", "extensionPath": "/x/notes.ts", "event": "agent_end", "error": "Oops" });
    let all = told(&mut state, &[json!({ "type": "agent_settled" }), late]);
    let notice = last(&all, "notice");
    assert_eq!(notice.turn_id, TurnId::from("turn-1"));
    assert!(matches!(&notice.body, ItemBody::Notice { message, .. } if message.contains("Oops")));
}

#[test]
fn pi_makes_the_chat_shorter_with_its_own_command() {
    let mut state = pi_state();
    let line = |state: &mut State, text: &str| -> Value {
        serde_json::from_str(&state.pi_prompt(text, Vec::new())).unwrap()
    };
    assert_eq!(line(&mut state, "/compacts")["type"], "prompt");
    assert!(!state.pi_compacts());
    let asked = line(&mut state, "/compact keep the plan");
    assert_eq!(asked["type"], "compact");
    assert_eq!(asked["customInstructions"], "keep the plan");
    assert!(state.pi_compacts());
    let refused = json!({ "type": "response", "command": "compact", "success": false, "error": "Nothing to compact" });
    let all = told(&mut state, &[refused]);
    assert!(all.iter().any(|out| matches!(
        out,
        EngineOutput::Terminal(end) if matches!(
            &end.outcome,
            TerminalOutcome::Failed { failure } if failure.message == "Nothing to compact"
        )
    )));
}

#[test]
fn a_message_pi_is_too_busy_for_is_sent_again() {
    let mut state = pi_state();
    let line = state.pi_prompt("hello", Vec::new());
    let refused = json!({ "type": "response", "command": "prompt", "success": false, "error": "Cannot submit a prompt while compaction is in progress." });
    assert!(state.pi_prompt_waits(&refused));
    let over = json!({ "type": "compaction_end" });
    assert_eq!(state.pi_prompt_again(&over), Some(line));
    assert_eq!(state.pi_prompt_again(&over), None);
}

#[test]
fn pi_helpers_are_closed_with_their_call() {
    let mut state = pi_state();
    let one = json!({ "agent": "scout", "task": "Look around", "exitCode": 0 });
    let all = told(
        &mut state,
        &[
            json!({ "type": "tool_execution_start", "toolCallId": "h", "toolName": "subagent", "args": {} }),
            json!({ "type": "tool_execution_update", "toolCallId": "h", "toolName": "subagent", "partialResult": { "details": { "results": [one] } } }),
        ],
    );
    assert_eq!(last(&all, "subagent").status, ItemStatus::Running);
    let end = json!({ "type": "tool_execution_end", "toolCallId": "h", "toolName": "subagent", "isError": true, "result": { "content": words("Refused"), "details": {} } });
    let all = told(&mut state, &[end]);
    let helper = last(&all, "subagent");
    assert_eq!(helper.status, ItemStatus::Failed);
    assert_eq!(helper.title.as_deref(), Some("scout: Look around"));
    assert!(matches!(
        &helper.body,
        ItemBody::Subagent { result: Some(result), .. } if result == "Refused"
    ));
}

fn runs(state: &str, steps: &[(&str, &str)]) -> Value {
    let steps: Vec<Value> = steps
        .iter()
        .map(|(id, state)| json!({ "id": id, "kind": "step", "agent": "scout", "state": state }))
        .collect();
    let told = json!({ "runs": [{ "id": "run-1", "state": state, "children": steps }] });
    json!({ "method": "setWidget", "widgetKey": "subagent-async", "widgetLines": [format!("PI_SUBAGENT_ASYNC_JSON:{told}")] })
}

fn outputs(effects: Vec<Effect>) -> Vec<EngineOutput> {
    effects
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Out(output) => Some(output),
            _ => None,
        })
        .collect()
}

#[test]
fn pi_runs_in_the_background_outlive_their_turn_and_wake_pi() {
    let mut state = pi_state();
    state.pi_asks(&runs("running", &[("a", "running"), ("b", "running")]), 2);
    let all = told(
        &mut state,
        &[
            json!({ "type": "tool_execution_start", "toolCallId": "h", "toolName": "subagent", "args": { "task": "Look" } }),
            json!({ "type": "tool_execution_end", "toolCallId": "h", "toolName": "subagent", "result": { "content": words("Started"), "details": { "asyncId": "run-1", "results": [] } } }),
            json!({ "type": "agent_settled" }),
        ],
    );
    let told_at = all
        .iter()
        .position(|out| matches!(out, EngineOutput::BackgroundWork { pending: 2 }));
    let ended_at = all
        .iter()
        .position(|out| matches!(out, EngineOutput::Terminal(_)));
    assert!(told_at.unwrap() < ended_at.unwrap());
    assert_eq!(last(&all, "subagent").status, ItemStatus::Running);
    assert_eq!(state.pi_pending(), 2);

    // The run is said to be over once before its last helper is.
    let all = outputs(state.pi_asks(&runs("complete", &[("a", "failed"), ("b", "running")]), 3));
    assert_eq!(last(&all, "subagent").status, ItemStatus::Failed);
    assert_eq!(last(&all, "subagent").turn_id, TurnId::from("turn-1"));
    assert_eq!(state.pi_pending(), 1);
    let effects = state.pi_asks(&runs("complete", &[("a", "failed"), ("b", "complete")]), 4);
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::NoWake { .. })));
    assert_eq!(state.pi_pending(), 1);

    let all = told(&mut state, &[json!({ "type": "agent_start" })]);
    assert!(all.iter().any(|out| matches!(
        out,
        EngineOutput::TurnUpdated(record) if record.turn_id == TurnId::from("turn-1+1")
    )));
    assert_eq!(state.pi_pending(), 0);
}

#[test]
fn a_pi_command_in_the_background_ends_in_its_own_turn() {
    let mut state = pi_state();
    told(
        &mut state,
        &[
            json!({ "type": "tool_execution_start", "toolCallId": "b", "toolName": "bash", "parentToolCallId": "code", "args": { "command": "serve" } }),
            json!({ "type": "agent_settled" }),
        ],
    );
    assert_eq!(state.pi_pending(), 1);
    let all = told(
        &mut state,
        &[
            json!({ "type": "tool_execution_update", "toolCallId": "b", "toolName": "bash", "partialResult": { "content": words("up") } }),
            json!({ "type": "tool_execution_end", "toolCallId": "b", "toolName": "bash", "result": { "content": words("up, down") } }),
        ],
    );
    let ended = last(&all, "command");
    assert_eq!(
        (ended.status, ended.turn_id.as_str()),
        (ItemStatus::Completed, "turn-1")
    );
    assert_eq!(state.pi_pending(), 0);

    told(
        &mut state,
        &[
            json!({ "type": "agent_start" }),
            json!({ "type": "tool_execution_start", "toolCallId": "c", "toolName": "bash", "parentToolCallId": "code", "args": { "command": "serve" } }),
            json!({ "type": "agent_settled" }),
        ],
    );
    let all = state.on_process_exit(Some(0), 9);
    assert_eq!(last(&all, "command").status, ItemStatus::Interrupted);
    assert_eq!(state.pi_pending(), 0);
}

fn session_in(folder: &str, mode: MistyMode) -> OpenSession {
    OpenSession {
        thread: ThreadId::from("t1"),
        folder: PathBuf::from(folder),
        extra_dirs: Vec::new(),
        binary: PathBuf::from("agent"),
        env: Vec::new(),
        resume: None,
        selection: Selection::default(),
        policy: RuntimePolicy::of(mode, false),
        mcp: json!(null),
        system: None,
        budget_usd: None,
        args: Vec::new(),
    }
}

#[test]
fn amp_and_pi_are_started_their_own_way() {
    let mut open = session_in("/tmp/repo", MistyMode::FullAccess);
    open.args = vec!["--execute".into(), "--stream-json".into()];
    let args = |kind, session| build_command(kind, &open, session).args_text();
    assert_eq!(
        args(EngineKind::AMP, Some("T-9")),
        [
            "threads",
            "continue",
            "T-9",
            "--execute",
            "--stream-json",
            "--dangerously-allow-all"
        ]
    );
    open.args = Vec::new();
    open.selection = Selection::new(Some("opus".into()), Some("default".into()), None);
    let args = build_command(EngineKind::PI, &open, Some("s-1")).args_text();
    assert_eq!(
        args,
        ["--mode", "rpc", "--model", "opus", "--session", "s-1"]
    );
}

struct MockControl;

impl ProcessControl for MockControl {
    fn kill(&self) -> BoxFuture<'static, ()> {
        Box::pin(async {})
    }

    fn wait(&self) -> BoxFuture<'static, Option<i32>> {
        Box::pin(async { Some(0) })
    }
}

struct ReplaySpawner {
    lines: Vec<String>,
    heard: Arc<Mutex<String>>,
}

impl Spawner for ReplaySpawner {
    fn spawn(&self, _spec: CommandSpec) -> BoxFuture<'static, std::io::Result<Spawned>> {
        let payload = format!("{}\n", self.lines.join("\n"));
        let heard = Arc::clone(&self.heard);
        Box::pin(async move {
            let (stdin_tx, mut stdin_rx) = tokio::io::duplex(4096);
            let (mut stdout_tx, stdout_rx) = tokio::io::duplex(4096);
            // Like Amp, it reads the prompt to its end before it says anything.
            tokio::spawn(async move {
                let mut prompt = String::new();
                let _ = stdin_rx.read_to_string(&mut prompt).await;
                *heard.lock().unwrap() = prompt;
                let _ = stdout_tx.write_all(payload.as_bytes()).await;
                let _ = stdout_tx.shutdown().await;
            });
            Ok(Spawned {
                stdin: Box::new(stdin_tx),
                stdout: Box::new(stdout_rx),
                control: Arc::new(MockControl),
            })
        })
    }
}

#[tokio::test]
async fn amp_gets_its_prompt_and_runs_a_whole_turn() {
    let heard = Arc::default();
    let spawner = Arc::new(ReplaySpawner {
        heard: Arc::clone(&heard),
        lines: vec![
            r#"{"type":"system","subtype":"init","session_id":"s-live"}"#.into(),
            r#"{"type":"content_block_delta","delta":{"text":"Hello from stream-json"}}"#.into(),
            r#"{"type":"result","subtype":"success","session_id":"s-live"}"#.into(),
        ],
    });
    let setup = Setup::new(spawner, Arc::new(AskEverything));
    let captured = Arc::new(Mutex::new(Vec::new()));
    let sink_captured = Arc::clone(&captured);
    let (done_tx, mut done_rx) = tokio::sync::mpsc::unbounded_channel();
    let sink = Arc::new(move |out: EngineOutput| {
        let is_term = matches!(out, EngineOutput::Terminal(_));
        sink_captured.lock().unwrap().push(out);
        if is_term {
            let _ = done_tx.send(());
        }
    });
    let open = session_in("/tmp", MistyMode::AcceptEdits);
    let mut session = JsonlSession::open(setup, EngineKind::AMP, open, sink);
    session
        .start_turn(TurnInput {
            turn: TurnId::from("t-live-1"),
            text: "Say hi".into(),
            attachments: Vec::new(),
            sender: "user".into(),
            intent: InputIntent::TurnStart,
        })
        .await
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), done_rx.recv())
        .await
        .unwrap();
    assert_eq!(session.native_session().as_deref(), Some("s-live"));
    assert_eq!(*heard.lock().unwrap(), "Say hi\n");
    let outputs = captured.lock().unwrap();
    assert!(outputs.iter().any(|out| matches!(
        out,
        EngineOutput::Terminal(term) if term.outcome == TerminalOutcome::Completed
    )));
}
