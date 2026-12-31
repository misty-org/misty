use std::sync::{Arc, Mutex};

use futures_util::future::BoxFuture;

use super::*;
use crate::engine::harness::{
    Applied, ForkInput, NativeSession, RequestAnswer, RollbackTarget, RuntimePolicy, Selection,
    Snapshot,
};
use crate::engine::capabilities::Capabilities;
use crate::engine::ids::RequestId;
use crate::engine::items::{InputIntent, Item};
use crate::engine::output::TurnRecord;
use crate::engine::AcpFlavor;

#[derive(Default)]
struct Log {
    calls: Vec<String>,
    interrupt: Option<Result<(), InterruptError>>,
    steer: Option<Result<(), SteerError>>,
}

#[derive(Clone)]
struct Fake {
    caps: Capabilities,
    log: Arc<Mutex<Log>>,
}

impl Fake {
    fn new(engine: EngineKind) -> Self {
        Self {
            caps: Capabilities::for_engine(engine),
            log: Arc::default(),
        }
    }

    fn calls(&self) -> Vec<String> {
        self.log.lock().unwrap().calls.clone()
    }

    fn note(&self, call: String) {
        self.log.lock().unwrap().calls.push(call);
    }
}

impl EngineSession for Fake {
    fn capabilities(&self) -> &Capabilities {
        &self.caps
    }
    fn start_turn(&mut self, input: TurnInput) -> BoxFuture<'_, Result<(), AdapterError>> {
        self.note(format!("start {}", input.turn));
        Box::pin(async { Ok(()) })
    }
    fn steer(&mut self, input: SteerInput) -> BoxFuture<'_, Result<(), SteerError>> {
        self.note(format!("steer {} {}", input.turn, input.text));
        let result = self.log.lock().unwrap().steer.clone().unwrap_or(Ok(()));
        Box::pin(async move { result })
    }
    fn interrupt(&mut self, turn: TurnId) -> BoxFuture<'_, Result<(), InterruptError>> {
        self.note(format!("interrupt {turn}"));
        let result = self.log.lock().unwrap().interrupt.clone().unwrap_or(Ok(()));
        Box::pin(async move { result })
    }
    fn force_stop(&mut self) -> BoxFuture<'_, ()> {
        self.note("force_stop".into());
        Box::pin(async {})
    }
    fn answer(
        &mut self,
        _request: RequestId,
        _answer: RequestAnswer,
    ) -> BoxFuture<'_, Result<(), AdapterError>> {
        Box::pin(async { Ok(()) })
    }
    fn rollback(
        &mut self,
        _target: RollbackTarget,
    ) -> BoxFuture<'_, Result<Snapshot, AdapterError>> {
        Box::pin(async { Err(AdapterError::Unsupported("roll back")) })
    }
    fn fork(&mut self, _input: ForkInput) -> BoxFuture<'_, Result<NativeSession, AdapterError>> {
        Box::pin(async { Err(AdapterError::Unsupported("fork")) })
    }
    fn read_snapshot(&mut self) -> BoxFuture<'_, Result<Snapshot, AdapterError>> {
        Box::pin(async { Err(AdapterError::Unsupported("read a snapshot")) })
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
        self.note("close".into());
        Box::pin(async {})
    }
}

type Seen = Arc<Mutex<Vec<EngineOutput>>>;

fn runner(engine: EngineKind, config: impl FnOnce(&mut RunnerConfig)) -> (TurnRunner<Fake>, Seen) {
    let seen: Seen = Arc::default();
    let kept = Arc::clone(&seen);
    let mut settings = RunnerConfig::new(ThreadId::from("thread"), engine);
    config(&mut settings);
    let core = RunnerCore::new(
        settings,
        Arc::new(move |output| kept.lock().unwrap().push(output)),
    );
    (TurnRunner::new(core, Fake::new(engine)), seen)
}

fn input(turn: &str, sender: &str, text: &str) -> TurnInput {
    TurnInput {
        turn: TurnId::from(turn),
        text: text.into(),
        attachments: Vec::new(),
        sender: sender.into(),
        intent: InputIntent::TurnStart,
    }
}

fn terminal(turn: &str, outcome: TerminalOutcome, disposition: Disposition) -> EngineOutput {
    EngineOutput::Terminal(TurnTerminal {
        thread_id: ThreadId::from("thread"),
        turn_id: TurnId::from(turn),
        outcome,
        disposition,
        prompt_dropped: false,
    })
}

fn tool(turn: &str, id: &str, ordinal: u32) -> Item {
    Item::new(
        ItemId::from(id),
        ThreadId::from("thread"),
        TurnId::from(turn),
        ordinal,
        ItemBody::Tool {
            name: "Read".into(),
            server: None,
            input: serde_json::Value::Null,
            output: None,
            pictures: Vec::new(),
        },
    )
}

fn feed(runner: &TurnRunner<Fake>, output: EngineOutput) {
    runner.core().observe(output);
}

fn terminals(seen: &Seen) -> Vec<TurnTerminal> {
    seen.lock()
        .unwrap()
        .iter()
        .filter_map(|output| match output {
            EngineOutput::Terminal(terminal) => Some(terminal.clone()),
            _ => None,
        })
        .collect()
}

fn items(seen: &Seen) -> Vec<Item> {
    seen.lock()
        .unwrap()
        .iter()
        .filter_map(|output| output.item().cloned())
        .collect()
}

#[tokio::test]
async fn the_first_message_starts_a_turn_and_the_senders_next_one_steers() {
    let (runner, _) = runner(EngineKind::Claude, |_| {});
    let started = runner.send(input("t1", "ana", "hi"), "c1").await;
    assert_eq!(started, Ok(SendOutcome::Started));
    let steered = runner.send(input("t2", "ana", "also this"), "c2").await;
    assert_eq!(steered, Ok(SendOutcome::Steered));
    assert_eq!(
        runner.session().calls(),
        vec!["start t1", "steer t1 also this"]
    );
}

#[tokio::test]
async fn someone_elses_message_waits_in_the_queue() {
    let (runner, _) = runner(EngineKind::Claude, |_| {});
    runner.send(input("t1", "ana", "hi"), "c1").await.unwrap();
    let queued = runner.send(input("t2", "ben", "me too"), "c2").await;
    assert_eq!(queued, Ok(SendOutcome::Queue(QueueReason::NotTheSender)));
    assert_eq!(runner.session().calls(), vec!["start t1"]);
}

#[tokio::test]
async fn an_engine_that_cannot_steer_queues_the_senders_message() {
    let engine = EngineKind::Acp(AcpFlavor::Grok);
    let mut session = Fake::new(engine);
    session.caps.turns.supports_active_steering = false;
    let settings = RunnerConfig::new(ThreadId::from("thread"), engine);
    let runner = TurnRunner::new(RunnerCore::new(settings, Arc::new(|_| {})), session);
    runner.send(input("t1", "ana", "hi"), "c1").await.unwrap();
    let queued = runner.send(input("t2", "ana", "more"), "c2").await;
    assert_eq!(queued, Ok(SendOutcome::Queue(QueueReason::NoSteering)));
}

#[tokio::test]
async fn a_declined_steer_falls_back_to_the_queue() {
    let (runner, _) = runner(EngineKind::Claude, |_| {});
    runner.session().log.lock().unwrap().steer = Some(Err(SteerError::Declined(
        "A command needs a turn of its own.".into(),
    )));
    runner.send(input("t1", "ana", "hi"), "c1").await.unwrap();
    let queued = runner.send(input("t2", "ana", "/compact"), "c2").await;
    assert_eq!(
        queued,
        Ok(SendOutcome::Queue(QueueReason::Declined(
            "A command needs a turn of its own.".into()
        )))
    );
}

#[tokio::test]
async fn steering_waits_while_the_engine_compacts() {
    let (runner, _) = runner(EngineKind::Codex, |_| {});
    runner.send(input("t1", "ana", "hi"), "c1").await.unwrap();
    let compaction = Item::new(
        ItemId::from("compaction"),
        ThreadId::from("thread"),
        TurnId::from("t1"),
        1,
        ItemBody::Compaction {
            before_tokens: None,
            after_tokens: None,
            summary: None,
        },
    );
    feed(&runner, EngineOutput::upserted(&compaction));
    let queued = runner.send(input("t2", "ana", "more"), "c2").await;
    assert_eq!(queued, Ok(SendOutcome::Queue(QueueReason::Compacting)));
}

#[tokio::test]
async fn only_the_sender_may_stop() {
    let (runner, _) = runner(EngineKind::Claude, |_| {});
    assert_eq!(runner.stop("ana").await, StopOutcome::NothingRunning);
    runner.send(input("t1", "ana", "hi"), "c1").await.unwrap();
    assert_eq!(runner.stop("ben").await, StopOutcome::NotAllowed);
    assert_eq!(runner.stop("ana").await, StopOutcome::Interrupted);
    assert_eq!(runner.session().calls(), vec!["start t1", "interrupt t1"]);
}

#[tokio::test]
async fn an_interrupted_turn_keeps_its_process_warm() {
    let (runner, seen) = runner(EngineKind::Claude, |_| {});
    runner.send(input("t1", "ana", "hi"), "c1").await.unwrap();
    feed(&runner, EngineOutput::upserted(&tool("t1", "read", 1)));
    assert_eq!(runner.stop("ana").await, StopOutcome::Interrupted);
    feed(
        &runner,
        terminal("t1", TerminalOutcome::Interrupted, Disposition::Reusable),
    );
    assert!(runner.core().reusable());
    assert_eq!(runner.core().open_turn(), None);
    let settled = items(&seen)
        .into_iter()
        .rfind(|item| item.id.as_str() == "read")
        .unwrap();
    assert_eq!(settled.status, ItemStatus::Interrupted);
    assert!(!runner.session().calls().contains(&"force_stop".to_owned()));
    assert_eq!(
        runner.send(input("t2", "ana", "again"), "c2").await,
        Ok(SendOutcome::Started)
    );
}

#[tokio::test]
async fn an_unanswered_stop_becomes_a_force_stop_the_second_time() {
    let (runner, seen) = runner(EngineKind::Claude, |_| {});
    runner.session().log.lock().unwrap().interrupt = Some(Err(InterruptError::Timeout));
    runner.send(input("t1", "ana", "hi"), "c1").await.unwrap();
    assert_eq!(runner.stop("ana").await, StopOutcome::Unresponsive);
    assert_eq!(runner.core().open_turn(), Some(TurnId::from("t1")));
    assert_eq!(
        runner.send(input("t2", "ana", "more"), "c2").await,
        Ok(SendOutcome::Queue(QueueReason::Stopping))
    );
    assert_eq!(runner.stop("ana").await, StopOutcome::ForceStopped);
    let ended = terminals(&seen);
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].outcome, TerminalOutcome::Interrupted);
    assert_eq!(ended[0].disposition, Disposition::Broken);
    feed(
        &runner,
        terminal("t1", TerminalOutcome::Interrupted, Disposition::Broken),
    );
    assert_eq!(
        terminals(&seen).len(),
        1,
        "the adapter's late terminal is dropped"
    );
    assert!(!runner.core().reusable());
}

#[tokio::test]
async fn a_helper_that_goes_on_stays_open_when_its_turn_ends() {
    let (runner, seen) = runner(EngineKind::Codex, |_| {});
    runner.send(input("t1", "ana", "hi"), "c1").await.unwrap();
    let helper = Item::new(
        ItemId::from("helper"),
        ThreadId::from("thread"),
        TurnId::from("t1"),
        1,
        ItemBody::Subagent {
            subagent_id: "a".into(),
            prompt: String::new(),
            progress: None,
            result: None,
        },
    );
    feed(&runner, EngineOutput::upserted(&helper));
    feed(&runner, EngineOutput::upserted(&tool("t1", "tool", 2)));
    feed(&runner, EngineOutput::BackgroundWork { pending: 1 });
    feed(
        &runner,
        terminal("t1", TerminalOutcome::Completed, Disposition::Reusable),
    );
    let last = items(&seen);
    let of = |id: &str| last.iter().rfind(|item| item.id.as_str() == id).unwrap();
    assert!(!of("helper").status.is_terminal());
    assert_eq!(of("tool").status, ItemStatus::Completed);
}

#[tokio::test]
async fn every_ending_settles_what_is_still_open() {
    let (runner, seen) = runner(EngineKind::Codex, |_| {});
    runner.send(input("t1", "ana", "hi"), "c1").await.unwrap();
    feed(&runner, EngineOutput::upserted(&tool("t1", "tool", 1)));
    let card = Item::new(
        ItemId::from("card"),
        ThreadId::from("thread"),
        TurnId::from("t1"),
        2,
        ItemBody::Notice {
            level: NoticeLevel::Info,
            message: "kept".into(),
        },
    );
    feed(&runner, EngineOutput::upserted(&card));
    let failure = Failure::new(FailureClass::TransportError, "gone");
    feed(
        &runner,
        terminal(
            "t1",
            TerminalOutcome::Failed { failure },
            Disposition::Broken,
        ),
    );
    let last: Vec<Item> = items(&seen);
    let tool = last
        .iter()
        .rfind(|item| item.id.as_str() == "tool")
        .unwrap();
    assert_eq!(tool.status, ItemStatus::Failed);
    assert!(tool.completed_at_ms.is_some());
    let card = last
        .iter()
        .rfind(|item| item.id.as_str() == "card")
        .unwrap();
    assert_eq!(card.status, ItemStatus::Failed);
}

#[tokio::test]
async fn closing_a_session_mid_turn_settles_it() {
    let (runner, seen) = runner(EngineKind::Claude, |_| {});
    runner.send(input("t1", "ana", "hi"), "c1").await.unwrap();
    runner.close().await;
    let ended = terminals(&seen);
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].turn_id, TurnId::from("t1"));
    assert!(runner.session().calls().contains(&"close".to_owned()));
    assert_eq!(
        runner.send(input("t2", "ana", "hi"), "c2").await,
        Err(AdapterError::SessionStopped)
    );
}

fn usage(total: u64, cost: Option<f64>) -> EngineOutput {
    EngineOutput::UsageUpdated(TokenUsage {
        total,
        cost_usd: cost,
        ..TokenUsage::default()
    })
}

#[tokio::test]
async fn a_token_cap_counts_every_call_and_stops_the_turn_once() {
    let (runner, seen) = runner(EngineKind::Codex, |config| {
        config.caps.turn_tokens = Some(1000);
    });
    runner.send(input("t1", "ana", "hi"), "c1").await.unwrap();
    feed(&runner, usage(600, None));
    tokio::task::yield_now().await;
    assert!(!runner
        .session()
        .calls()
        .iter()
        .any(|call| call.starts_with("interrupt")));
    feed(&runner, usage(600, None));
    feed(&runner, usage(600, None));
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    let interrupts = runner
        .session()
        .calls()
        .into_iter()
        .filter(|call| call == "interrupt t1")
        .count();
    assert_eq!(interrupts, 1);
    feed(
        &runner,
        terminal("t1", TerminalOutcome::Interrupted, Disposition::Reusable),
    );
    let ended = terminals(&seen);
    match &ended[0].outcome {
        TerminalOutcome::Failed { failure } => {
            assert_eq!(failure.class, FailureClass::CapReached);
            assert_eq!(failure.message, CAP_REACHED_MESSAGE);
        }
        other => panic!("expected a cap failure, got {other:?}"),
    }
    assert!(items(&seen)
        .iter()
        .any(|item| matches!(&item.body, ItemBody::Error { failure, .. } if failure.class == FailureClass::CapReached)));
}

fn thread_usage(last: u64, thread_total: u64) -> EngineOutput {
    EngineOutput::UsageUpdated(TokenUsage {
        total: last,
        thread_total: Some(thread_total),
        ..TokenUsage::default()
    })
}

fn interrupts_of(runner: &TurnRunner<Fake>) -> usize {
    runner
        .session()
        .calls()
        .iter()
        .filter(|call| call.starts_with("interrupt"))
        .count()
}

#[tokio::test]
async fn codex_tokens_count_from_the_threads_total_so_a_turn_is_never_counted_twice() {
    for (updates, spent) in [
        (vec![(600, 5_600), (400, 6_000)], 1_000),
        (vec![(600, 5_600), (1_000, 6_000)], 1_000),
        (vec![(600, 5_600), (600, 5_600), (400, 6_000)], 1_000),
    ] {
        let (runner, _) = runner(EngineKind::Codex, |config| {
            config.caps.turn_tokens = Some(spent);
        });
        runner.send(input("t1", "ana", "hi"), "c1").await.unwrap();
        for (last, total) in &updates {
            feed(&runner, thread_usage(*last, *total));
        }
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert_eq!(
            interrupts_of(&runner),
            0,
            "{updates:?} counted more than {spent}"
        );
        feed(&runner, thread_usage(1, 6_001));
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
        assert_eq!(interrupts_of(&runner), 1, "{updates:?} missed the cap");
    }
}

#[tokio::test]
async fn a_cost_cap_applies_only_where_the_engine_reports_cost() {
    let (claude, _) = runner(EngineKind::Claude, |config| {
        config.caps.turn_cost_usd = Some(0.5);
    });
    claude.send(input("t1", "ana", "hi"), "c1").await.unwrap();
    feed(&claude, usage(10, Some(0.75)));
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    assert!(claude
        .session()
        .calls()
        .contains(&"interrupt t1".to_owned()));

    let (codex, _) = runner(EngineKind::Codex, |config| {
        config.caps.turn_cost_usd = Some(0.5);
    });
    codex.send(input("t1", "ana", "hi"), "c1").await.unwrap();
    feed(&codex, usage(10, Some(0.75)));
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    assert!(!codex
        .session()
        .calls()
        .iter()
        .any(|call| call.starts_with("interrupt")));
}

fn limited(reset_at_ms: i64) -> EngineOutput {
    terminal(
        "t1",
        TerminalOutcome::Failed {
            failure: Failure::usage_limit("You've hit your limit.", Some(reset_at_ms)),
        },
        Disposition::Reusable,
    )
}

#[tokio::test(start_paused = true)]
async fn a_usage_limit_schedules_one_wake_at_the_reset_with_its_reason() {
    let woken: Arc<Mutex<Vec<Wake>>> = Arc::default();
    let (runner, seen) = runner(EngineKind::Claude, |config| {
        config.resume_after_limit = true;
    });
    let kept = Arc::clone(&woken);
    runner
        .core()
        .set_waker(Some(Arc::new(move |wake| kept.lock().unwrap().push(wake))));
    runner
        .send(input("t1", "ana", "write it"), "c1")
        .await
        .unwrap();
    let reset = now_ms() + 60_000;
    feed(&runner, limited(reset));
    let wake = runner.core().pending_wake().unwrap();
    assert_eq!(wake.at_ms, reset);
    assert_eq!(wake.sender, "ana");
    assert_eq!(wake.text, "write it");
    assert!(matches!(
        &wake.reason,
        WakeReason::UsageLimitReset { failure } if failure.class == FailureClass::UsageLimit
    ));
    assert!(items(&seen).iter().any(|item| matches!(
        &item.body,
        ItemBody::Notice { message, .. } if message == LIMIT_RESUMES_MESSAGE
    )));
    tokio::time::sleep(Duration::from_millis(30_000)).await;
    assert!(woken.lock().unwrap().is_empty());
    tokio::time::sleep(Duration::from_millis(31_000)).await;
    let fired = woken.lock().unwrap().clone();
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].turn, TurnId::from("t1"));
    assert_eq!(runner.core().pending_wake(), None);
}

#[tokio::test(start_paused = true)]
async fn a_new_message_drops_the_wake() {
    let woken: Arc<Mutex<Vec<Wake>>> = Arc::default();
    let (runner, _) = runner(EngineKind::Claude, |config| {
        config.resume_after_limit = true;
    });
    let kept = Arc::clone(&woken);
    runner
        .core()
        .set_waker(Some(Arc::new(move |wake| kept.lock().unwrap().push(wake))));
    runner
        .send(input("t1", "ana", "write it"), "c1")
        .await
        .unwrap();
    feed(&runner, limited(now_ms() + 60_000));
    runner
        .send(input("t2", "ana", "something else"), "c2")
        .await
        .unwrap();
    assert_eq!(runner.core().pending_wake(), None);
    tokio::time::sleep(Duration::from_millis(120_000)).await;
    assert!(woken.lock().unwrap().is_empty());
}

#[tokio::test]
async fn without_resume_a_limit_only_says_so() {
    let (runner, seen) = runner(EngineKind::Claude, |_| {});
    runner
        .send(input("t1", "ana", "write it"), "c1")
        .await
        .unwrap();
    feed(&runner, limited(now_ms() + 60_000));
    assert_eq!(runner.core().pending_wake(), None);
    assert!(items(&seen).iter().any(|item| matches!(
        &item.body,
        ItemBody::Notice { message, .. } if message == LIMIT_WAITS_MESSAGE
    )));
}

#[tokio::test]
async fn a_continuation_turn_keeps_its_senders_right_to_stop() {
    let (runner, _) = runner(EngineKind::Claude, |_| {});
    runner.send(input("t1", "ana", "hi"), "c1").await.unwrap();
    feed(
        &runner,
        terminal("t1", TerminalOutcome::Completed, Disposition::Reusable),
    );
    let record = TurnRecord::new(
        ThreadId::from("thread"),
        TurnId::from("t1+1"),
        Some("ana".into()),
    );
    feed(&runner, EngineOutput::TurnUpdated(record));
    assert_eq!(runner.core().open_turn(), Some(TurnId::from("t1+1")));
    assert_eq!(runner.stop("ben").await, StopOutcome::NotAllowed);
    assert_eq!(runner.stop("ana").await, StopOutcome::Interrupted);
}

#[tokio::test(start_paused = true)]
async fn a_refused_stop_or_a_queued_message_keeps_the_senders_wake() {
    let (runner, _) = runner(EngineKind::Claude, |config| {
        config.resume_after_limit = true;
    });
    runner.core().set_waker(Some(Arc::new(|_wake: Wake| {})));
    runner
        .send(input("t1", "ana", "write it"), "c1")
        .await
        .unwrap();
    feed(&runner, limited(now_ms() + 60_000));
    assert!(runner.core().pending_wake().is_some());
    assert_eq!(runner.stop("ben").await, StopOutcome::NothingRunning);
    assert_eq!(runner.force_stop("ben").await, StopOutcome::NothingRunning);
    assert!(runner.core().pending_wake().is_some());
    let record = TurnRecord::new(
        ThreadId::from("thread"),
        TurnId::from("t1+1"),
        Some("ana".into()),
    );
    feed(&runner, EngineOutput::TurnUpdated(record));
    assert_eq!(
        runner.send(input("t2", "ben", "me too"), "c2").await,
        Ok(SendOutcome::Queue(QueueReason::NotTheSender))
    );
    assert_eq!(runner.stop("ben").await, StopOutcome::NotAllowed);
    assert_eq!(runner.force_stop("ben").await, StopOutcome::NotAllowed);
    assert!(runner.core().pending_wake().is_some());
    assert_eq!(runner.stop("ana").await, StopOutcome::Interrupted);
    assert_eq!(runner.core().pending_wake(), None);
}

#[tokio::test(start_paused = true)]
async fn the_senders_stop_with_nothing_running_drops_the_wake() {
    let (runner, _) = runner(EngineKind::Claude, |config| {
        config.resume_after_limit = true;
    });
    runner.core().set_waker(Some(Arc::new(|_wake: Wake| {})));
    runner
        .send(input("t1", "ana", "write it"), "c1")
        .await
        .unwrap();
    feed(&runner, limited(now_ms() + 60_000));
    assert_eq!(runner.stop("ana").await, StopOutcome::NothingRunning);
    assert_eq!(runner.core().pending_wake(), None);
}

#[tokio::test]
async fn caps_are_left_alone_for_an_engine_that_counts_only_as_the_turn_ends() {
    let (grok, seen) = runner(EngineKind::Acp(AcpFlavor::Grok), |config| {
        config.caps.turn_tokens = Some(100);
    });
    grok.send(input("t1", "ana", "hi"), "c1").await.unwrap();
    feed(&grok, usage(5_000, None));
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    assert!(!grok
        .session()
        .calls()
        .iter()
        .any(|call| call.starts_with("interrupt")));
    feed(
        &grok,
        terminal("t1", TerminalOutcome::Completed, Disposition::Reusable),
    );
    assert_eq!(terminals(&seen)[0].outcome, TerminalOutcome::Completed);
}

#[tokio::test]
async fn same_owner_device_can_stop_scheduled_and_other_device_turns_and_escalate() {
    let (runner, seen) = runner(EngineKind::Claude, |config| {
        config.same_owner_control = true;
    });
    runner
        .send(input("t1", "schedule", "nightly check"), "c1")
        .await
        .unwrap();
    runner.session().log.lock().unwrap().interrupt = Some(Err(InterruptError::Timeout));
    // Any confirmed owner device can stop a scheduled turn and escalate on timeout.
    assert_eq!(
        runner.stop_with_escalation("dev_iphone", true).await,
        StopOutcome::ForceStopped
    );
    assert!(runner.session().calls().contains(&"force_stop".to_owned()));
    let ended = terminals(&seen);
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].outcome, TerminalOutcome::Interrupted);
}
