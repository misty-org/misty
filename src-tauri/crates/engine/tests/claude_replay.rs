#![allow(
    clippy::disallowed_methods,
    reason = "tests read the fixtures in testdata and make throwaway folders"
)]
use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use engine::adapter::{
    Applied, EngineSession, ForkInput, NativeSession, OpenSession, PlanDecision, RequestAnswer,
    RollbackTarget, RuntimePolicy, Selection, SteerInput, TurnInput,
};
use engine::approvals::ApprovalDecision;
use engine::claude::{ClaudeAdapter, ClaudeSession};
use engine::gate::{AskEverything, Gate, GateAsk, GateVerdict, SharedGate};
use engine::items::{InputIntent, ItemBody, ItemStatus};
use engine::modes::MistyMode;
use engine::output::{
    Disposition, EngineOutput, FailureClass, SteerStatus, TerminalOutcome, TurnTerminal,
};
use engine::replay::{FAKE_FOLDER_ENV, FAKE_TRANSCRIPT_ENV};
use engine::transport::{CommandSpec, LocalSpawner, ProcessControl, Spawned, Spawner};
use engine::turn_runner::{RunnerConfig, RunnerCore, SendOutcome, StopOutcome, TurnRunner};
use engine::{Item, OutputSink, RequestId, ThreadId, TurnId};
use futures_util::future::BoxFuture;
use serde_json::{json, Value};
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

struct AllowAfterPlan;

impl Gate for AllowAfterPlan {
    fn decide(&self, ask: GateAsk) -> BoxFuture<'static, GateVerdict> {
        Box::pin(async move {
            if ask.plan_approved {
                GateVerdict::Allow
            } else {
                GateVerdict::Ask
            }
        })
    }
}

struct Run {
    session: ClaudeSession,
    outputs: mpsc::UnboundedReceiver<EngineOutput>,
    seen: Vec<EngineOutput>,
    recording: Arc<Recording>,
    _folder: tempfile::TempDir,
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/claude")
        .join(format!("{name}.ndjson"))
}

fn open(name: &str, mode: MistyMode, gate: SharedGate, resume: Option<NativeSession>) -> Run {
    open_with(name, mode, gate, resume, |adapter| adapter)
}

fn open_with(
    name: &str,
    mode: MistyMode,
    gate: SharedGate,
    resume: Option<NativeSession>,
    tune: impl FnOnce(ClaudeAdapter) -> ClaudeAdapter,
) -> Run {
    open_through(name, mode, gate, resume, tune, |sink| sink)
}

fn open_through(
    name: &str,
    mode: MistyMode,
    gate: SharedGate,
    resume: Option<NativeSession>,
    tune: impl FnOnce(ClaudeAdapter) -> ClaudeAdapter,
    wrap: impl FnOnce(OutputSink) -> OutputSink,
) -> Run {
    let folder = tempfile::tempdir().unwrap();
    let (send, outputs) = mpsc::unbounded_channel();
    let sink: OutputSink = wrap(Arc::new(move |output| {
        let _ = send.send(output);
    }));
    let recording = Arc::new(Recording {
        specs: Mutex::new(Vec::new()),
        controls: Mutex::new(Vec::new()),
    });
    let adapter = tune(ClaudeAdapter::new(
        Arc::new(RecordingSpawner(Arc::clone(&recording))),
        gate,
    ));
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
        selection: Selection::new(Some("haiku".into()), None, None),
        policy: RuntimePolicy::of(mode, false),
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
        _folder: folder,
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

    async fn request(&mut self, kind: &str) -> RequestId {
        let kind = kind.to_owned();
        let item = self
            .item(|item| item.kind() == kind && item.status == ItemStatus::Waiting)
            .await;
        match item.body {
            ItemBody::ApprovalRequest { request_id, .. }
            | ItemBody::InputRequest { request_id, .. } => request_id,
            ItemBody::ProposedPlan { review, .. } => match review {
                engine::items::PlanReviewState::Waiting { request_id } => request_id,
                other => panic!("plan is not waiting: {other:?}"),
            },
            other => panic!("not a request: {other:?}"),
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

fn completed(terminal: &TurnTerminal) {
    assert_eq!(terminal.outcome, TerminalOutcome::Completed, "{terminal:?}");
}

fn assistant_text(items: &[Item]) -> String {
    items
        .iter()
        .filter_map(|item| match &item.body {
            ItemBody::AssistantMessage { text, .. } if item.parent_id.is_none() => {
                Some(text.clone())
            }
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("")
}

fn ask_all() -> SharedGate {
    Arc::new(AskEverything)
}

#[tokio::test]
async fn a_plain_answer_streams_text_and_ends_the_turn() {
    let mut run = open("plain_answer", MistyMode::Supervised, ask_all(), None);
    run.session
        .start_turn(turn("t1", "Reply with exactly the word: ready"))
        .await
        .unwrap();
    completed(&run.terminal("t1").await);
    let items = run.final_items();
    assert!(assistant_text(&items).to_lowercase().contains("ready"));
    assert!(items.iter().all(|item| item.status.is_terminal()));
    assert!(run
        .seen
        .iter()
        .any(|output| matches!(output, EngineOutput::ItemDelta(_))));
    assert!(run
        .seen
        .iter()
        .any(|output| matches!(output, EngineOutput::UsageUpdated(usage) if usage.total > 0)));
    assert!(run.session.native_session().is_some());
    let args = run.recording.specs.lock().unwrap()[0].args_text();
    assert!(args
        .windows(2)
        .any(|pair| pair == ["--permission-mode", "manual"]));
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn a_command_asks_and_runs_once_allowed() {
    let mut run = open(
        "command_allow_once",
        MistyMode::AcceptEdits,
        ask_all(),
        None,
    );
    run.session
        .start_turn(turn("t1", "Run the shell command `python3 -c 'print(6*7)'` with the Bash tool and tell me its output."))
        .await
        .unwrap();
    let request = run.request("approval_request").await;
    run.until(|output| match output {
        EngineOutput::TurnUpdated(record) if record.waiting_on.as_ref() == Some(&request) => {
            Some(())
        }
        _ => None,
    })
    .await;
    run.session
        .answer(
            request,
            RequestAnswer::Approval(ApprovalDecision::AllowOnce),
        )
        .await
        .unwrap();
    completed(&run.terminal("t1").await);
    let items = run.final_items();
    let command = items
        .iter()
        .find(|item| matches!(item.body, ItemBody::Command { .. }))
        .expect("a command item");
    assert_eq!(command.status, ItemStatus::Completed);
    match &command.body {
        ItemBody::Command { output, .. } => assert!(output.as_deref().unwrap_or("").contains("42")),
        _ => unreachable!(),
    }
    let approval = items
        .iter()
        .find(|item| item.kind() == "approval_request")
        .unwrap();
    let encoded = serde_json::to_value(approval).unwrap();
    assert_eq!(encoded["action"]["type"], "command");
    assert_eq!(
        encoded["action"]["command"],
        serde_json::to_value(command).unwrap()["command"]
    );
    match &approval.body {
        ItemBody::ApprovalRequest {
            answer,
            target_item,
            ..
        } => {
            assert_eq!(
                answer.as_ref().unwrap().decision,
                ApprovalDecision::AllowOnce
            );
            assert_eq!(target_item.as_ref(), Some(&command.id));
        }
        _ => unreachable!(),
    }
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn an_edit_in_accept_edits_never_asks() {
    let mut run = open(
        "edit_passes_accept_edits",
        MistyMode::AcceptEdits,
        ask_all(),
        None,
    );
    run.session
        .start_turn(turn("t1", "Create a file named notes.txt in the current folder containing the single line: hello. Use the Write tool."))
        .await
        .unwrap();
    completed(&run.terminal("t1").await);
    let items = run.final_items();
    assert!(!items.iter().any(|item| item.kind() == "approval_request"));
    assert!(items.iter().any(
        |item| matches!(&item.body, ItemBody::Tool { name, .. } if name == "Write")
            && item.status == ItemStatus::Completed
    ));
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn allow_for_this_thread_passes_the_same_command_after() {
    let mut run = open(
        "allow_thread_then_auto",
        MistyMode::AcceptEdits,
        ask_all(),
        None,
    );
    run.session
        .start_turn(turn("t1", "Run the shell command `python3 -c 'print(1+1)'` with the Bash tool and tell me its output."))
        .await
        .unwrap();
    let request = run.request("approval_request").await;
    run.session
        .answer(
            request,
            RequestAnswer::Approval(ApprovalDecision::AllowThread),
        )
        .await
        .unwrap();
    completed(&run.terminal("t1").await);
    run.session
        .start_turn(turn("t2", "Run exactly the same shell command `python3 -c 'print(1+1)'` again with the Bash tool and tell me its output."))
        .await
        .unwrap();
    completed(&run.terminal("t2").await);
    let asks = run
        .final_items()
        .into_iter()
        .filter(|item| item.kind() == "approval_request")
        .count();
    assert_eq!(asks, 1);
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn deny_with_a_note_reaches_the_agent_and_the_turn_goes_on() {
    let mut run = open("deny_with_note", MistyMode::AcceptEdits, ask_all(), None);
    run.session
        .start_turn(turn("t1", "Run the shell command `python3 -c 'print(2)'` with the Bash tool and tell me what it prints."))
        .await
        .unwrap();
    let request = run.request("approval_request").await;
    run.session
        .answer(
            request,
            RequestAnswer::Approval(ApprovalDecision::DenyWithNote(
                "Don't run commands, just say you won't.".into(),
            )),
        )
        .await
        .unwrap();
    completed(&run.terminal("t1").await);
    let items = run.final_items();
    let command = items
        .iter()
        .find(|item| matches!(item.body, ItemBody::Command { .. }))
        .unwrap();
    assert_eq!(command.status, ItemStatus::Failed);
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn cancel_ends_the_turn_as_cancelled() {
    let mut run = open("cancel", MistyMode::AcceptEdits, ask_all(), None);
    run.session
        .start_turn(turn("t1", "Run the shell command `python3 -c 'print(3)'` with the Bash tool and tell me its output."))
        .await
        .unwrap();
    let request = run.request("approval_request").await;
    run.session
        .answer(request, RequestAnswer::Approval(ApprovalDecision::Cancel))
        .await
        .unwrap();
    let terminal = run.terminal("t1").await;
    assert_eq!(terminal.outcome, TerminalOutcome::Cancelled);
    assert!(run
        .final_items()
        .iter()
        .all(|item| item.status.is_terminal()));
    assert_eq!(run.close().await, vec![Some(1)]);
}

#[tokio::test]
async fn a_question_is_answered_with_the_persons_pick() {
    let mut run = open("question_answered", MistyMode::AcceptEdits, ask_all(), None);
    run.session
        .start_turn(turn("t1", "Use the AskUserQuestion tool to ask me one question: whether I prefer tea or coffee, with those two options. Then reply with only my answer."))
        .await
        .unwrap();
    let request = run.request("input_request").await;
    let item = run.item(|item| item.kind() == "input_request").await;
    match item.body {
        ItemBody::InputRequest { questions, .. } => {
            assert_eq!(questions.len(), 1);
            assert_eq!(questions[0].options.len(), 2);
        }
        _ => unreachable!(),
    }
    run.session
        .answer(
            request,
            RequestAnswer::Input(json!({ "Do you prefer tea or coffee?": "Tea" })),
        )
        .await
        .unwrap();
    completed(&run.terminal("t1").await);
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn a_plan_is_reviewed_then_its_edits_pass() {
    let mut run = open(
        "plan_approved",
        MistyMode::Plan,
        Arc::new(AllowAfterPlan),
        None,
    );
    run.session
        .start_turn(turn("t1", "Plan how to create a file hello.txt containing the word hi. Keep the plan to two short lines, then present it for approval with ExitPlanMode. After approval, create the file."))
        .await
        .unwrap();
    let request = run.request("proposed_plan").await;
    run.session
        .answer(request, RequestAnswer::Plan(PlanDecision::Approve))
        .await
        .unwrap();
    completed(&run.terminal("t1").await);
    let items = run.final_items();
    assert!(!items.iter().any(|item| item.kind() == "approval_request"));
    let plan = items
        .iter()
        .find(|item| item.kind() == "proposed_plan")
        .unwrap();
    match &plan.body {
        ItemBody::ProposedPlan {
            markdown, review, ..
        } => {
            assert!(markdown.contains("hello.txt"));
            assert!(matches!(
                review,
                engine::items::PlanReviewState::Approved { .. }
            ));
        }
        _ => unreachable!(),
    }
    let args = run.recording.specs.lock().unwrap()[0].args_text();
    assert!(args
        .windows(2)
        .any(|pair| pair == ["--permission-mode", "plan"]));
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn a_steer_lands_in_the_running_turn() {
    let mut run = open("steer_mid_turn", MistyMode::AcceptEdits, ask_all(), None);
    run.session
        .start_turn(turn(
            "t1",
            "Run the shell command `sleep 6` with the Bash tool, then say done.",
        ))
        .await
        .unwrap();
    run.item(|item| matches!(item.body, ItemBody::Command { .. }))
        .await;
    run.session
        .steer(SteerInput {
            turn: TurnId::from("t1"),
            text: "Also, end your reply with the word banana.".into(),
            attachments: vec![],
            sender: "ana".into(),
            client_message_id: "6f1d1c3e-0c8e-4a51-9a51-2f3b8e0a7c11".into(),
        })
        .await
        .unwrap();
    run.until(|output| match output {
        EngineOutput::SteerUpdated {
            status: SteerStatus::Completed,
            ..
        } => Some(()),
        _ => None,
    })
    .await;
    completed(&run.terminal("t1").await);
    assert!(assistant_text(&run.final_items())
        .to_lowercase()
        .contains("banana"));
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn only_the_sender_may_steer() {
    let mut run = open("plain_answer", MistyMode::Supervised, ask_all(), None);
    run.session
        .start_turn(turn("t1", "Reply with exactly the word: ready"))
        .await
        .unwrap();
    let refused = run
        .session
        .steer(SteerInput {
            turn: TurnId::from("t1"),
            text: "something else".into(),
            attachments: vec![],
            sender: "ben".into(),
            client_message_id: "x".into(),
        })
        .await;
    assert!(matches!(
        refused,
        Err(engine::adapter::SteerError::Declined(_))
    ));
    completed(&run.terminal("t1").await);
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn an_interrupt_during_a_tool_ends_the_turn_interrupted() {
    let mut run = open(
        "interrupt_during_tool",
        MistyMode::AcceptEdits,
        ask_all(),
        None,
    );
    run.session
        .start_turn(turn(
            "t1",
            "Run the shell command `sleep 30` with the Bash tool, then say done.",
        ))
        .await
        .unwrap();
    run.item(|item| matches!(item.body, ItemBody::Command { .. }))
        .await;
    run.session.interrupt(TurnId::from("t1")).await.unwrap();
    let terminal = run.terminal("t1").await;
    assert_eq!(terminal.outcome, TerminalOutcome::Interrupted);
    assert!(run
        .final_items()
        .iter()
        .all(|item| item.status.is_terminal()));
    assert_eq!(run.close().await, vec![Some(1)]);
}

#[tokio::test]
async fn an_interrupt_before_anything_was_read_is_taken() {
    let mut run = open(
        "interrupt_before_started",
        MistyMode::AcceptEdits,
        ask_all(),
        None,
    );
    run.session
        .start_turn(turn("t1", "Write a haiku about rain."))
        .await
        .unwrap();
    run.session.interrupt(TurnId::from("t1")).await.unwrap();
    assert_eq!(
        run.terminal("t1").await.outcome,
        TerminalOutcome::Interrupted
    );
    assert_eq!(run.close().await, vec![Some(1)]);
}

#[tokio::test]
async fn context_usage_and_a_mode_switch_go_over_control_requests() {
    let mut run = open("control_shapes", MistyMode::Supervised, ask_all(), None);
    run.session
        .start_turn(turn("t1", "Reply with exactly the word: ready"))
        .await
        .unwrap();
    completed(&run.terminal("t1").await);
    let usage = run.session.context_usage().await.expect("context usage");
    assert!(usage["categories"]
        .as_array()
        .is_some_and(|parts| !parts.is_empty()));
    let applied = run
        .session
        .set_mode(RuntimePolicy::of(MistyMode::Plan, false))
        .await
        .unwrap();
    assert_eq!(applied, Applied::Now);
    run.close().await;
}

#[tokio::test]
async fn rollback_relaunches_at_the_kept_message() {
    let mut setup = open("rollback_setup", MistyMode::Supervised, ask_all(), None);
    setup
        .session
        .start_turn(turn("t1", "Remember the word apple. Reply only: ok"))
        .await
        .unwrap();
    let first = setup
        .until(|output| match output {
            EngineOutput::TurnUpdated(record)
                if record.turn_id.as_str() == "t1" && record.status.is_terminal() =>
            {
                Some(record.native.message_ids.clone())
            }
            _ => None,
        })
        .await;
    assert!(!first.is_empty());
    setup
        .session
        .start_turn(turn("t2", "Also remember the word pear. Reply only: ok"))
        .await
        .unwrap();
    completed(&setup.terminal("t2").await);
    assert_eq!(setup.close().await, vec![Some(0)]);

    let resume = NativeSession {
        session_id: "671b5bfc-6732-4af9-b5a9-8b7ad92c795a".into(),
        last_turn: None,
        last_message: None,
        fork: false,
    };
    let mut run = open(
        "rollback_resume_at",
        MistyMode::Supervised,
        ask_all(),
        Some(resume),
    );
    let snapshot = run
        .session
        .rollback(RollbackTarget::BeforeTurn {
            turn: TurnId::from("t2"),
            native_turn: None,
            native_message: Some("ea131c9c-9597-48b7-b52b-3f3b007ac63c".into()),
        })
        .await
        .unwrap();
    assert_eq!(
        snapshot.native.unwrap().last_message.as_deref(),
        Some("ea131c9c-9597-48b7-b52b-3f3b007ac63c")
    );
    run.session
        .start_turn(turn(
            "t3",
            "Which words did I ask you to remember? Reply with the words only.",
        ))
        .await
        .unwrap();
    completed(&run.terminal("t3").await);
    let args = run.recording.specs.lock().unwrap()[0].args_text();
    assert!(args.windows(2).any(|pair| pair
        == [
            "--resume-session-at",
            "ea131c9c-9597-48b7-b52b-3f3b007ac63c"
        ]));
    assert!(args
        .windows(2)
        .any(|pair| pair == ["--resume", "671b5bfc-6732-4af9-b5a9-8b7ad92c795a"]));
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn a_fork_opens_as_a_new_session() {
    let base = NativeSession {
        session_id: "671b5bfc-6732-4af9-b5a9-8b7ad92c795a".into(),
        last_turn: None,
        last_message: None,
        fork: false,
    };
    let mut source = open("plain_answer", MistyMode::Supervised, ask_all(), Some(base));
    let forked = source
        .session
        .fork(ForkInput {
            at: None,
            native_turn: None,
            target_thread: ThreadId::from("thread-2"),
        })
        .await
        .unwrap();
    assert!(forked.fork);
    drop(source);

    let mut run = open("fork", MistyMode::Supervised, ask_all(), Some(forked));
    run.session
        .start_turn(turn("t1", "Reply with exactly the word: forked"))
        .await
        .unwrap();
    completed(&run.terminal("t1").await);
    let args = run.recording.specs.lock().unwrap()[0].args_text();
    assert!(args.iter().any(|arg| arg == "--fork-session"));
    let session = run.session.native_session().unwrap();
    assert_ne!(session, "671b5bfc-6732-4af9-b5a9-8b7ad92c795a");
    run.close().await;
}

#[tokio::test]
async fn an_engine_that_dies_mid_turn_settles_it() {
    let resume = NativeSession {
        session_id: "s".into(),
        ..NativeSession::default()
    };
    let mut run = open(
        "process_exit_mid_turn",
        MistyMode::AcceptEdits,
        ask_all(),
        Some(resume),
    );
    run.session
        .start_turn(turn(
            "t1",
            "Run the shell command `sleep 30` with the Bash tool, then say done.",
        ))
        .await
        .unwrap();
    let terminal = run.terminal("t1").await;
    assert_eq!(terminal.disposition, Disposition::Broken);
    match terminal.outcome {
        TerminalOutcome::Failed { failure } => {
            assert_eq!(failure.class, FailureClass::TransportError)
        }
        other => panic!("{other:?}"),
    }
    assert!(run
        .final_items()
        .iter()
        .all(|item| item.status.is_terminal()));
    run.close().await;
}

#[tokio::test]
async fn a_session_resumes_after_its_process_died() {
    let resume = NativeSession {
        session_id: "s".into(),
        ..NativeSession::default()
    };
    let mut run = open(
        "resume_after_death",
        MistyMode::Supervised,
        ask_all(),
        Some(resume),
    );
    run.session
        .start_turn(turn("t1", "Reply with exactly the word: back"))
        .await
        .unwrap();
    completed(&run.terminal("t1").await);
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn a_symlinked_folder_reads_its_file() {
    let mut run = open("symlinked_folder", MistyMode::AcceptEdits, ask_all(), None);
    run.session
        .start_turn(turn(
            "t1",
            "Read the file notes.txt with the Read tool and reply with its content only.",
        ))
        .await
        .unwrap();
    completed(&run.terminal("t1").await);
    assert!(run.final_items().iter().any(
        |item| matches!(&item.body, ItemBody::Tool { name, output: Some(_), .. } if name == "Read")
    ));
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn an_unreachable_mcp_server_is_reported_and_the_turn_works() {
    let mut run = open("mcp_unreachable", MistyMode::Supervised, ask_all(), None);
    run.session
        .start_turn(turn("t1", "Reply with exactly the word: ready"))
        .await
        .unwrap();
    let report = run
        .until(|output| match output {
            EngineOutput::SessionUpdated(record) => record.mcp.clone(),
            _ => None,
        })
        .await;
    assert!(report
        .servers
        .iter()
        .any(|server| server.status.as_deref() == Some("failed")));
    completed(&run.terminal("t1").await);
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn compaction_shows_as_its_own_item() {
    let mut run = open("compaction", MistyMode::Supervised, ask_all(), None);
    run.session
        .start_turn(turn("t1", "Reply with exactly the word: hello"))
        .await
        .unwrap();
    completed(&run.terminal("t1").await);
    run.session
        .start_turn(turn("t2", "/compact"))
        .await
        .unwrap();
    completed(&run.terminal("t2").await);
    assert!(run.final_items().iter().any(|item| matches!(
        item.body,
        ItemBody::Compaction {
            before_tokens: Some(_),
            after_tokens: Some(_),
            ..
        }
    )));
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn a_subagent_is_followed_until_it_ends() {
    let mut run = open("subagent", MistyMode::AcceptEdits, ask_all(), None);
    run.session
        .start_turn(turn("t1", "Use the Task tool to start one general-purpose subagent whose only job is to reply with the number 4. Then tell me what it said."))
        .await
        .unwrap();
    completed(&run.terminal("t1").await);
    let items = run.final_items();
    let subagent = items
        .iter()
        .find(|item| item.kind() == "subagent")
        .expect("a subagent item");
    assert_eq!(subagent.status, ItemStatus::Completed);
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn a_second_turn_while_one_runs_is_refused() {
    let mut run = open("plain_answer", MistyMode::Supervised, ask_all(), None);
    run.session
        .start_turn(turn("t1", "Reply with exactly the word: ready"))
        .await
        .unwrap();
    let refused = run.session.start_turn(turn("t2", "again")).await;
    assert_eq!(
        refused,
        Err(engine::adapter::AdapterError::ThreadInUse)
    );
    completed(&run.terminal("t1").await);
    run.close().await;
}

#[tokio::test]
async fn a_usage_limit_fails_the_turn_with_its_reset_time() {
    let mut run = open("usage_limit", MistyMode::Supervised, ask_all(), None);
    run.session
        .start_turn(turn("t1", "Reply with exactly the word: ready"))
        .await
        .unwrap();
    let limits = run
        .until(|output| match output {
            EngineOutput::LimitsUpdated(windows) => Some(windows.clone()),
            _ => None,
        })
        .await;
    assert_eq!(limits[0].status.as_deref(), Some("rejected"));
    match run.terminal("t1").await.outcome {
        TerminalOutcome::Failed { failure } => {
            assert_eq!(failure.class, FailureClass::UsageLimit);
            assert_eq!(failure.reset_at_ms, Some(1_765_472_400_000));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn an_unanswered_interrupt_offers_force_stop() {
    let mut run = open_with(
        "interrupt_unanswered",
        MistyMode::AcceptEdits,
        ask_all(),
        None,
        |adapter| adapter.with_interrupt_timeout(Duration::from_millis(300)),
    );
    run.session
        .start_turn(turn(
            "t1",
            "Run the shell command `sleep 30` with the Bash tool, then say done.",
        ))
        .await
        .unwrap();
    run.until(|output| match output {
        EngineOutput::SessionUpdated(record) if record.native_session_id.is_some() => Some(()),
        _ => None,
    })
    .await;
    let refused = run.session.interrupt(TurnId::from("t1")).await;
    assert_eq!(refused, Err(engine::adapter::InterruptError::Timeout));
    run.item(|item| item.kind() == "interrupt_request").await;
    run.session.force_stop().await;
    let terminal = run.terminal("t1").await;
    assert_eq!(terminal.outcome, TerminalOutcome::Interrupted);
    assert_eq!(terminal.disposition, Disposition::Broken);
    assert!(run
        .final_items()
        .iter()
        .all(|item| item.status.is_terminal()));
    run.close().await;
}

fn open_running(
    name: &str,
    tune: impl FnOnce(ClaudeAdapter) -> ClaudeAdapter,
) -> (Run, TurnRunner<ClaudeSession>) {
    open_running_with(name, tune, |_| {})
}

fn open_running_with(
    name: &str,
    tune: impl FnOnce(ClaudeAdapter) -> ClaudeAdapter,
    configure: impl FnOnce(&mut RunnerConfig) + Send + 'static,
) -> (Run, TurnRunner<ClaudeSession>) {
    let kept: Arc<Mutex<Option<Arc<RunnerCore>>>> = Arc::default();
    let slot = Arc::clone(&kept);
    let run = open_through(
        name,
        MistyMode::AcceptEdits,
        ask_all(),
        None,
        tune,
        move |sink| {
            let mut config =
                RunnerConfig::new(ThreadId::from("thread-1"), engine::EngineKind::Claude);
            configure(&mut config);
            let core = RunnerCore::new(config, sink);
            let wrapped = core.sink();
            *slot.lock().unwrap() = Some(core);
            wrapped
        },
    );
    let core = kept.lock().unwrap().take().unwrap();
    let runner = TurnRunner::new(core, run.session.clone());
    (run, runner)
}

#[tokio::test]
async fn the_senders_stop_interrupts_and_keeps_the_process_warm() {
    let (mut run, runner) = open_running("interrupt_during_tool", |adapter| adapter);
    let sent = runner
        .send(
            turn(
                "t1",
                "Run the shell command `sleep 30` with the Bash tool, then say done.",
            ),
            "client-1",
        )
        .await;
    assert_eq!(sent, Ok(SendOutcome::Started));
    run.item(|item| matches!(item.body, ItemBody::Command { .. }))
        .await;
    assert_eq!(runner.stop("ben").await, StopOutcome::NotAllowed);
    assert_eq!(runner.stop("ana").await, StopOutcome::Interrupted);
    let terminal = run.terminal("t1").await;
    assert_eq!(terminal.outcome, TerminalOutcome::Interrupted);
    assert_eq!(terminal.disposition, Disposition::Reusable);
    assert!(runner.core().reusable());
    assert!(run.session.running().await, "the engine process stays warm");
    assert_eq!(run.close().await, vec![Some(1)]);
}

#[tokio::test]
async fn a_second_stop_force_stops_an_engine_that_never_answered() {
    let (mut run, runner) = open_running("interrupt_unanswered", |adapter| {
        adapter.with_interrupt_timeout(Duration::from_millis(300))
    });
    runner
        .send(
            turn(
                "t1",
                "Run the shell command `sleep 30` with the Bash tool, then say done.",
            ),
            "client-1",
        )
        .await
        .unwrap();
    run.until(|output| match output {
        EngineOutput::SessionUpdated(record) if record.native_session_id.is_some() => Some(()),
        _ => None,
    })
    .await;
    assert_eq!(runner.stop("ana").await, StopOutcome::Unresponsive);
    run.item(|item| item.kind() == "interrupt_request").await;
    assert_eq!(runner.stop("ana").await, StopOutcome::ForceStopped);
    let terminal = run.terminal("t1").await;
    assert_eq!(terminal.outcome, TerminalOutcome::Interrupted);
    assert_eq!(terminal.disposition, Disposition::Broken);
    assert!(!runner.core().reusable());
    let terminals = run
        .seen
        .iter()
        .filter(|output| matches!(output, EngineOutput::Terminal(_)))
        .count();
    assert_eq!(terminals, 1);
    assert!(run
        .final_items()
        .iter()
        .all(|item| item.status.is_terminal()));
    run.close().await;
}

#[tokio::test]
async fn a_token_cap_stops_the_turn_while_it_runs() {
    let (mut run, runner) = open_running_with(
        "interrupt_during_tool",
        |adapter| adapter,
        |config| config.caps.turn_tokens = Some(1_000),
    );
    runner
        .send(
            turn(
                "t1",
                "Run the shell command `sleep 30` with the Bash tool, then say done.",
            ),
            "client-1",
        )
        .await
        .unwrap();
    let counted = run
        .until(|output| match output {
            EngineOutput::UsageUpdated(usage) if usage.total > 1_000 => Some(usage.total),
            _ => None,
        })
        .await;
    assert!(counted > 1_000);
    let terminal = run.terminal("t1").await;
    match terminal.outcome {
        TerminalOutcome::Failed { failure } => {
            assert_eq!(failure.class, FailureClass::CapReached)
        }
        other => panic!("expected the cap to stop the turn, got {other:?}"),
    }
    assert!(run
        .final_items()
        .iter()
        .all(|item| item.status.is_terminal()));
    assert_eq!(run.close().await, vec![Some(1)]);
}

#[tokio::test]
async fn allow_for_this_thread_on_a_write_with_no_rule_to_add_sends_a_plain_allow() {
    let mut run = open("plan_approved", MistyMode::Plan, ask_all(), None);
    run.session
        .start_turn(turn("t1", "Plan how to create a file hello.txt containing the word hi. Keep the plan to two short lines, then present it for approval with ExitPlanMode. After approval, create the file."))
        .await
        .unwrap();
    let plan = run.request("proposed_plan").await;
    run.session
        .answer(plan, RequestAnswer::Plan(PlanDecision::Approve))
        .await
        .unwrap();
    let write = run.request("approval_request").await;
    let latest = run.final_items();
    let approval = latest
        .iter()
        .find(|i| i.kind() == "approval_request")
        .unwrap();
    let encoded = serde_json::to_value(approval).unwrap();
    assert_eq!(encoded["kind"], "file-change");
    assert_eq!(encoded["action"]["type"], "file_change");
    let change = &encoded["action"]["changes"][0];
    assert_eq!(change["kind"], "write");
    assert!(change["path"].as_str().unwrap().ends_with("hello.txt"));
    assert_eq!(change["after"], "hi");
    run.session
        .answer(
            write,
            RequestAnswer::Approval(ApprovalDecision::AllowThread),
        )
        .await
        .unwrap();
    completed(&run.terminal("t1").await);
    assert_eq!(run.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn leaving_full_access_during_a_turn_relaunches_without_skipping_permissions() {
    let mut run = open("plain_answer", MistyMode::Supervised, ask_all(), None);
    run.session
        .set_mode(RuntimePolicy::of(MistyMode::FullAccess, true))
        .await
        .unwrap();
    run.session
        .start_turn(turn("t1", "Reply with exactly the word: ready"))
        .await
        .unwrap();
    let applied = run
        .session
        .set_mode(RuntimePolicy::of(MistyMode::Supervised, true))
        .await
        .unwrap();
    assert_eq!(applied, Applied::NextTurn);
    completed(&run.terminal("t1").await);
    run.session
        .start_turn(turn("t2", "Reply with exactly the word: ready"))
        .await
        .unwrap();
    completed(&run.terminal("t2").await);
    let specs = run.recording.specs.lock().unwrap().clone();
    assert_eq!(specs.len(), 2);
    assert!(specs[0]
        .args_text()
        .iter()
        .any(|arg| arg == "--dangerously-skip-permissions"));
    let again = specs[1].args_text();
    assert!(!again
        .iter()
        .any(|arg| arg == "--dangerously-skip-permissions"));
    assert!(again
        .windows(2)
        .any(|pair| pair == ["--permission-mode", "manual"]));
    run.close().await;
}
