#![allow(
    clippy::disallowed_methods,
    reason = "tests read the fixtures in testdata and make throwaway folders"
)]
mod codex_support;

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use codex_support::{Run, Setup};
use engine::adapter::{
    EngineSession, InterruptError, NativeSession, RequestAnswer, RollbackTarget, SteerError,
    SteerInput,
};
use engine::approvals::{ApprovalDecision, RequestKind};
use engine::codex::CodexAdapter;
use engine::items::{InputIntent, ItemBody, ItemStatus, PlanReviewState};
use engine::modes::MistyMode;
use engine::output::{
    Disposition, EngineOutput, FailureClass, SteerStatus, TerminalOutcome, TurnTerminal,
};
use engine::replay::{FAKE_FOLDER_ENV, FAKE_TRANSCRIPT_ENV};
use engine::transport::{CommandSpec, LocalSpawner, ProcessControl, Spawned, Spawner};
use engine::{Item, TurnId};
use futures_util::future::BoxFuture;

struct Replay {
    scenario: String,
    folder: PathBuf,
    spawns: AtomicUsize,
    specs: Mutex<Vec<CommandSpec>>,
    controls: Arc<Mutex<Vec<Arc<dyn ProcessControl>>>>,
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata/codex")
        .join(format!("{name}.ndjson"))
}

struct ReplaySpawner(Arc<Replay>);

impl Spawner for ReplaySpawner {
    fn spawn(&self, mut spec: CommandSpec) -> BoxFuture<'static, io::Result<Spawned>> {
        let replay = Arc::clone(&self.0);
        Box::pin(async move {
            replay.specs.lock().unwrap().push(spec.clone());
            let n = replay.spawns.fetch_add(1, Ordering::SeqCst) + 1;
            let name = if n == 1 {
                replay.scenario.clone()
            } else {
                format!("{}-{n}", replay.scenario)
            };
            spec.program = PathBuf::from(env!("CARGO_BIN_EXE_fake-engine"));
            spec.env = vec![
                (
                    OsString::from(FAKE_TRANSCRIPT_ENV),
                    fixture(&name).into_os_string(),
                ),
                (
                    OsString::from(FAKE_FOLDER_ENV),
                    replay.folder.as_os_str().to_owned(),
                ),
            ];
            let spawned = LocalSpawner.spawn(spec).await?;
            replay
                .controls
                .lock()
                .unwrap()
                .push(Arc::clone(&spawned.control));
            Ok(spawned)
        })
    }
}

struct Played {
    run: Run,
    replay: Arc<Replay>,
    _folder: tempfile::TempDir,
}

fn play(scenario: &str, mode: MistyMode) -> Played {
    play_with(scenario, mode, None, |adapter| adapter)
}

fn play_with(
    scenario: &str,
    mode: MistyMode,
    resume: Option<NativeSession>,
    tune: impl FnOnce(CodexAdapter) -> CodexAdapter,
) -> Played {
    let folder = tempfile::tempdir().unwrap();
    let controls = Arc::new(Mutex::new(Vec::new()));
    let replay = Arc::new(Replay {
        scenario: scenario.into(),
        folder: folder.path().to_path_buf(),
        spawns: AtomicUsize::new(0),
        specs: Mutex::new(Vec::new()),
        controls: Arc::clone(&controls),
    });
    let run = codex_support::open_tuned(
        Setup {
            folder: folder.path().to_path_buf(),
            binary: PathBuf::from("codex"),
            env: vec![],
            mode,
            resume,
        },
        Arc::new(ReplaySpawner(Arc::clone(&replay))),
        controls,
        tune,
    );
    Played {
        run,
        replay,
        _folder: folder,
    }
}

fn completed(terminal: &TurnTerminal) {
    assert_eq!(terminal.outcome, TerminalOutcome::Completed, "{terminal:?}");
}

fn answer_text(items: &[Item]) -> String {
    items
        .iter()
        .filter_map(|item| match &item.body {
            ItemBody::AssistantMessage { text, .. } if item.parent_id.is_none() => {
                Some(text.clone())
            }
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn of_kind<'a>(items: &'a [Item], kind: &str) -> Vec<&'a Item> {
    items.iter().filter(|item| item.kind() == kind).collect()
}

fn approvals(items: &[Item]) -> Vec<(RequestKind, Option<ApprovalDecision>)> {
    items
        .iter()
        .filter_map(|item| match &item.body {
            ItemBody::ApprovalRequest { kind, answer, .. } => {
                Some((*kind, answer.as_ref().map(|answer| answer.decision.clone())))
            }
            _ => None,
        })
        .collect()
}

impl Played {
    async fn close(self) -> Vec<Option<i32>> {
        self.run.close().await
    }

    fn args(&self) -> Vec<String> {
        self.replay.specs.lock().unwrap()[0].args_text()
    }
}

#[tokio::test]
async fn a_plain_answer_streams_text_usage_and_limits() {
    let mut played = play("plain_answer", MistyMode::AcceptEdits);
    codex_support::plain_answer(&mut played.run).await;
    let run = &played.run;
    completed(&run.terminal_seen("t1"));
    let items = run.final_items();
    assert_eq!(answer_text(&items).trim(), "pong");
    assert!(items.iter().all(|item| item.status.is_terminal()));
    assert!(run
        .seen
        .iter()
        .any(|output| matches!(output, EngineOutput::ItemDelta(_))));
    assert!(run.seen.iter().any(|output| matches!(
        output,
        EngineOutput::UsageUpdated(usage) if usage.total > 0 && usage.context_window.is_some()
    )));
    assert!(run.seen.iter().any(|output| matches!(
        output,
        EngineOutput::LimitsUpdated(windows) if windows.iter().any(|window| window.kind == "monthly")
    )));
    assert!(run.native_turn_of("t1").is_some());
    assert!(run.session.native_session().is_some());
    assert_eq!(played.args(), vec!["app-server"]);
    assert_eq!(played.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn accept_edits_passes_an_edit_in_the_folder_and_asks_for_a_command() {
    let mut played = play("edit_passes_command_asks", MistyMode::AcceptEdits);
    codex_support::edit_passes_command_asks(&mut played.run).await;
    let run = &played.run;
    completed(&run.terminal_seen("t1"));
    let items = run.final_items();
    assert_eq!(
        approvals(&items),
        vec![(RequestKind::Command, Some(ApprovalDecision::AllowOnce))]
    );
    let asks = run.gate.asks.lock().unwrap().clone();
    assert_eq!(asks.len(), 2);
    assert_eq!(asks[0].kind, RequestKind::FileChange);
    assert_eq!(asks[0].input["changes"][0]["kind"], "add");
    assert!(asks[0].input["changes"][0]["path"]
        .as_str()
        .unwrap()
        .ends_with("hello.txt"));
    assert_eq!(asks[1].kind, RequestKind::Command);
    assert!(asks[1].rule.as_deref().unwrap().starts_with("Shell("));
    let change = of_kind(&items, "file_change");
    assert_eq!(change.len(), 1);
    assert_eq!(change[0].status, ItemStatus::Completed);
    match &change[0].body {
        ItemBody::FileChange {
            additions, diff, ..
        } => {
            assert_eq!(*additions, Some(1));
            assert!(diff.as_deref().unwrap_or("").contains("hi"));
        }
        _ => unreachable!(),
    }
    let command = of_kind(&items, "command");
    assert_eq!(command.len(), 1);
    match &command[0].body {
        ItemBody::Command {
            output, exit_code, ..
        } => {
            assert!(output.as_deref().unwrap_or("").contains("42"));
            assert_eq!(*exit_code, Some(0));
        }
        _ => unreachable!(),
    }
    let approval = of_kind(&items, "approval_request")[0];
    let encoded = serde_json::to_value(approval).unwrap();
    let cmd = serde_json::to_value(command[0]).unwrap();
    assert_eq!(encoded["action"]["type"], "command");
    assert_eq!(encoded["action"]["command"], cmd["command"]);
    assert_eq!(encoded["action"]["cwd"], cmd["cwd"]);
    match &approval.body {
        ItemBody::ApprovalRequest { target_item, .. } => {
            assert_eq!(target_item.as_ref(), Some(&command[0].id))
        }
        _ => unreachable!(),
    }
    assert_eq!(played.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn allow_for_this_thread_passes_the_same_command_next_time() {
    let mut played = play("allow_thread_then_auto", MistyMode::AcceptEdits);
    codex_support::allow_thread_then_auto(&mut played.run).await;
    let run = &played.run;
    completed(&run.terminal_seen("t1"));
    completed(&run.terminal_seen("t2"));
    let items = run.final_items();
    assert_eq!(
        approvals(&items),
        vec![(RequestKind::Command, Some(ApprovalDecision::AllowThread))]
    );
    assert_eq!(of_kind(&items, "command").len(), 2);
    assert_eq!(played.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn deny_with_note_declines_and_tells_the_agent_why() {
    let mut played = play("deny_with_note", MistyMode::AcceptEdits);
    codex_support::deny_with_note(&mut played.run).await;
    let run = &played.run;
    completed(&run.terminal_seen("t1"));
    let items = run.final_items();
    assert_eq!(
        approvals(&items),
        vec![(
            RequestKind::Command,
            Some(ApprovalDecision::DenyWithNote(
                codex_support::DENY_NOTE.into()
            ))
        )]
    );
    assert_eq!(of_kind(&items, "command")[0].status, ItemStatus::Failed);
    assert!(answer_text(&items).contains("skipped"));
    assert_eq!(played.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn cancel_declines_and_ends_the_turn() {
    let mut played = play("cancel", MistyMode::AcceptEdits);
    codex_support::cancel(&mut played.run).await;
    let terminal = played.run.terminal_seen("t1");
    assert_eq!(terminal.outcome, TerminalOutcome::Cancelled);
    assert_eq!(terminal.disposition, Disposition::Reusable);
    assert_eq!(played.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn full_access_runs_commands_without_asking() {
    let mut played = play("full_access", MistyMode::FullAccess);
    codex_support::full_access(&mut played.run).await;
    let run = &played.run;
    completed(&run.terminal_seen("t1"));
    let items = run.final_items();
    assert!(approvals(&items).is_empty());
    assert!(run.gate.asks.lock().unwrap().is_empty());
    assert_eq!(answer_text(&items).trim(), "5");
    assert_eq!(played.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn supervised_asks_before_an_edit_and_a_deny_leaves_it_undone() {
    let mut played = play("supervised_edit_asks", MistyMode::Supervised);
    codex_support::supervised_edit_asks(&mut played.run).await;
    let run = &played.run;
    completed(&run.terminal_seen("t1"));
    let items = run.final_items();
    assert_eq!(
        approvals(&items),
        vec![(RequestKind::FileChange, Some(ApprovalDecision::Deny))]
    );
    assert_eq!(of_kind(&items, "file_change")[0].status, ItemStatus::Failed);
    let encoded = serde_json::to_value(of_kind(&items, "approval_request")[0]).unwrap();
    assert_eq!(encoded["kind"], "file-change");
    assert_eq!(encoded["action"]["type"], "file_change");
    let changes = &encoded["action"]["changes"];
    assert_eq!(changes[0]["kind"], "add");
    assert_eq!(changes[0]["diff"], "ok\n");
    assert!(changes[0]["path"].as_str().unwrap().ends_with("note.txt"));
    assert_eq!(played.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn the_sender_steers_a_running_turn() {
    let mut played = play("steer_mid_turn", MistyMode::FullAccess);
    codex_support::steer_mid_turn(&mut played.run).await;
    let run = &played.run;
    completed(&run.terminal_seen("t1"));
    assert!(run.seen.iter().any(|output| matches!(
        output,
        EngineOutput::SteerUpdated {
            status: SteerStatus::Completed,
            ..
        }
    )));
    let items = run.final_items();
    assert!(items.iter().any(|item| matches!(
        &item.body,
        ItemBody::UserMessage { intent: InputIntent::Steer, text, .. } if text == codex_support::STEER_TEXT
    )));
    assert_eq!(played.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn only_the_sender_may_steer() {
    let mut played = play("steer_mid_turn", MistyMode::FullAccess);
    let run = &mut played.run;
    run.session
        .start_turn(codex_support::turn("t1", codex_support::SLEEP_SHORT))
        .await
        .unwrap();
    run.running_command().await;
    let refused = run
        .session
        .steer(SteerInput {
            turn: TurnId::from("t1"),
            text: "Stop that.".into(),
            attachments: vec![],
            sender: "bea".into(),
            client_message_id: "steer-x".into(),
        })
        .await;
    assert!(matches!(refused, Err(SteerError::Declined(_))));
    let command = run
        .session
        .steer(SteerInput {
            turn: TurnId::from("t1"),
            text: "/compact".into(),
            attachments: vec![],
            sender: "ana".into(),
            client_message_id: "steer-y".into(),
        })
        .await;
    assert!(matches!(command, Err(SteerError::Declined(_))));
    run.session.force_stop().await;
}

#[tokio::test]
async fn interrupt_during_a_command_settles_it() {
    let mut played = play("interrupt_during_tool", MistyMode::FullAccess);
    codex_support::interrupt_during_tool(&mut played.run).await;
    let run = &played.run;
    let terminal = run.terminal_seen("t1");
    assert_eq!(terminal.outcome, TerminalOutcome::Interrupted);
    let items = run.final_items();
    assert!(items.iter().all(|item| item.status.is_terminal()));
    assert_eq!(
        of_kind(&items, "command")[0].status,
        ItemStatus::Interrupted
    );
    assert_eq!(played.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn an_unanswered_interrupt_offers_force_stop() {
    let mut played = play_with(
        "interrupt_unanswered",
        MistyMode::FullAccess,
        None,
        |adapter| adapter.with_interrupt_timeout(Duration::from_millis(300)),
    );
    let run = &mut played.run;
    run.session
        .start_turn(codex_support::turn("t1", codex_support::SLEEP_LONG))
        .await
        .unwrap();
    run.running_command().await;
    let interrupted = run.session.interrupt(TurnId::from("t1")).await;
    assert_eq!(interrupted, Err(InterruptError::Timeout));
    let request = run
        .item(|item| item.kind() == "interrupt_request" && item.status == ItemStatus::Waiting)
        .await;
    assert!(matches!(
        request.body,
        ItemBody::InterruptRequest {
            unresponsive_at_ms: Some(_),
            ..
        }
    ));
    run.session.force_stop().await;
    let terminal = run.terminal("t1").await;
    assert_eq!(terminal.outcome, TerminalOutcome::Interrupted);
    assert_eq!(terminal.disposition, Disposition::Broken);
    assert_eq!(played.close().await, vec![None]);
}

#[tokio::test]
async fn a_process_that_dies_mid_turn_settles_everything() {
    let mut played = play("process_exit_mid_turn", MistyMode::FullAccess);
    codex_support::process_exit_mid_turn(&mut played.run).await;
    let run = &played.run;
    let terminal = run.terminal_seen("t1");
    assert_eq!(terminal.outcome, TerminalOutcome::Interrupted);
    assert_eq!(terminal.disposition, Disposition::Broken);
    assert!(run
        .final_items()
        .iter()
        .all(|item| item.status.is_terminal()));
    assert_eq!(played.close().await, vec![None]);
}

#[tokio::test]
async fn rollback_reverts_the_conversation_before_a_turn() {
    let mut played = play("rollback", MistyMode::AcceptEdits);
    codex_support::rollback(&mut played.run).await;
    let run = &played.run;
    completed(&run.terminal_seen("t3"));
    let last = run
        .final_items()
        .into_iter()
        .filter(|item| item.turn_id == TurnId::from("t3"))
        .collect::<Vec<_>>();
    let said = answer_text(&last).to_lowercase();
    assert!(said.contains("apple"), "{said}");
    assert!(!said.contains("pear"), "{said}");
    assert_eq!(played.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn rollback_needs_the_engines_own_turn_id() {
    let mut played = play("plain_answer", MistyMode::AcceptEdits);
    codex_support::plain_answer(&mut played.run).await;
    let refused = played
        .run
        .session
        .rollback(RollbackTarget::BeforeTurn {
            turn: TurnId::from("t1"),
            native_turn: None,
            native_message: None,
        })
        .await;
    assert!(refused.is_err());
    assert_eq!(played.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn fork_makes_a_new_engine_thread() {
    let mut played = play("fork", MistyMode::AcceptEdits);
    let forked = codex_support::fork(&mut played.run).await;
    let own = played.run.session.native_session().unwrap();
    assert!(!forked.session_id.is_empty());
    assert_ne!(forked.session_id, own);
    assert!(!forked.fork);
    assert_eq!(played.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn a_closed_session_resumes_its_thread_on_the_next_turn() {
    let mut played = play("resume_after_exit", MistyMode::AcceptEdits);
    codex_support::resume_after_exit(&mut played.run).await;
    let run = &played.run;
    completed(&run.terminal_seen("t2"));
    let last = run
        .final_items()
        .into_iter()
        .filter(|item| item.turn_id == TurnId::from("t2"))
        .collect::<Vec<_>>();
    assert!(answer_text(&last).to_lowercase().contains("plum"));
    assert_eq!(played.replay.spawns.load(Ordering::SeqCst), 2);
    assert_eq!(played.close().await, vec![Some(0), Some(0)]);
}

#[tokio::test]
async fn a_stored_thread_opens_with_resume() {
    let transcript = std::fs::read_to_string(fixture("resume_after_exit-2")).unwrap();
    let thread = transcript
        .lines()
        .find_map(|line| {
            let value: serde_json::Value = serde_json::from_str(line).ok()?;
            value["frame"]["params"]["threadId"]
                .as_str()
                .filter(|_| value["frame"]["method"] == "thread/resume")
                .map(str::to_owned)
        })
        .unwrap();
    let mut played = play_with(
        "resume_after_exit-2",
        MistyMode::AcceptEdits,
        Some(NativeSession {
            session_id: thread,
            ..NativeSession::default()
        }),
        |adapter| adapter,
    );
    played
        .run
        .session
        .start_turn(codex_support::turn(
            "t2",
            "Which word did I ask you to remember? Reply with it only, lowercase.",
        ))
        .await
        .unwrap();
    completed(&played.run.terminal("t2").await);
    assert_eq!(played.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn a_plan_waits_for_review_and_approval_starts_the_work() {
    let mut played = play("plan_approved", MistyMode::Plan);
    codex_support::plan_approved(&mut played.run).await;
    let run = &played.run;
    completed(&run.terminal_seen("t1"));
    let terminals = run
        .seen
        .iter()
        .filter(|output| matches!(output, EngineOutput::Terminal(_)))
        .count();
    assert_eq!(terminals, 1, "the turn stays open while its plan waits");
    assert!(!run.seen.iter().any(|output| matches!(
        output,
        EngineOutput::TurnUpdated(record) if record.turn_id.as_str() != "t1"
    )));
    let items = run.final_items();
    let plan = of_kind(&items, "proposed_plan");
    assert_eq!(plan.len(), 1);
    match &plan[0].body {
        ItemBody::ProposedPlan {
            markdown, review, ..
        } => {
            assert!(markdown.contains("README"));
            assert!(matches!(review, PlanReviewState::Approved { .. }));
        }
        _ => unreachable!(),
    }
    assert_eq!(plan[0].status, ItemStatus::Completed);
    let asks = run.gate.asks.lock().unwrap().clone();
    assert!(!asks.is_empty());
    assert!(asks.iter().all(|ask| ask.plan_approved));
    assert!(items.iter().any(|item| matches!(
        &item.body,
        ItemBody::UserMessage {
            intent: InputIntent::QueuedTurn,
            ..
        }
    )));
    assert_eq!(played.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn a_usage_limit_fails_the_turn_with_its_reset_time() {
    let mut played = play("usage_limit", MistyMode::AcceptEdits);
    played
        .run
        .session
        .start_turn(codex_support::turn(
            "t1",
            "Reply with exactly the word: pong",
        ))
        .await
        .unwrap();
    let terminal = played.run.terminal("t1").await;
    match terminal.outcome {
        TerminalOutcome::Failed { failure } => {
            assert_eq!(failure.class, FailureClass::UsageLimit);
            assert_eq!(failure.reset_at_ms, Some(1_797_663_938_000));
            assert_eq!(failure.code.as_deref(), Some("usageLimitExceeded"));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(played.close().await, vec![Some(0)]);
}

#[tokio::test]
async fn a_second_turn_while_one_runs_is_refused() {
    let mut played = play("steer_mid_turn", MistyMode::FullAccess);
    let run = &mut played.run;
    run.session
        .start_turn(codex_support::turn("t1", codex_support::SLEEP_SHORT))
        .await
        .unwrap();
    let again = run
        .session
        .start_turn(codex_support::turn("t2", "Hello"))
        .await;
    assert_eq!(again, Err(engine::adapter::AdapterError::ThreadInUse));
    run.session.force_stop().await;
}

#[tokio::test]
async fn answering_an_unknown_request_is_an_error() {
    let mut played = play("plain_answer", MistyMode::AcceptEdits);
    let refused = played
        .run
        .session
        .answer(
            engine::RequestId::from("request:nope"),
            RequestAnswer::Approval(ApprovalDecision::AllowOnce),
        )
        .await;
    assert!(refused.is_err());
    Box::new(played.run.session.clone()).close().await;
}
