#![allow(
    clippy::disallowed_methods,
    reason = "live checks run the installed engines in throwaway folders and clean up after them"
)]
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use engine::acp::AcpAdapter;
use engine::adapter::{
    EngineSession, OpenSession, RequestAnswer, RollbackTarget, RuntimePolicy, Selection, TurnInput,
};
use engine::approvals::{ApprovalDecision, RequestKind};
use engine::claude::ClaudeAdapter;
use engine::codex::CodexAdapter;
use engine::engine::AcpFlavor;
use engine::items::{InputIntent, ItemBody, ItemStatus};
use engine::modes::MistyMode;
use engine::output::{Disposition, EngineOutput, SteerStatus, TerminalOutcome, TurnTerminal};
use engine::transport::LocalSpawner;
use engine::turn_runner::{
    QueueReason, RunnerConfig, RunnerCore, SendOutcome, StopOutcome, TurnRunner,
};
use engine::{EngineKind, Item, OutputSink, RequestId, ThreadId, TurnId};
use tokio::sync::mpsc;

#[path = "codex_support/mod.rs"]
mod codex_support;
use codex_support::FolderGate;

const WAIT: Duration = Duration::from_secs(300);
const SENDER: &str = "ana";

fn scratch(engine: &str) -> PathBuf {
    let root = PathBuf::from(std::env::var("MISTY_LIVE_SCRATCH").expect("MISTY_LIVE_SCRATCH"));
    let folder = root.join(format!("live-{engine}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::canonicalize(folder).unwrap()
}

fn which(name: &str) -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| panic!("{name} isn't installed"))
}

fn base_env() -> Vec<(OsString, OsString)> {
    ["PATH", "HOME", "USER", "LOGNAME", "LANG", "TMPDIR", "SHELL"]
        .into_iter()
        .filter_map(|key| std::env::var_os(key).map(|value| (OsString::from(key), value)))
        .collect()
}

fn input(id: &str, text: &str) -> TurnInput {
    TurnInput {
        turn: TurnId::from(id),
        text: text.into(),
        attachments: vec![],
        sender: SENDER.into(),
        intent: InputIntent::TurnStart,
    }
}

struct Live<S> {
    session: S,
    runner: TurnRunner<S>,
    outputs: mpsc::UnboundedReceiver<EngineOutput>,
    seen: Vec<EngineOutput>,
    answered: Arc<Mutex<Vec<String>>>,
}

fn open<S>(engine: EngineKind, open: impl FnOnce(OutputSink) -> S) -> Live<S>
where
    S: EngineSession + Clone + Send + Sync + 'static,
{
    let (send, outputs) = mpsc::unbounded_channel();
    let sink: OutputSink = Arc::new(move |output| {
        let _ = send.send(output);
    });
    let core = RunnerCore::new(RunnerConfig::new(ThreadId::from("live"), engine), sink);
    let session = open(core.sink());
    let runner = TurnRunner::new(core, session.clone());
    Live {
        session,
        runner,
        outputs,
        seen: Vec::new(),
        answered: Arc::default(),
    }
}

impl<S> Live<S>
where
    S: EngineSession + Clone + Send + Sync + 'static,
{
    async fn until<T>(&mut self, mut found: impl FnMut(&EngineOutput) -> Option<T>) -> T {
        if let Some(value) = self.seen.iter().find_map(&mut found) {
            return value;
        }
        loop {
            let next = tokio::time::timeout(WAIT, self.outputs.recv())
                .await
                .expect("the engine went quiet")
                .expect("the outputs ended");
            if std::env::var_os("MISTY_LIVE_DEBUG").is_some() {
                match &next {
                    EngineOutput::ItemUpserted(item) => println!(
                        "  item {} {} {:?} {:?}",
                        item.turn_id.0,
                        item.kind(),
                        item.status,
                        item.title
                    ),
                    EngineOutput::Terminal(terminal) => {
                        println!("  terminal {} {:?}", terminal.turn_id.0, terminal.outcome)
                    }
                    EngineOutput::SteerUpdated { status, .. } => println!("  steer {status:?}"),
                    _ => {}
                }
            }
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

    async fn waiting_card_or_end(&mut self, turn: &str) -> Option<Item> {
        let turn = TurnId::from(turn);
        let answered = Arc::clone(&self.answered);
        self.until(|output| match output {
            EngineOutput::ItemUpserted(item)
                if item.turn_id == turn
                    && item.kind() == "approval_request"
                    && item.status == ItemStatus::Waiting
                    && !answered.lock().unwrap().contains(&item.id.0) =>
            {
                Some(Some((**item).clone()))
            }
            EngineOutput::Terminal(terminal) if terminal.turn_id == turn => Some(None),
            _ => None,
        })
        .await
    }

    async fn running_command(&mut self, turn: &str) {
        let turn = TurnId::from(turn);
        self.until(|output| match output {
            EngineOutput::ItemUpserted(item)
                if item.turn_id == turn
                    && matches!(item.body, ItemBody::Command { .. })
                    && item.status == ItemStatus::Running =>
            {
                Some(())
            }
            _ => None,
        })
        .await
    }

    async fn answer(&self, card: &Item, decision: ApprovalDecision) {
        let ItemBody::ApprovalRequest { request_id, .. } = &card.body else {
            panic!("not a card: {card:?}");
        };
        self.answered.lock().unwrap().push(card.id.0.clone());
        self.session
            .clone()
            .answer(
                RequestId::from(request_id.0.as_str()),
                RequestAnswer::Approval(decision),
            )
            .await
            .expect("the answer reaches the engine");
    }

    fn items_of(&self, turn: &str) -> Vec<Item> {
        let turn = TurnId::from(turn);
        let mut items: Vec<Item> = Vec::new();
        for output in &self.seen {
            if let EngineOutput::ItemUpserted(item) = output {
                if item.turn_id != turn {
                    continue;
                }
                match items.iter_mut().find(|kept| kept.id == item.id) {
                    Some(kept) => *kept = (**item).clone(),
                    None => items.push((**item).clone()),
                }
            }
        }
        items
    }

    fn cards_of(&self, turn: &str) -> Vec<Item> {
        self.items_of(turn)
            .into_iter()
            .filter(|item| item.kind() == "approval_request")
            .collect()
    }

    fn said(&self, turn: &str) -> String {
        self.items_of(turn)
            .iter()
            .filter_map(|item| match &item.body {
                ItemBody::AssistantMessage { text, .. } if item.parent_id.is_none() => {
                    Some(text.to_lowercase())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn native_turn_of(&self, turn: &str) -> Option<String> {
        let turn = TurnId::from(turn);
        self.seen.iter().rev().find_map(|output| match output {
            EngineOutput::TurnUpdated(record) if record.turn_id == turn => {
                record.native.turn_id.clone()
            }
            _ => None,
        })
    }

    fn limits_seen(&self) -> usize {
        self.seen
            .iter()
            .filter_map(|output| match output {
                EngineOutput::LimitsUpdated(windows) => Some(windows.len()),
                _ => None,
            })
            .max()
            .unwrap_or(0)
    }

    fn steer_completed(&self) -> bool {
        self.seen.iter().any(|output| {
            matches!(
                output,
                EngineOutput::SteerUpdated {
                    status: SteerStatus::Completed,
                    ..
                }
            )
        })
    }
}

fn report(engine: &str, check: &str, outcome: impl std::fmt::Display) {
    println!("LIVE {engine}: {check}: {outcome}");
}

const COMMAND: &str = "python3 -c \"print(40 + 2)\"";
const OTHER: &str = "python3 -c \"print(6 * 7)\"";

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Claude Code CLI against the person's own sign-in"]
async fn claude_live_checks() {
    let folder = scratch("claude");
    let gate = Arc::new(FolderGate {
        mode: MistyMode::AcceptEdits,
        folder: folder.clone(),
        asks: Mutex::new(Vec::new()),
    });
    let mut env = base_env();
    env.push(("CLAUDE_CODE_ENABLE_TODO_TOOLS".into(), "1".into()));
    let session_input = OpenSession {
        thread: ThreadId::from("live"),
        folder: folder.clone(),
        extra_dirs: vec![],
        binary: which("claude"),
        env,
        resume: None,
        selection: Selection::new(Some("haiku".into()), None, None),
        policy: RuntimePolicy::of(MistyMode::AcceptEdits, false),
        mcp: serde_json::Value::Null,
        system: None,
        budget_usd: None,
        args: vec!["--safe-mode".into(), "--strict-mcp-config".into()],
    };
    let adapter = ClaudeAdapter::new(Arc::new(LocalSpawner), gate.clone());
    let mut live = open(EngineKind::Claude, |sink| adapter.open(session_input, sink));

    live.runner
        .send(
            input(
                "t1",
                &format!(
                    "Use the Write tool to create notes.txt containing the word hi. Then run the shell command `{COMMAND}` with the Bash tool and tell me what it printed."
                ),
            ),
            "m1",
        )
        .await
        .unwrap();
    let card = live.waiting_card_or_end("t1").await;
    let written = folder.join("notes.txt").is_file();
    report(
        "claude",
        "Accept edits wrote notes.txt before any card",
        written,
    );
    let card = card.expect("the command asks with a card");
    report(
        "claude",
        "the shell command became a card",
        format!("{:?}", card.title),
    );
    live.answer(&card, ApprovalDecision::AllowThread).await;
    let ended = live.terminal("t1").await;
    let edit_cards = live
        .cards_of("t1")
        .iter()
        .filter(|card| {
            matches!(
                &card.body,
                ItemBody::ApprovalRequest {
                    kind: RequestKind::FileChange,
                    ..
                }
            )
        })
        .count();
    report(
        "claude",
        "turn 1 ended",
        format!(
            "{:?}, edit cards {edit_cards}, says 42: {}",
            ended.outcome,
            live.said("t1").contains("42")
        ),
    );
    assert!(written && edit_cards == 0);

    live.runner
        .send(input("t2", &format!("Run the shell command `{COMMAND}` with the Bash tool again and tell me what it printed.")), "m2")
        .await
        .unwrap();
    let again = live.waiting_card_or_end("t2").await;
    report(
        "claude",
        "Allow for this thread let the same command through without a card",
        again.is_none(),
    );
    if let Some(card) = again {
        live.answer(&card, ApprovalDecision::AllowOnce).await;
        live.terminal("t2").await;
    }

    live.runner
        .send(input("t3", &format!("Run the shell command `{OTHER}` with the Bash tool and tell me what it printed.")), "m3")
        .await
        .unwrap();
    let card = live
        .waiting_card_or_end("t3")
        .await
        .expect("a different command asks");
    live.answer(
        &card,
        ApprovalDecision::DenyWithNote("Don't run it. Reply with only the word pineapple.".into()),
    )
    .await;
    let ended = live.terminal("t3").await;
    report(
        "claude",
        "Deny with note reached the agent (it said pineapple)",
        format!(
            "{} ({:?})",
            live.said("t3").contains("pineapple"),
            ended.outcome
        ),
    );

    live.runner
        .send(
            input(
                "t4",
                "Run the shell command `sleep 25` with the Bash tool, then say done.",
            ),
            "m4",
        )
        .await
        .unwrap();
    if let Some(card) = live.waiting_card_or_end_or_running("t4").await {
        live.answer(&card, ApprovalDecision::AllowOnce).await;
    }
    live.running_command("t4").await;
    assert_eq!(live.runner.stop("ben").await, StopOutcome::NotAllowed);
    let stopped = live.runner.stop(SENDER).await;
    let ended = live.terminal("t4").await;
    let warm = live.session.running().await;
    report(
        "claude",
        "Stop by the sender interrupted without killing",
        format!(
            "{stopped:?}, {:?}, {:?}, process still running: {warm}",
            ended.outcome, ended.disposition
        ),
    );
    assert_eq!(ended.outcome, TerminalOutcome::Interrupted);
    assert_eq!(ended.disposition, Disposition::Reusable);

    live.runner
        .send(
            input(
                "t5",
                "Run the shell command `sleep 6` with the Bash tool, then say done.",
            ),
            "m5",
        )
        .await
        .unwrap();
    if let Some(card) = live.waiting_card_or_end_or_running("t5").await {
        live.answer(&card, ApprovalDecision::AllowOnce).await;
    }
    live.running_command("t5").await;
    let steered = live
        .runner
        .send(
            TurnInput {
                intent: InputIntent::Steer,
                ..input("t5", "Also end your reply with the word mango.")
            },
            "m5-steer",
        )
        .await;
    let ended = live.terminal("t5").await;
    report(
        "claude",
        "a steer from the sender joined the running turn",
        format!(
            "{steered:?}, steer completed: {}, says mango: {}, {:?}",
            live.steer_completed(),
            live.said("t5").contains("mango"),
            ended.outcome
        ),
    );
    assert_eq!(steered, Ok(SendOutcome::Steered));

    report("claude", "plan limit windows reported", live.limits_seen());
    Box::new(live.session).close().await;
}

impl<S> Live<S>
where
    S: EngineSession + Clone + Send + Sync + 'static,
{
    async fn waiting_card_or_end_or_running(&mut self, turn: &str) -> Option<Item> {
        let turn = TurnId::from(turn);
        let answered = Arc::clone(&self.answered);
        self.until(|output| match output {
            EngineOutput::ItemUpserted(item) if item.turn_id == turn => {
                if item.kind() == "approval_request"
                    && item.status == ItemStatus::Waiting
                    && !answered.lock().unwrap().contains(&item.id.0)
                {
                    Some(Some((**item).clone()))
                } else if matches!(item.body, ItemBody::Command { .. })
                    && item.status == ItemStatus::Running
                {
                    Some(None)
                } else {
                    None
                }
            }
            _ => None,
        })
        .await
    }
}

fn codex_home(folder: &Path) -> PathBuf {
    let home = folder.join("codex-home");
    std::fs::create_dir_all(&home).unwrap();
    let real = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".codex"));
    std::fs::copy(real.join("auth.json"), home.join("auth.json")).expect("Codex is signed in");
    home
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Codex CLI against the person's own sign-in"]
async fn codex_live_checks() {
    let root = scratch("codex");
    let folder = root.join("work");
    std::fs::create_dir_all(&folder).unwrap();
    let home = codex_home(&root);
    let gate = Arc::new(FolderGate {
        mode: MistyMode::AcceptEdits,
        folder: folder.clone(),
        asks: Mutex::new(Vec::new()),
    });
    let mut env = base_env();
    env.push(("CODEX_HOME".into(), home.clone().into_os_string()));
    let session_input = OpenSession {
        thread: ThreadId::from("live"),
        folder: folder.clone(),
        extra_dirs: vec![],
        binary: which("codex"),
        env,
        resume: None,
        selection: Selection::new(None, Some("low".into()), None),
        policy: RuntimePolicy::of(MistyMode::AcceptEdits, true),
        mcp: serde_json::Value::Null,
        system: None,
        budget_usd: None,
        args: vec![],
    };
    let adapter = CodexAdapter::new(Arc::new(LocalSpawner), gate.clone());
    let mut live = open(EngineKind::Codex, |sink| adapter.open(session_input, sink));

    live.runner
        .send(
            input(
                "t1",
                &format!("Use your apply_patch tool, not the shell, to create notes.txt containing the word hi. Then run the shell command `{COMMAND}` and tell me what it printed."),
            ),
            "m1",
        )
        .await
        .unwrap();
    let mut kinds = Vec::new();
    while let Some(card) = live.waiting_card_or_end("t1").await {
        if let ItemBody::ApprovalRequest { kind, .. } = &card.body {
            kinds.push(*kind);
        }
        live.answer(&card, ApprovalDecision::AllowOnce).await;
        live.until(|output| match output {
            EngineOutput::ItemUpserted(item) if item.id == card.id && item.status.is_terminal() => {
                Some(())
            }
            _ => None,
        })
        .await;
    }
    let ended = live.terminal("t1").await;
    report(
        "codex",
        "turn 1 (an edit, then a command) asked with these cards",
        format!(
            "{kinds:?}, notes.txt written: {}, says 42: {}, {:?}",
            folder.join("notes.txt").is_file(),
            live.said("t1").contains("42"),
            ended.outcome
        ),
    );

    live.runner
        .send(
            input("t2", "Run the shell command `sleep 8` and then say done."),
            "m2",
        )
        .await
        .unwrap();
    if let Some(card) = live.waiting_card_or_end("t2").await {
        live.answer(&card, ApprovalDecision::AllowOnce).await;
    }
    let steered = live
        .runner
        .send(
            TurnInput {
                intent: InputIntent::Steer,
                ..input("t2", "Also end your reply with the word mango.")
            },
            "m2-steer",
        )
        .await;
    while let Some(card) = live.waiting_card_or_end("t2").await {
        live.answer(&card, ApprovalDecision::AllowOnce).await;
    }
    let ended = live.terminal("t2").await;
    report(
        "codex",
        "a steer from the sender joined the running turn",
        format!(
            "{steered:?}, says mango: {}, {:?}",
            live.said("t2").contains("mango"),
            ended.outcome
        ),
    );

    live.runner
        .send(
            input(
                "t3",
                "Remember the word apple. Reply with the single word ok.",
            ),
            "m3",
        )
        .await
        .unwrap();
    live.terminal("t3").await;
    live.runner
        .send(
            input(
                "t4",
                "Remember the word pear too. Reply with the single word ok.",
            ),
            "m4",
        )
        .await
        .unwrap();
    live.terminal("t4").await;
    let reverted = live
        .session
        .clone()
        .rollback(RollbackTarget::BeforeTurn {
            turn: TurnId::from("t4"),
            native_turn: live.native_turn_of("t4"),
            native_message: None,
        })
        .await;
    live.runner
        .send(input("t5", "Which words did I ask you to remember? Reply with them only, lowercase, comma separated."), "m5")
        .await
        .unwrap();
    live.terminal("t5").await;
    let said = live.said("t5");
    report(
        "codex",
        "rewind reverted the conversation",
        format!(
            "{} (said {said:?}, revert {:?})",
            said.contains("apple") && !said.contains("pear"),
            reverted.as_ref().map(|_| ())
        ),
    );

    report("codex", "plan limit windows reported", live.limits_seen());
    Box::new(live.session).close().await;
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs the installed Grok CLI against the person's own sign-in"]
async fn grok_live_checks() {
    let folder = scratch("grok");
    std::fs::write(folder.join("keep.txt"), "kept\n").unwrap();
    let gate = Arc::new(FolderGate {
        mode: MistyMode::Supervised,
        folder: folder.clone(),
        asks: Mutex::new(Vec::new()),
    });
    let mut env = base_env();
    env.push(("GROK_DISABLE_AUTOUPDATER".into(), "1".into()));
    env.push(("GROK_MEMORY".into(), "0".into()));
    let session_input = OpenSession {
        thread: ThreadId::from("live"),
        folder: folder.clone(),
        extra_dirs: vec![],
        binary: which("grok"),
        env,
        resume: None,
        selection: Selection::new(None, None, None),
        policy: RuntimePolicy::of(MistyMode::Supervised, false),
        mcp: serde_json::Value::Null,
        system: None,
        budget_usd: None,
        args: vec!["--deny".into(), "Read(/nonexistent-misty-check/**)".into()],
    };
    let adapter = AcpAdapter::new(AcpFlavor::Grok, Arc::new(LocalSpawner), gate.clone());
    let mut live = open(EngineKind::Acp(AcpFlavor::Grok), |sink| {
        adapter.open(session_input, sink)
    });

    live.runner
        .send(
            input(
                "t1",
                "Count slowly from one to five in words, one per line, then say done.",
            ),
            "m1",
        )
        .await
        .unwrap();
    let queued = live
        .runner
        .send(input("t1-next", "Also say mango."), "m1-steer")
        .await;
    report(
        "grok",
        "a message from the sender while a turn runs goes to the queue",
        format!("{queued:?}"),
    );
    assert_eq!(queued, Ok(SendOutcome::Queue(QueueReason::NoSteering)));
    let ended = live.terminal("t1").await;
    report("grok", "turn 1 ended", format!("{:?}", ended.outcome));

    let before = std::fs::read_to_string(folder.join("keep.txt")).unwrap();
    let refused = live
        .session
        .clone()
        .rollback(RollbackTarget::BeforeTurn {
            turn: TurnId::from("t1"),
            native_turn: None,
            native_message: None,
        })
        .await;
    let after = std::fs::read_to_string(folder.join("keep.txt")).unwrap();
    report(
        "grok",
        "rewind was refused before any file changed",
        format!(
            "refused: {}, file unchanged: {}",
            refused.is_err(),
            before == after
        ),
    );
    assert!(refused.is_err() && before == after);

    let session = live.session.native_session();
    let usage = session.as_deref().map(|session| {
        engine::acp::usage_reader::grok_usage(
            &PathBuf::from(std::env::var_os("HOME").unwrap()).join(".grok"),
            session,
        )
    });
    report(
        "grok",
        "usage numbers (Grok reports no plan limits)",
        format!("{usage:?}, limit windows {}", live.limits_seen()),
    );
    Box::new(live.session).close().await;
}
