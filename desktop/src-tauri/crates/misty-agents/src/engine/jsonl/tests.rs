use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;
use serde_json::json;
use tokio::io::AsyncWriteExt;

use super::translate::{JsonlProtocol, State};
use super::{build_command, JsonlAdapter};
use crate::engine::adapter::{EngineSession, OpenSession, RuntimePolicy, Selection, TurnInput};
use crate::engine::engine::EngineKind;
use crate::engine::ids::{ThreadId, TurnId};
use crate::engine::items::{InputIntent, ItemBody, ItemStatus};
use crate::engine::modes::MistyMode;
use crate::engine::output::{DeltaField, EngineOutput, TerminalOutcome};
use crate::engine::transport::{CommandSpec, ProcessControl, Spawned, Spawner};

#[test]
fn cursor_stream_json_replay_emits_session_deltas_tools_usage_and_terminal() {
    let mut state = State::new(
        EngineKind::CURSOR,
        JsonlProtocol::StreamJson,
        ThreadId::from("thr-cursor"),
        None,
    );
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
        all.extend(state.on_line(line, 1001 + idx as i64));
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
    let mut state = State::new(
        EngineKind::PI,
        JsonlProtocol::PiRpc,
        ThreadId::from("thr-pi"),
        None,
    );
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
        all.extend(state.on_line(line, 2001 + idx as i64));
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

#[test]
fn generic_jsonl_falls_back_to_plain_text_and_handles_errors() {
    let mut state = State::new(
        EngineKind::FX,
        JsonlProtocol::GenericJsonl,
        ThreadId::from("thr-fx"),
        None,
    );
    let input = TurnInput {
        turn: TurnId::from("turn-fx-1"),
        text: "Hello".into(),
        attachments: Vec::new(),
        sender: "user".into(),
        intent: InputIntent::TurnStart,
    };
    let mut all = state.begin_turn(&input, 3000);
    all.extend(state.on_line("Plain stdout line", 3001));
    all.extend(state.on_line(r#"{"delta":" + json delta"}"#, 3002));
    all.extend(state.on_process_exit(Some(0), 3003));

    assert!(all.iter().any(|out| matches!(
        out,
        EngineOutput::ItemUpserted(item)
            if matches!(&item.body, ItemBody::AssistantMessage { text, streaming: false } if text.contains("Plain stdout line") && text.contains("+ json delta"))
    )));
    assert!(all.iter().any(|out| matches!(
        out,
        EngineOutput::Terminal(term) if term.outcome == TerminalOutcome::Completed
    )));
}

#[test]
fn build_command_constructs_cursor_and_pi_args() {
    let open = OpenSession {
        thread: ThreadId::from("t1"),
        folder: PathBuf::from("/tmp/repo"),
        extra_dirs: Vec::new(),
        binary: PathBuf::from("cursor-agent"),
        env: Vec::new(),
        resume: None,
        selection: Selection::new(Some("claude-4-sonnet".into()), None, None),
        policy: RuntimePolicy::of(MistyMode::FullAccess, false),
        mcp: json!(null),
        system: None,
        budget_usd: None,
        args: Vec::new(),
    };
    let spec = build_command(
        EngineKind::CURSOR,
        JsonlProtocol::StreamJson,
        &open,
        Some("sess-9"),
        Some("Explain main.rs"),
    );
    let args: Vec<String> = spec
        .args
        .iter()
        .map(|s| s.to_string_lossy().into_owned())
        .collect();
    assert!(args.contains(&"--print".to_string()));
    assert!(args.contains(&"stream-json".to_string()));
    assert!(args.contains(&"--force".to_string()));
    assert!(args.windows(2).any(|w| w == ["--resume", "sess-9"]));
    assert!(args.windows(2).any(|w| w == ["--model", "claude-4-sonnet"]));
    assert_eq!(args.last().map(String::as_str), Some("Explain main.rs"));

    let pi_spec = build_command(EngineKind::PI, JsonlProtocol::PiRpc, &open, None, None);
    let pi_args: Vec<String> = pi_spec
        .args
        .iter()
        .map(|s| s.to_string_lossy().into_owned())
        .collect();
    assert!(pi_args.windows(2).any(|w| w == ["--mode", "rpc"]));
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
}

impl Spawner for ReplaySpawner {
    fn spawn(&self, _spec: CommandSpec) -> BoxFuture<'static, std::io::Result<Spawned>> {
        let payload = format!("{}\n", self.lines.join("\n"));
        Box::pin(async move {
            let (stdin_tx, _stdin_rx) = tokio::io::duplex(4096);
            let (mut stdout_tx, stdout_rx) = tokio::io::duplex(4096);
            tokio::spawn(async move {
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
async fn jsonl_adapter_runs_full_turn_over_mock_spawner() {
    let spawner = Arc::new(ReplaySpawner {
        lines: vec![
            r#"{"type":"system","subtype":"init","session_id":"s-live"}"#.into(),
            r#"{"type":"content_block_delta","delta":{"text":"Hello from stream-json"}}"#.into(),
            r#"{"type":"result","subtype":"success","session_id":"s-live"}"#.into(),
        ],
    });
    let adapter = JsonlAdapter::new(EngineKind::CURSOR, JsonlProtocol::StreamJson, spawner);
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
    let open = OpenSession {
        thread: ThreadId::from("thr-live"),
        folder: PathBuf::from("/tmp"),
        extra_dirs: Vec::new(),
        binary: PathBuf::from("cursor-agent"),
        env: Vec::new(),
        resume: None,
        selection: Selection::default(),
        policy: RuntimePolicy::of(MistyMode::AcceptEdits, false),
        mcp: json!(null),
        system: None,
        budget_usd: None,
        args: Vec::new(),
    };
    let mut session = adapter.open(open, sink);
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
    let outputs = captured.lock().unwrap();
    assert!(outputs.iter().any(|out| matches!(
        out,
        EngineOutput::Terminal(term) if term.outcome == TerminalOutcome::Completed
    )));
}
