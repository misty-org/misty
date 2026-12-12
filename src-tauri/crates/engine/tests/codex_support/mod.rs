#![allow(
    dead_code,
    clippy::disallowed_methods,
    reason = "shared by the Codex recorder and its replay suite, which use different parts and make throwaway folders"
)]
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use engine::adapter::{
    EngineSession, ForkInput, NativeSession, OpenSession, PlanDecision, RequestAnswer,
    RollbackTarget, RuntimePolicy, Selection, SteerInput, TurnInput,
};
use engine::approvals::{ApprovalDecision, RequestKind};
use engine::codex::{CodexAdapter, CodexSession};
use engine::gate::{Gate, GateAsk, GateVerdict};
use engine::items::{InputIntent, ItemBody, ItemStatus, PlanReviewState};
use engine::modes::MistyMode;
use engine::output::{EngineOutput, TurnTerminal};
use engine::transport::{ProcessControl, Spawner};
use engine::{Item, OutputSink, RequestId, ThreadId, TurnId};
use futures_util::future::BoxFuture;
use serde_json::Value;
use tokio::sync::mpsc;

pub const WAIT: Duration = Duration::from_secs(240);

pub struct FolderGate {
    pub mode: MistyMode,
    pub folder: PathBuf,
    pub asks: Mutex<Vec<GateAsk>>,
}

fn real(path: &Path) -> PathBuf {
    let mut kept = PathBuf::new();
    for ancestor in path.ancestors() {
        if let Ok(found) = std::fs::canonicalize(ancestor) {
            let rest = path.strip_prefix(ancestor).unwrap_or(Path::new(""));
            kept = found.join(rest);
            break;
        }
    }
    kept
}

impl FolderGate {
    fn inside(&self, ask: &GateAsk) -> bool {
        let root = real(&self.folder);
        let changes = ask.input["changes"].as_array().cloned().unwrap_or_default();
        !changes.is_empty()
            && ask.input["grantRoot"].is_null()
            && changes.iter().all(|change| {
                change["kind"].as_str() != Some("delete")
                    && change["path"]
                        .as_str()
                        .map(|path| real(&self.folder.join(path)).starts_with(&root))
                        .unwrap_or(false)
            })
    }
}

impl Gate for FolderGate {
    fn decide(&self, ask: GateAsk) -> BoxFuture<'static, GateVerdict> {
        self.asks.lock().unwrap().push(ask.clone());
        let verdict = match self.mode {
            MistyMode::FullAccess => GateVerdict::Allow,
            MistyMode::Supervised => GateVerdict::Ask,
            _ if ask.kind == RequestKind::FileChange && self.inside(&ask) => GateVerdict::Allow,
            _ => GateVerdict::Ask,
        };
        Box::pin(async move { verdict })
    }
}

pub struct Run {
    pub session: CodexSession,
    pub outputs: mpsc::UnboundedReceiver<EngineOutput>,
    pub seen: Vec<EngineOutput>,
    pub gate: Arc<FolderGate>,
    pub controls: Arc<Mutex<Vec<Arc<dyn ProcessControl>>>>,
}

pub struct Setup {
    pub folder: PathBuf,
    pub binary: PathBuf,
    pub env: Vec<(OsString, OsString)>,
    pub mode: MistyMode,
    pub resume: Option<NativeSession>,
}

pub fn selection() -> Selection {
    Selection::new(None, Some("low".into()), None)
}

pub fn open(
    setup: Setup,
    spawner: Arc<dyn Spawner>,
    controls: Arc<Mutex<Vec<Arc<dyn ProcessControl>>>>,
) -> Run {
    open_tuned(setup, spawner, controls, |adapter| adapter)
}

pub fn open_tuned(
    setup: Setup,
    spawner: Arc<dyn Spawner>,
    controls: Arc<Mutex<Vec<Arc<dyn ProcessControl>>>>,
    tune: impl FnOnce(CodexAdapter) -> CodexAdapter,
) -> Run {
    let (send, outputs) = mpsc::unbounded_channel();
    let sink: OutputSink = Arc::new(move |output| {
        let _ = send.send(output);
    });
    let gate = Arc::new(FolderGate {
        mode: setup.mode,
        folder: setup.folder.clone(),
        asks: Mutex::new(Vec::new()),
    });
    let adapter = tune(CodexAdapter::new(spawner, gate.clone()));
    let input = OpenSession {
        thread: ThreadId::from("thread-1"),
        folder: setup.folder,
        extra_dirs: vec![],
        binary: setup.binary,
        env: setup.env,
        resume: setup.resume,
        selection: selection(),
        policy: RuntimePolicy::of(setup.mode, true),
        mcp: Value::Null,
        system: None,
        budget_usd: None,
        args: vec![],
    };
    Run {
        session: adapter.open(input, sink),
        outputs,
        seen: Vec::new(),
        gate,
        controls,
    }
}

pub fn turn(id: &str, text: &str) -> TurnInput {
    TurnInput {
        turn: TurnId::from(id),
        text: text.into(),
        attachments: vec![],
        sender: "ana".into(),
        intent: InputIntent::TurnStart,
    }
}

impl Run {
    pub async fn until<T>(&mut self, mut found: impl FnMut(&EngineOutput) -> Option<T>) -> T {
        if let Some(value) = self.seen.iter().find_map(&mut found) {
            return value;
        }
        loop {
            let next = tokio::time::timeout(WAIT, self.outputs.recv())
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

    pub async fn terminal(&mut self, turn: &str) -> TurnTerminal {
        let turn = TurnId::from(turn);
        self.until(|output| match output {
            EngineOutput::Terminal(terminal) if terminal.turn_id == turn => Some(terminal.clone()),
            _ => None,
        })
        .await
    }

    pub fn terminal_seen(&self, turn: &str) -> TurnTerminal {
        let turn = TurnId::from(turn);
        self.seen
            .iter()
            .find_map(|output| match output {
                EngineOutput::Terminal(terminal) if terminal.turn_id == turn => {
                    Some(terminal.clone())
                }
                _ => None,
            })
            .expect("the turn ended")
    }

    pub async fn item(&mut self, test: impl Fn(&Item) -> bool) -> Item {
        self.until(|output| match output {
            EngineOutput::ItemUpserted(item) if test(item) => Some((**item).clone()),
            _ => None,
        })
        .await
    }

    pub async fn request(&mut self, kind: &str) -> RequestId {
        let kind = kind.to_owned();
        let item = self
            .item(|item| item.kind() == kind && item.status == ItemStatus::Waiting)
            .await;
        match item.body {
            ItemBody::ApprovalRequest { request_id, .. }
            | ItemBody::InputRequest { request_id, .. } => request_id,
            ItemBody::ProposedPlan {
                review: PlanReviewState::Waiting { request_id },
                ..
            } => request_id,
            other => panic!("not a request: {other:?}"),
        }
    }

    pub async fn running_command(&mut self) -> Item {
        self.item(|item| {
            matches!(item.body, ItemBody::Command { .. }) && item.status == ItemStatus::Running
        })
        .await
    }

    pub fn final_items(&self) -> Vec<Item> {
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

    pub fn native_turn_of(&self, turn: &str) -> Option<String> {
        let turn = TurnId::from(turn);
        self.seen.iter().rev().find_map(|output| match output {
            EngineOutput::TurnUpdated(record) if record.turn_id == turn => {
                record.native.turn_id.clone()
            }
            _ => None,
        })
    }

    pub async fn approve(&mut self, decision: ApprovalDecision) {
        let request = self.request("approval_request").await;
        self.session
            .answer(request, RequestAnswer::Approval(decision))
            .await
            .unwrap();
    }

    pub async fn finish_allowing(&mut self, turn: &str) -> TurnTerminal {
        let turn = TurnId::from(turn);
        let mut answered: Vec<RequestId> = Vec::new();
        let mut at = 0;
        loop {
            if at == self.seen.len() {
                let next = tokio::time::timeout(WAIT, self.outputs.recv())
                    .await
                    .expect("the engine went quiet")
                    .expect("the session's outputs ended");
                self.seen.push(next);
            }
            let output = self.seen[at].clone();
            at += 1;
            match output {
                EngineOutput::Terminal(terminal) if terminal.turn_id == turn => return terminal,
                EngineOutput::ItemUpserted(item) if item.status == ItemStatus::Waiting => {
                    if let ItemBody::ApprovalRequest { request_id, .. } = &item.body {
                        if !answered.contains(request_id) {
                            answered.push(request_id.clone());
                            self.session
                                .answer(
                                    request_id.clone(),
                                    RequestAnswer::Approval(ApprovalDecision::AllowOnce),
                                )
                                .await
                                .unwrap();
                        }
                    }
                }
                _ => {}
            }
        }
    }

    pub async fn close(self) -> Vec<Option<i32>> {
        Box::new(self.session.clone()).close().await;
        let controls = self.controls.lock().unwrap().clone();
        let mut codes = Vec::new();
        for control in controls {
            codes.push(control.wait().await);
        }
        codes
    }
}

pub const EDIT_THEN_COMMAND: &str = "Use apply_patch to create a file named hello.txt containing the word hi. Then run the shell command python3 -c \"print(6*7)\" and reply with its output only.";
pub const COMMAND_TWO: &str =
    "Run the shell command python3 -c \"print(2+3)\" and reply with its output only.";
pub const COMMAND_NINE: &str =
    "Run the shell command python3 -c \"print(9)\" and reply with its output only.";
pub const SLEEP_SHORT: &str =
    "Run the shell command sleep 8 and then reply with the single word done.";
pub const SLEEP_LONG: &str =
    "Run the shell command sleep 40 and then reply with the single word done.";
pub const DENY_NOTE: &str = "Don't run Python here. Reply with the single word skipped.";
pub const STEER_TEXT: &str = "Also add the word banana to your reply.";

pub async fn plain_answer(run: &mut Run) {
    run.session
        .start_turn(turn("t1", "Reply with exactly the word: pong"))
        .await
        .unwrap();
    run.terminal("t1").await;
}

pub async fn edit_passes_command_asks(run: &mut Run) {
    run.session
        .start_turn(turn("t1", EDIT_THEN_COMMAND))
        .await
        .unwrap();
    run.approve(ApprovalDecision::AllowOnce).await;
    run.terminal("t1").await;
}

pub async fn allow_thread_then_auto(run: &mut Run) {
    run.session
        .start_turn(turn("t1", COMMAND_TWO))
        .await
        .unwrap();
    run.approve(ApprovalDecision::AllowThread).await;
    run.terminal("t1").await;
    run.session
        .start_turn(turn("t2", COMMAND_TWO))
        .await
        .unwrap();
    run.terminal("t2").await;
}

pub async fn deny_with_note(run: &mut Run) {
    run.session
        .start_turn(turn("t1", COMMAND_NINE))
        .await
        .unwrap();
    run.approve(ApprovalDecision::DenyWithNote(DENY_NOTE.into()))
        .await;
    run.terminal("t1").await;
}

pub async fn cancel(run: &mut Run) {
    run.session
        .start_turn(turn("t1", COMMAND_NINE))
        .await
        .unwrap();
    run.approve(ApprovalDecision::Cancel).await;
    run.terminal("t1").await;
}

pub async fn full_access(run: &mut Run) {
    run.session
        .start_turn(turn("t1", COMMAND_TWO))
        .await
        .unwrap();
    run.terminal("t1").await;
}

pub async fn supervised_edit_asks(run: &mut Run) {
    run.session
        .start_turn(turn(
            "t1",
            "Use apply_patch to create a file named note.txt containing the word ok, then reply with the single word finished.",
        ))
        .await
        .unwrap();
    run.approve(ApprovalDecision::Deny).await;
    run.terminal("t1").await;
}

pub async fn steer_mid_turn(run: &mut Run) {
    run.session
        .start_turn(turn("t1", SLEEP_SHORT))
        .await
        .unwrap();
    run.running_command().await;
    run.session
        .steer(SteerInput {
            turn: TurnId::from("t1"),
            text: STEER_TEXT.into(),
            attachments: vec![],
            sender: "ana".into(),
            client_message_id: "steer-1".into(),
        })
        .await
        .unwrap();
    run.terminal("t1").await;
}

pub async fn interrupt_during_tool(run: &mut Run) {
    run.session
        .start_turn(turn("t1", SLEEP_LONG))
        .await
        .unwrap();
    run.running_command().await;
    run.session.interrupt(TurnId::from("t1")).await.unwrap();
    run.terminal("t1").await;
}

pub async fn process_exit_mid_turn(run: &mut Run) {
    run.session
        .start_turn(turn("t1", SLEEP_LONG))
        .await
        .unwrap();
    run.running_command().await;
    run.session.force_stop().await;
    run.terminal("t1").await;
}

pub async fn rollback(run: &mut Run) {
    run.session
        .start_turn(turn(
            "t1",
            "Remember the word apple. Reply with the single word ok.",
        ))
        .await
        .unwrap();
    run.terminal("t1").await;
    run.session
        .start_turn(turn(
            "t2",
            "Remember the word pear too. Reply with the single word ok.",
        ))
        .await
        .unwrap();
    run.terminal("t2").await;
    let native = run.native_turn_of("t2");
    run.session
        .rollback(RollbackTarget::BeforeTurn {
            turn: TurnId::from("t2"),
            native_turn: native,
            native_message: None,
        })
        .await
        .unwrap();
    run.session
        .start_turn(turn(
            "t3",
            "Which words did I ask you to remember? Reply with them only, lowercase, comma separated.",
        ))
        .await
        .unwrap();
    run.terminal("t3").await;
}

pub async fn fork(run: &mut Run) -> NativeSession {
    run.session
        .start_turn(turn(
            "t1",
            "Remember the word kiwi. Reply with the single word ok.",
        ))
        .await
        .unwrap();
    run.terminal("t1").await;
    let native = run.native_turn_of("t1");
    run.session
        .fork(ForkInput {
            at: Some(TurnId::from("t1")),
            native_turn: native,
            target_thread: ThreadId::from("thread-2"),
        })
        .await
        .unwrap()
}

pub async fn resume_after_exit(run: &mut Run) {
    run.session
        .start_turn(turn(
            "t1",
            "Remember the word plum. Reply with the single word ok.",
        ))
        .await
        .unwrap();
    run.terminal("t1").await;
    Box::new(run.session.clone()).close().await;
    run.session
        .start_turn(turn(
            "t2",
            "Which word did I ask you to remember? Reply with it only, lowercase.",
        ))
        .await
        .unwrap();
    run.terminal("t2").await;
}

pub async fn plan_approved(run: &mut Run) {
    run.session
        .start_turn(turn(
            "t1",
            "Plan, in at most three short steps, how to add a file named README.md whose only line is the title Demo. Keep the plan short.",
        ))
        .await
        .unwrap();
    let request = run.request("proposed_plan").await;
    let held = async {
        while run.session.native_turn().is_some() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(WAIT, held)
        .await
        .expect("the turn should wait on its plan once Codex ends it");
    assert_eq!(run.session.open_turn(), Some(TurnId::from("t1")));
    run.session
        .answer(request, RequestAnswer::Plan(PlanDecision::Approve))
        .await
        .unwrap();
    run.finish_allowing("t1").await;
}
