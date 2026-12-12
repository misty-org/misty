#![allow(
    clippy::disallowed_methods,
    reason = "tests read the fixtures in testdata and make throwaway folders"
)]
use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use engine::acp::{AcpAdapter, AcpSession};
use engine::adapter::{
    EngineSession, NativeSession, OpenSession, RequestAnswer, RollbackTarget, RuntimePolicy,
    Selection, SteerError, SteerInput, TurnInput,
};
use engine::approvals::{ApprovalDecision, Grant, OptionKind};
use engine::engine::AcpFlavor;
use engine::gate::{AskEverything, Gate, GateAsk, GateVerdict, SharedGate};
use engine::items::{InputIntent, ItemBody, ItemStatus};
use engine::modes::MistyMode;
use engine::output::{EngineOutput, TerminalOutcome, TurnTerminal};
use engine::replay::{FAKE_FOLDER_ENV, FAKE_TRANSCRIPT_ENV};
use engine::transport::{CommandSpec, LocalSpawner, ProcessControl, Spawned, Spawner};
use engine::{Item, OutputSink, RequestId, ThreadId, TurnId};
use futures_util::future::BoxFuture;
use serde_json::Value;
use tokio::sync::mpsc;

struct Recording {
    specs: Mutex<Vec<CommandSpec>>,
    controls: Mutex<Vec<Arc<dyn ProcessControl>>>,
}

struct RecordingSpawner(Arc<Recording>);

impl Spawner for RecordingSpawner {
    fn spawn(&self, spec: CommandSpec) -> BoxFuture<'static, io::Result<Spawned>> {
        let recording = Arc::clone(&self.0);
        Box::pin(async move {
            recording.specs.lock().unwrap().push(spec.clone());
            let spawned = LocalSpawner.spawn(spec).await?;
            recording
                .controls
                .lock()
                .unwrap()
                .push(Arc::clone(&spawned.control));
            Ok(spawned)
        })
    }
}

#[derive(Default)]
struct Remembering {
    asks: Mutex<Vec<GateAsk>>,
    granted: Mutex<Vec<Grant>>,
}

impl Gate for Remembering {
    fn decide(&self, ask: GateAsk) -> BoxFuture<'static, GateVerdict> {
        self.asks.lock().unwrap().push(ask);
        Box::pin(async { GateVerdict::Ask })
    }

    fn granted(&self, grant: Grant) {
        self.granted.lock().unwrap().push(grant);
    }
}

struct Run {
    session: AcpSession,
    outputs: mpsc::UnboundedReceiver<EngineOutput>,
    seen: Vec<EngineOutput>,
    recording: Arc<Recording>,
    folder: tempfile::TempDir,
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/grok")
        .join(format!("{name}.ndjson"))
}

fn open(
    name: &str,
    mode: MistyMode,
    sandboxed: bool,
    gate: SharedGate,
    resume: Option<NativeSession>,
) -> Run {
    let folder = tempfile::tempdir().unwrap();
    let (send, outputs) = mpsc::unbounded_channel();
    let sink: OutputSink = Arc::new(move |output| {
        let _ = send.send(output);
    });
    let recording = Arc::new(Recording {
        specs: Mutex::new(Vec::new()),
        controls: Mutex::new(Vec::new()),
    });
    let adapter = AcpAdapter::new(
        AcpFlavor::Grok,
        Arc::new(RecordingSpawner(Arc::clone(&recording))),
        gate,
    )
    .with_interrupt_timeout(Duration::from_secs(5));
    let input = OpenSession {
        thread: ThreadId::from("thread-1"),
        folder: folder.path().to_path_buf(),
        extra_dirs: vec![],
        binary: PathBuf::from(env!("CARGO_BIN_EXE_fake-engine")),
        env: vec![
            (
                OsString::from(FAKE_TRANSCRIPT_ENV),
                fixture(name).into_os_string(),
            ),
            (
                OsString::from(FAKE_FOLDER_ENV),
                folder.path().as_os_str().to_owned(),
            ),
        ],
        resume,
        selection: Selection::default(),
        policy: RuntimePolicy::of(mode, sandboxed),
        mcp: Value::Null,
        system: None,
        budget_usd: None,
        args: vec![],
    };
    Run {
        session: adapter.open(input, sink),
        outputs,
        seen: Vec::new(),
        recording,
        folder,
    }
}

fn turn(id: &str, text: &str) -> TurnInput {
    TurnInput {
        turn: TurnId::from(id),
        text: text.into(),
        attachments: vec![],
        sender: "ana".into(),
        intent: InputIntent::TurnStart,
    }
}

impl Run {
    async fn until<T>(&mut self, mut found: impl FnMut(&EngineOutput) -> Option<T>) -> T {
        if let Some(value) = self.seen.iter().find_map(&mut found) {
            return value;
        }
        loop {
            let next = tokio::time::timeout(Duration::from_secs(20), self.outputs.recv())
                .await
                .expect("the engine went quiet")
                .expect("the session's outputs ended");
            let hit = found(&next);
            self.seen.push(next);
            if let Some(value) = hit {
                return value;
            }
        }
    }

    async fn terminal(&mut self, turn: &str) -> TurnTerminal {
        let turn = TurnId::from(turn);
        self.until(|output| match output {
            EngineOutput::Terminal(terminal) if terminal.turn_id == turn => Some(terminal.clone()),
            _ => None,
        })
        .await
    }

    async fn item(&mut self, test: impl Fn(&Item) -> bool) -> Item {
        self.until(|output| match output {
            EngineOutput::ItemUpserted(item) if test(item) => Some((**item).clone()),
            _ => None,
        })
        .await
    }

    async fn approval(&mut self) -> (RequestId, Item) {
        let item = self
            .item(|item| item.kind() == "approval_request" && item.status == ItemStatus::Waiting)
            .await;
        match &item.body {
            ItemBody::ApprovalRequest { request_id, .. } => (request_id.clone(), item.clone()),
            _ => unreachable!(),
        }
    }

    fn final_items(&self) -> Vec<Item> {
        let mut items: Vec<Item> = Vec::new();
        for output in &self.seen {
            if let EngineOutput::ItemUpserted(item) = output {
                match items.iter_mut().find(|kept| kept.id == item.id) {
                    Some(kept) => *kept = (**item).clone(),
                    None => items.push((**item).clone()),
                }
            }
        }
        items
    }

    fn args(&self) -> Vec<String> {
        self.recording.specs.lock().unwrap()[0].args_text()
    }

    async fn close(self) -> Vec<Option<i32>> {
        let controls = self.recording.controls.lock().unwrap().clone();
        Box::new(self.session).close().await;
        let mut codes = Vec::new();
        for control in controls {
            codes.push(control.wait().await);
        }
        codes
    }
}

fn assistant_text(items: &[Item]) -> String {
    items
        .iter()
        .filter_map(|item| match &item.body {
            ItemBody::AssistantMessage { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("")
}

fn tool(items: &[Item]) -> Item {
    items
        .iter()
        .find(|item| item.kind() == "tool")
        .cloned()
        .expect("a tool item")
}

#[tokio::test]
async fn a_plain_answer_streams_text_and_ends_the_turn() {
    let mut run = open(
        "plain_answer",
        MistyMode::Supervised,
        false,
        Arc::new(AskEverything),
        None,
    );
    run.session
        .start_turn(turn(
            "t1",
            "Reply with the single word apple and nothing else.",
        ))
        .await
        .unwrap();
    let terminal = run.terminal("t1").await;
    assert_eq!(terminal.outcome, TerminalOutcome::Completed);
    let items = run.final_items();
    assert!(assistant_text(&items).to_lowercase().contains("apple"));
    assert!(items.iter().any(|item| item.kind() == "reasoning"));
    assert!(items.iter().all(|item| item.status.is_terminal()));
    assert!(run
        .seen
        .iter()
        .any(|output| matches!(output, EngineOutput::UsageUpdated(usage) if usage.total > 0)));
    assert!(run.session.native_session().is_some());
    let args = run.args();
    assert_eq!(args.first().map(String::as_str), Some("agent"));
    assert_eq!(args.last().map(String::as_str), Some("stdio"));
    assert!(!args.contains(&"--always-approve".to_owned()));
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn accept_edits_is_not_offered_so_grok_runs_supervised() {
    let mut run = open(
        "plain_answer",
        MistyMode::AcceptEdits,
        true,
        Arc::new(AskEverything),
        None,
    );
    run.session
        .start_turn(turn(
            "t1",
            "Reply with the single word apple and nothing else.",
        ))
        .await
        .unwrap();
    run.terminal("t1").await;
    assert!(!run.args().contains(&"--always-approve".to_owned()));
    run.close().await;
}

#[tokio::test]
async fn a_command_asks_with_the_engines_own_options_and_runs_once_allowed() {
    let gate = Arc::new(Remembering::default());
    let mut run = open(
        "command_allow_once",
        MistyMode::Supervised,
        false,
        gate.clone(),
        None,
    );
    run.session
        .start_turn(turn(
            "t1",
            "Run the shell command `python3 -c 'print(6*7)'` and reply with its output only.",
        ))
        .await
        .unwrap();
    let (request, card) = run.approval().await;
    match &card.body {
        ItemBody::ApprovalRequest {
            options,
            target_item,
            ..
        } => {
            assert_eq!(options.len(), 4);
            assert!(options
                .iter()
                .any(|option| option.id == "allow-once" && option.kind == OptionKind::AllowOnce));
            assert!(target_item.is_some());
        }
        _ => unreachable!(),
    }
    let asked = gate.asks.lock().unwrap()[0].clone();
    assert_eq!(asked.kind, engine::approvals::RequestKind::Command);
    assert_eq!(
        asked.rule.as_deref(),
        Some("execute:python3 -c 'print(6*7)'")
    );
    run.session
        .answer(
            request,
            RequestAnswer::Approval(ApprovalDecision::AllowAlways),
        )
        .await
        .unwrap();
    assert_eq!(run.terminal("t1").await.outcome, TerminalOutcome::Completed);
    let items = run.final_items();
    let command = tool(&items);
    assert_eq!(command.status, ItemStatus::Completed);
    match &command.body {
        ItemBody::Tool { input, output, .. } => {
            assert_eq!(input["command"], "python3 -c 'print(6*7)'");
            assert!(output.as_ref().unwrap().to_string().contains("42"));
        }
        _ => unreachable!(),
    }
    let granted = gate.granted.lock().unwrap().clone();
    assert_eq!(granted.len(), 1);
    assert_eq!(granted[0].rule, "execute:python3 -c 'print(6*7)'");
    assert!(assistant_text(&items).contains("42"));
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn a_denied_edit_fails_its_row_and_grok_ends_the_turn() {
    let mut run = open(
        "edit_rejected",
        MistyMode::Supervised,
        false,
        Arc::new(AskEverything),
        None,
    );
    run.session
        .start_turn(turn("t1", "Create a file named notes.txt containing the word pear. If you are not allowed to, reply with the word refused and stop."))
        .await
        .unwrap();
    let (request, _) = run.approval().await;
    run.session
        .answer(
            request,
            RequestAnswer::Approval(ApprovalDecision::DenyWithNote("Not now".into())),
        )
        .await
        .unwrap();
    assert_eq!(run.terminal("t1").await.outcome, TerminalOutcome::Cancelled);
    let items = run.final_items();
    assert_eq!(tool(&items).status, ItemStatus::Failed);
    let card = items
        .iter()
        .find(|item| item.kind() == "approval_request")
        .unwrap();
    match &card.body {
        ItemBody::ApprovalRequest { answer, .. } => assert_eq!(
            answer.as_ref().unwrap().decision,
            ApprovalDecision::DenyWithNote("Not now".into())
        ),
        _ => unreachable!(),
    }
    assert!(!run.folder.path().join("notes.txt").exists());
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn full_access_uses_grok_s_own_flag_and_writes_through_the_client() {
    let mut run = open(
        "edit_always_approve",
        MistyMode::FullAccess,
        true,
        Arc::new(AskEverything),
        None,
    );
    run.session
        .start_turn(turn(
            "t1",
            "Create a file named notes.txt containing the word pear, then reply with the word done.",
        ))
        .await
        .unwrap();
    assert_eq!(run.terminal("t1").await.outcome, TerminalOutcome::Completed);
    let args = run.args();
    assert!(args.contains(&"--always-approve".to_owned()));
    let env = run.recording.specs.lock().unwrap()[0].env.clone();
    assert!(env
        .iter()
        .any(|(key, value)| key == "GROK_SANDBOX" && value == "workspace"));
    let written = std::fs::read_to_string(run.folder.path().join("notes.txt")).unwrap();
    assert_eq!(written, "pear");
    assert!(!run
        .final_items()
        .iter()
        .any(|item| item.kind() == "approval_request"));
    assert_eq!(run.close().await, vec![Some(1)]);
}

#[tokio::test]
async fn full_access_is_not_offered_outside_misty_s_folder_sandbox() {
    let mut run = open(
        "plain_answer",
        MistyMode::FullAccess,
        false,
        Arc::new(AskEverything),
        None,
    );
    run.session
        .start_turn(turn(
            "t1",
            "Reply with the single word apple and nothing else.",
        ))
        .await
        .unwrap();
    run.terminal("t1").await;
    assert!(!run.args().contains(&"--always-approve".to_owned()));
    run.close().await;
}

#[tokio::test]
async fn stop_during_a_tool_cancels_the_prompt_and_settles_the_row() {
    let mut run = open(
        "cancel_during_tool",
        MistyMode::Supervised,
        false,
        Arc::new(AskEverything),
        None,
    );
    run.session
        .start_turn(turn(
            "t1",
            "Run the shell command `sleep 30` and then reply with the word awake.",
        ))
        .await
        .unwrap();
    run.item(|item| item.kind() == "tool").await;
    run.session.interrupt(TurnId::from("t1")).await.unwrap();
    assert_eq!(
        run.terminal("t1").await.outcome,
        TerminalOutcome::Interrupted
    );
    let items = run.final_items();
    assert_eq!(tool(&items).status, ItemStatus::Interrupted);
    assert!(items.iter().all(|item| item.status.is_terminal()));
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn a_stored_session_is_loaded_without_its_history_leaking_into_the_turn() {
    let mut run = open(
        "resume_load",
        MistyMode::Supervised,
        false,
        Arc::new(AskEverything),
        Some(NativeSession {
            session_id: "01a2661a-a4db-7342-b5c6-6e9c52cca85e".into(),
            ..NativeSession::default()
        }),
    );
    run.session
        .start_turn(turn(
            "t1",
            "Which word did I ask you to remember? Reply with that word only.",
        ))
        .await
        .unwrap();
    assert_eq!(run.terminal("t1").await.outcome, TerminalOutcome::Completed);
    let text = assistant_text(&run.final_items()).to_lowercase();
    assert!(text.contains("plum"), "{text}");
    assert!(!text.contains("ok"), "{text}");
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn steering_is_refused_and_rewinding_a_turn_is_refused_before_anything_changes() {
    let mut run = open(
        "plain_answer",
        MistyMode::Supervised,
        false,
        Arc::new(AskEverything),
        None,
    );
    run.session
        .start_turn(turn(
            "t1",
            "Reply with the single word apple and nothing else.",
        ))
        .await
        .unwrap();
    let steer = run
        .session
        .steer(SteerInput {
            turn: TurnId::from("t1"),
            text: "also say pear".into(),
            attachments: vec![],
            sender: "ana".into(),
            client_message_id: "m1".into(),
        })
        .await;
    assert_eq!(steer, Err(SteerError::Unsupported));
    run.terminal("t1").await;
    let rewind = run
        .session
        .rollback(RollbackTarget::BeforeTurn {
            turn: TurnId::from("t1"),
            native_turn: None,
            native_message: None,
        })
        .await;
    assert!(rewind.is_err());
    assert!(run.session.native_session().is_some());
    run.close().await;
}

#[tokio::test]
async fn antigravity_sets_its_model_level_and_mode_then_asks_through_a_form() {
    let folder = tempfile::tempdir().unwrap();
    let (send, outputs) = mpsc::unbounded_channel();
    let sink: OutputSink = Arc::new(move |output| {
        let _ = send.send(output);
    });
    let recording = Arc::new(Recording {
        specs: Mutex::new(Vec::new()),
        controls: Mutex::new(Vec::new()),
    });
    let adapter = AcpAdapter::new(
        AcpFlavor::Agy,
        Arc::new(RecordingSpawner(Arc::clone(&recording))),
        Arc::new(AskEverything),
    );
    let transcript =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/agy/question_form.ndjson");
    let input = OpenSession {
        thread: ThreadId::from("thread-1"),
        folder: folder.path().to_path_buf(),
        extra_dirs: vec![],
        binary: PathBuf::from(env!("CARGO_BIN_EXE_fake-engine")),
        env: vec![
            (
                OsString::from(FAKE_TRANSCRIPT_ENV),
                transcript.into_os_string(),
            ),
            (
                OsString::from(FAKE_FOLDER_ENV),
                folder.path().as_os_str().to_owned(),
            ),
        ],
        resume: None,
        selection: Selection::new(Some("gemini-3-flash".into()), Some("high".into()), None),
        policy: RuntimePolicy::of(MistyMode::AcceptEdits, false),
        mcp: Value::Null,
        system: None,
        budget_usd: None,
        args: vec![],
    };
    let mut run = Run {
        session: adapter.open(input, sink),
        outputs,
        seen: Vec::new(),
        recording,
        folder,
    };
    run.session
        .start_turn(turn("t1", "Ask me which file to make."))
        .await
        .unwrap();
    let question = run
        .item(|item| item.kind() == "input_request" && item.status == ItemStatus::Waiting)
        .await;
    let request = question.body.request_id().cloned().unwrap();
    match &question.body {
        ItemBody::InputRequest { questions, .. } => {
            assert_eq!(questions[0].question, "Which file should I make?");
            assert_eq!(questions[0].options.len(), 2);
        }
        _ => unreachable!(),
    }
    run.session
        .answer(
            request,
            RequestAnswer::Input(serde_json::json!({ "Which file should I make?": "notes.txt" })),
        )
        .await
        .unwrap();
    assert_eq!(run.terminal("t1").await.outcome, TerminalOutcome::Completed);
    assert!(run.seen.iter().any(|output| matches!(
        output,
        EngineOutput::SessionUpdated(record)
            if record.model.as_deref() == Some("gemini-3-flash-high")
    )));
    assert_eq!(run.args(), ["acp", "--process-per-session"]);
    assert!(
        run.session
            .live_capabilities()
            .sessions
            .supports_runtime_mode_switch_in_session
    );
    assert_eq!(run.close().await, vec![Some(0)]);
}
