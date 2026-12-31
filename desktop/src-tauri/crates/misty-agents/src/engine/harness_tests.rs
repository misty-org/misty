use std::sync::{Arc, Mutex};

use futures_util::FutureExt;

use super::*;
use crate::engine::ids::ItemId;
use crate::engine::items::{ItemBody, ItemStatus};
use crate::engine::modes;
use crate::engine::output::EngineOutput;

struct Still;

struct StillSession {
    caps: Capabilities,
    out: OutputSink,
    thread: ThreadId,
    running: Option<TurnId>,
}

impl EngineAdapter for Still {
    fn engine(&self) -> EngineKind {
        EngineKind::ACP
    }
    fn static_capabilities(&self) -> Capabilities {
        Capabilities::for_engine(EngineKind::ACP)
    }
    fn modes(&self, caps: &Capabilities, sandboxed: bool) -> ModeSupport {
        modes::support(self.engine(), caps, sandboxed, &[])
    }
    fn needs_own_turn(&self, text: &str) -> bool {
        text.starts_with('/')
    }
    fn open_session<'a>(
        &'a self,
        input: OpenSession,
        out: OutputSink,
    ) -> BoxFuture<'a, Result<Box<dyn EngineSession>, AdapterError>> {
        let caps = self.static_capabilities();
        Box::pin(async move {
            Ok(Box::new(StillSession {
                caps,
                out,
                thread: input.thread,
                running: None,
            }) as Box<dyn EngineSession>)
        })
    }
}

impl EngineSession for StillSession {
    fn capabilities(&self) -> &Capabilities {
        &self.caps
    }
    fn start_turn(&mut self, input: TurnInput) -> BoxFuture<'_, Result<(), AdapterError>> {
        Box::pin(async move {
            if self.running.is_some() {
                return Err(AdapterError::ThreadInUse);
            }
            let mut item = Item::new(
                ItemId::from("i"),
                self.thread.clone(),
                input.turn.clone(),
                0,
                ItemBody::AssistantMessage {
                    text: input.text,
                    streaming: false,
                },
            );
            item.finish(ItemStatus::Completed, 1);
            (self.out)(EngineOutput::upserted(&item));
            self.running = Some(input.turn);
            Ok(())
        })
    }
    fn steer(&mut self, _input: SteerInput) -> BoxFuture<'_, Result<(), SteerError>> {
        let supported = self.caps.turns.supports_active_steering;
        Box::pin(async move {
            if supported {
                Ok(())
            } else {
                Err(SteerError::Unsupported)
            }
        })
    }
    fn interrupt(&mut self, turn: TurnId) -> BoxFuture<'_, Result<(), InterruptError>> {
        Box::pin(async move {
            match self.running.take() {
                Some(running) if running == turn => Ok(()),
                _ => Err(InterruptError::NotActive),
            }
        })
    }
    fn force_stop(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.running = None;
        })
    }
    fn answer(
        &mut self,
        request: RequestId,
        _answer: RequestAnswer,
    ) -> BoxFuture<'_, Result<(), AdapterError>> {
        Box::pin(async move { Err(AdapterError::UnknownRequest(request)) })
    }
    fn rollback(
        &mut self,
        _target: RollbackTarget,
    ) -> BoxFuture<'_, Result<Snapshot, AdapterError>> {
        Box::pin(async { Err(AdapterError::Unsupported("set its conversation back")) })
    }
    fn fork(&mut self, _input: ForkInput) -> BoxFuture<'_, Result<NativeSession, AdapterError>> {
        Box::pin(async { Err(AdapterError::Unsupported("fork a thread")) })
    }
    fn read_snapshot(&mut self) -> BoxFuture<'_, Result<Snapshot, AdapterError>> {
        Box::pin(async { Err(AdapterError::Unsupported("read its conversation")) })
    }
    fn set_mode(&mut self, _policy: RuntimePolicy) -> BoxFuture<'_, Result<Applied, AdapterError>> {
        Box::pin(async { Ok(Applied::NextTurn) })
    }
    fn set_selection(
        &mut self,
        _selection: Selection,
    ) -> BoxFuture<'_, Result<Applied, AdapterError>> {
        Box::pin(async { Ok(Applied::NextTurn) })
    }
    fn background_pending(&self) -> u32 {
        0
    }
    fn close(self: Box<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async {})
    }
}

fn open(folder: &str) -> OpenSession {
    OpenSession {
        thread: ThreadId::from("th"),
        folder: PathBuf::from(folder),
        extra_dirs: vec![],
        binary: PathBuf::from("still"),
        env: vec![],
        resume: None,
        selection: Selection::default(),
        policy: RuntimePolicy::of(MistyMode::Supervised, false),
        mcp: Value::Null,
        system: None,
        budget_usd: None,
        args: vec![],
    }
}

#[test]
fn the_traits_are_object_safe_and_drive_a_session() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink_seen = seen.clone();
    let sink: OutputSink = Arc::new(move |output| sink_seen.lock().unwrap().push(output));
    let adapter: Box<dyn EngineAdapter> = Box::new(Still);
    assert!(adapter.needs_own_turn("/compact"));
    let modes = adapter.modes(&adapter.static_capabilities(), true);
    assert_eq!(modes.offered, [MistyMode::Supervised]);
    let mut session = adapter
        .open_session(open("/tmp"), sink)
        .now_or_never()
        .unwrap()
        .unwrap();
    let turn = TurnId::from("t1");
    let input = TurnInput {
        turn: turn.clone(),
        text: "hi".into(),
        attachments: vec![],
        sender: "ana".into(),
        intent: InputIntent::TurnStart,
    };
    session
        .start_turn(input.clone())
        .now_or_never()
        .unwrap()
        .unwrap();
    assert_eq!(
        session.start_turn(input).now_or_never().unwrap(),
        Err(AdapterError::ThreadInUse)
    );
    assert_eq!(
        session
            .steer(SteerInput {
                turn: turn.clone(),
                text: "also".into(),
                attachments: vec![],
                sender: "ana".into(),
                client_message_id: "m".into(),
            })
            .now_or_never()
            .unwrap(),
        Ok(())
    );
    assert_eq!(
        session.interrupt(turn.clone()).now_or_never().unwrap(),
        Ok(())
    );
    assert_eq!(
        session.interrupt(turn).now_or_never().unwrap(),
        Err(InterruptError::NotActive)
    );
    assert!(matches!(
        session
            .rollback(RollbackTarget::ThreadStart)
            .now_or_never()
            .unwrap(),
        Err(AdapterError::Unsupported(_))
    ));
    assert_eq!(seen.lock().unwrap().len(), 1);
    session.close().now_or_never().unwrap();
}

#[test]
fn the_default_sentinel_is_never_a_choice() {
    let selection = Selection::new(
        Some("Default".into()),
        Some(" high ".into()),
        Some(String::new()),
    );
    assert_eq!(selection.model, None);
    assert_eq!(selection.effort.as_deref(), Some("high"));
    assert_eq!(selection.service_tier, None);
}

#[test]
fn a_policy_names_its_mode() {
    let policy = RuntimePolicy::of(MistyMode::Plan, true);
    assert_eq!(policy.runtime, RuntimeMode::Supervised);
    assert_eq!(policy.mode(), MistyMode::Plan);
}

#[test]
fn answers_and_targets_serialize() {
    let answer = RequestAnswer::Approval(ApprovalDecision::DenyWithNote("no".into()));
    assert_eq!(
        serde_json::to_value(&answer).unwrap(),
        serde_json::json!({ "kind": "approval", "answer": { "decision": "deny_with_note", "note": "no" } })
    );
    let plan = RequestAnswer::Plan(PlanDecision::KeepPlanning {
        note: Some("more".into()),
    });
    let sent = serde_json::json!({ "kind": "plan", "answer": { "plan": "keep_planning", "note": "more" } });
    assert_eq!(serde_json::to_value(&plan).unwrap(), sent);
    assert_eq!(serde_json::from_value::<RequestAnswer>(sent).unwrap(), plan);
    assert_eq!(
        serde_json::from_value::<RequestAnswer>(
            serde_json::json!({ "kind": "plan", "answer": { "plan": "approve" } })
        )
        .unwrap(),
        RequestAnswer::Plan(PlanDecision::Approve)
    );
    let target = RollbackTarget::BeforeTurn {
        turn: TurnId::from("t"),
        native_turn: None,
        native_message: Some("uuid".into()),
    };
    assert_eq!(
        serde_json::to_value(&target).unwrap()["nativeMessage"],
        "uuid"
    );
    assert_eq!(
        AdapterError::Unsupported("fork a thread").to_string(),
        "This engine can't fork a thread."
    );
}

#[test]
fn turn_input_round_trips_for_turn_start_and_steer() {
    for intent in [InputIntent::TurnStart, InputIntent::Steer] {
        let input = TurnInput {
            turn: TurnId::from("turn-1"),
            text: "hello".into(),
            attachments: vec![],
            sender: "dev-phone".into(),
            intent,
        };
        let encoded = serde_json::to_string(&input).unwrap();
        let decoded: TurnInput = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, input);
    }
}

fn typed(text: &str) -> Option<Command> {
    command(text, crate::engine::providers::of(EngineKind::Claude))
}

#[test]
fn a_command_is_taken_only_when_it_is_the_whole_message() {
    assert_eq!(typed(" /stop "), Some(Command::Stop));
    assert_eq!(typed("/stop using tabs"), None);
    assert_eq!(typed("please /stop"), None);
    assert_eq!(typed("/Users/me/file.txt is broken"), None);
    assert_eq!(typed("//goal"), None);
    let title = "Fix the build".to_owned();
    assert_eq!(
        typed("/rename  Fix   the\nbuild"),
        Some(Command::Rename { title })
    );
}

#[test]
fn a_goal_can_come_before_or_after_its_words() {
    let set = |objective: &str| {
        Some(Command::Goal {
            goal: GoalCommand::Set {
                objective: objective.to_owned(),
            },
        })
    };
    assert_eq!(typed("/goal ship it"), set("ship it"));
    assert_eq!(typed("ship it /goal"), set("ship it"));
    let goal = GoalCommand::Resume;
    assert_eq!(typed("/goal continue"), Some(Command::Goal { goal }));
}

#[test]
fn a_loop_reads_how_often_it_repeats() {
    let start = |prompt: &str, every_minutes| {
        Some(Command::Loop {
            repeat: LoopCommand::Start {
                prompt: prompt.to_owned(),
                every_minutes,
            },
        })
    };
    assert_eq!(typed("/loop 10m check it"), start("check it", Some(10)));
    assert_eq!(
        typed("/loop every 2 hours check it"),
        start("check it", Some(120))
    );
    assert_eq!(typed("/loop 99999 days x"), start("x", Some(MOST_MINUTES)));
    assert_eq!(
        typed("/loop 3 files at a time"),
        start("3 files at a time", None)
    );
    assert_eq!(typed("/loop check it"), start("check it", None));
    let repeat = LoopCommand::Stop;
    assert_eq!(typed("/loop off"), Some(Command::Loop { repeat }));
}

#[test]
fn an_agent_keeps_its_own_command_of_the_same_name() {
    let text = "/goal Ship It".to_owned();
    assert_eq!(typed("/claude:goal Ship It"), Some(Command::Tell { text }));
    assert_eq!(typed("/plugin:goal ship it"), None);
}

#[test]
fn compact_is_offered_only_where_the_agent_takes_it() {
    let has = |kind| {
        commands(crate::engine::providers::of(kind))
            .iter()
            .any(|listed| listed.name == "compact")
    };
    assert!(has(EngineKind::Claude) && has(EngineKind::Codex) && has(EngineKind::PI));
    assert!(!has(EngineKind::GROK));
    let grok = crate::engine::providers::of(EngineKind::GROK);
    assert_eq!(command("/compact", grok), None);
}
