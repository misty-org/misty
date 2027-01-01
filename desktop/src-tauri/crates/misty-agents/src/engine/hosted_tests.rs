use serde_json::json;

use super::*;
use crate::engine::engine::AcpFlavor;
use crate::engine::harness::{AdapterError, InterruptError, Snapshot, SteerError, SteerInput};
use crate::engine::modes::MistyMode;

#[test]
fn a_spec_survives_the_wire_and_opens_the_same_session() {
    let spec = HostedSpec {
        engine: EngineKind::Acp(AcpFlavor::Grok),
        thread: ThreadId::from("thread-1"),
        folder: PathBuf::from("/chats/thread-1"),
        extra_dirs: vec![PathBuf::from("/Users/me/site")],
        binary: PathBuf::from("grok"),
        env: vec![("PATH".into(), "/usr/bin".into())],
        resume: Some(NativeSession {
            session_id: "s1".into(),
            ..NativeSession::default()
        }),
        selection: Selection::new(Some("grok-4".into()), None, None),
        policy: RuntimePolicy::of(MistyMode::Plan, true),
        mcp: json!({ "misty": { "type": "http" } }),
        system: Some("Be brief.".into()),
        budget_usd: Some(1.5),
        args: vec!["--deny".into(), "Read(~/.claude/**)".into()],
        reported_modes: vec![],
        thread_config: Value::Null,
        writable: vec![PathBuf::from("/Users/me/site")],
        observe: vec!["session/update:available_commands_update".into()],
        caps: Caps {
            turn_tokens: Some(10),
            turn_cost_usd: None,
        },
        interrupt_timeout_ms: Some(2_000),
    };
    let wire = serde_json::to_string(&spec).unwrap();
    let back: HostedSpec = serde_json::from_str(&wire).unwrap();
    assert_eq!(back, spec);
    let open = back.open_session();
    assert_eq!(
        open.args,
        vec![
            OsString::from("--deny"),
            OsString::from("Read(~/.claude/**)")
        ]
    );
    assert_eq!(
        open.env,
        vec![(OsString::from("PATH"), OsString::from("/usr/bin"))]
    );
    assert_eq!(open.policy.mode(), MistyMode::Plan);
    assert_eq!(back.runner_config().caps.turn_tokens, Some(10));
    assert_eq!(back.interrupt_timeout(), Some(Duration::from_secs(2)));
}

#[test]
fn only_the_frames_asked_for_are_observed() {
    let wanted = vec![
        "rate_limit_event".to_owned(),
        "system/init".to_owned(),
        "account/rateLimits/updated".to_owned(),
        "session/update:available_commands_update".to_owned(),
    ];
    assert!(observes(&wanted, &json!({ "type": "rate_limit_event" })));
    assert!(observes(
        &wanted,
        &json!({ "type": "system", "subtype": "init" })
    ));
    assert!(!observes(
        &wanted,
        &json!({ "type": "system", "subtype": "status" })
    ));
    assert!(observes(
        &wanted,
        &json!({ "method": "account/rateLimits/updated", "params": {} })
    ));
    assert!(observes(
        &wanted,
        &json!({ "method": "session/update", "params": { "update": { "sessionUpdate": "available_commands_update" } } })
    ));
    assert!(!observes(
        &wanted,
        &json!({ "method": "session/update", "params": { "update": { "sessionUpdate": "agent_message_chunk" } } })
    ));
    assert!(!observes(&[], &json!({ "type": "rate_limit_event" })));
}

#[test]
fn skills_are_the_dollar_words_of_the_text() {
    assert_eq!(
        skills_wanted("use $deploy, then $lint. not$this $"),
        vec!["deploy", "lint"]
    );
    assert!(skills_wanted("nothing here").is_empty());
}

#[test]
fn calls_and_outcomes_travel_as_json() {
    let call = Call::CancelScheduledJob { id: "t1".into() };
    let back: Call = serde_json::from_value(serde_json::to_value(&call).unwrap()).unwrap();
    assert_eq!(back, call);
    let queued = SendOutcome::Queue(crate::engine::turn_runner::QueueReason::Declined(
        "why".into(),
    ));
    let back: SendOutcome = serde_json::from_value(serde_json::to_value(&queued).unwrap()).unwrap();
    assert_eq!(back, queued);
    let back: StopOutcome =
        serde_json::from_value(serde_json::to_value(StopOutcome::Unresponsive).unwrap()).unwrap();
    assert_eq!(back, StopOutcome::Unresponsive);
}

#[test]
fn a_monitor_is_not_the_command_it_runs() {
    assert_eq!(
        classify_claude_task_kind("local_bash", Some("Monitor")),
        "monitor"
    );
    assert_eq!(
        classify_claude_task_kind("local_bash", Some("Bash")),
        "command"
    );
    assert_eq!(classify_claude_task_kind("", Some("PowerShell")), "command");
    assert_eq!(classify_claude_task_kind("", Some("Agent")), "subagent");
}

#[test]
fn a_wakeup_shows_the_time_claude_code_really_set() {
    let mut tracked = TrackedBackground::default();
    tracked.observe_claude(&json!({ "type": "assistant", "message": { "content": [{
        "type": "tool_use", "id": "w", "name": "ScheduleWakeup",
        "input": { "delaySeconds": 5, "prompt": "Look again" },
    }] } }));
    tracked.observe_claude(&json!({
        "type": "user",
        "tool_use_result": { "scheduledFor": 4_102_444_800_000_i64 },
        "message": { "content": [
            { "type": "tool_result", "tool_use_id": "w", "content": "Next wakeup scheduled." },
        ] },
    }));
    let jobs = tracked.snapshot().scheduled_jobs;
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].next_run_at_ms, Some(4_102_444_800_000));
}

/// An engine that stops only the work it is told it can.
#[derive(Clone)]
struct Stops {
    can_stop: &'static [&'static str],
    clears_commands: bool,
    runs: bool,
}

impl EngineSession for Stops {
    fn start_turn(&mut self, _: TurnInput) -> BoxFuture<'_, Result<(), AdapterError>> {
        unimplemented!()
    }
    fn steer(&mut self, _: SteerInput) -> BoxFuture<'_, Result<(), SteerError>> {
        unimplemented!()
    }
    fn interrupt(&mut self, _: TurnId) -> BoxFuture<'_, Result<(), InterruptError>> {
        unimplemented!()
    }
    fn force_stop(&mut self) -> BoxFuture<'_, ()> {
        unimplemented!()
    }
    fn answer_by<'a>(
        &'a self,
        _: RequestId,
        _: RequestAnswer,
        _: &'a str,
    ) -> BoxFuture<'a, Result<(), AdapterError>> {
        unimplemented!()
    }
    fn rollback(&mut self, _: RollbackTarget) -> BoxFuture<'_, Result<Snapshot, AdapterError>> {
        unimplemented!()
    }
    fn fork(&mut self, _: ForkInput) -> BoxFuture<'_, Result<NativeSession, AdapterError>> {
        unimplemented!()
    }
    fn background_pending(&self) -> u32 {
        0
    }
    fn close(self: Box<Self>) -> BoxFuture<'static, ()> {
        Box::pin(async {})
    }
}

impl Session for Stops {
    fn open_turn(&self) -> Option<TurnId> {
        None
    }
    fn native_session(&self) -> Option<String> {
        None
    }
    fn running(&self) -> BoxFuture<'static, bool> {
        let runs = self.runs;
        Box::pin(async move { runs })
    }
    fn call(&self, call: Call) -> BoxFuture<'static, Result<Value, String>> {
        let told = match call {
            Call::StopAllBackground => Ok(Value::Bool(self.clears_commands)),
            Call::StopBackground { id, .. } if !self.can_stop.contains(&id.as_str()) => {
                Err("It wouldn't stop.".to_owned())
            }
            _ => Ok(Value::Null),
        };
        Box::pin(async move { told })
    }
}

fn working() -> Mutex<TrackedBackground> {
    let task = |id: &str, kind: &str| TrackedBackgroundTask {
        id: id.into(),
        kind: kind.into(),
        status: "running".into(),
        ..Default::default()
    };
    Mutex::new(TrackedBackground {
        tasks: vec![task("server", "command"), task("helper", "subagent")],
        ..Default::default()
    })
}

fn still_running(tracker: &Mutex<TrackedBackground>) -> Vec<String> {
    let running = lock(tracker).running();
    running.into_iter().map(|(id, _)| id).collect()
}

#[tokio::test]
async fn work_that_would_not_stop_is_still_shown_as_running() {
    let engine = Stops {
        can_stop: &["helper"],
        clears_commands: false,
        runs: true,
    };
    let tracker = working();
    let refused = stop_background(&engine, &tracker, "server", None).await;
    assert_eq!(refused, Err("It wouldn't stop.".into()));
    assert_eq!(still_running(&tracker), ["server", "helper"]);
    assert_eq!(stop_all_background(&engine, &tracker).await, (1, 1));
    assert_eq!(still_running(&tracker), ["server"]);
}

#[tokio::test]
async fn commands_cleared_at_once_and_work_of_a_closed_program_count_as_stopped() {
    let clears = Stops {
        can_stop: &[],
        clears_commands: true,
        runs: true,
    };
    let tracker = working();
    assert_eq!(stop_all_background(&clears, &tracker).await, (1, 1));
    assert_eq!(still_running(&tracker), ["helper"]);

    let closed = Stops {
        clears_commands: false,
        runs: false,
        ..clears
    };
    let tracker = working();
    assert_eq!(stop_all_background(&closed, &tracker).await, (2, 0));
    assert!(still_running(&tracker).is_empty());
}
