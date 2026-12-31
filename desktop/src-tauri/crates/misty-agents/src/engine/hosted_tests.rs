use serde_json::json;

use super::*;
use crate::engine::engine::AcpFlavor;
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
    let call = Call::StopTask { task: "t1".into() };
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
fn resolves_jsonl_wire_protocol_from_args_or_thread_config() {
    let mut spec = HostedSpec {
        engine: EngineKind::CURSOR,
        thread: ThreadId::from("t-cursor"),
        folder: PathBuf::from("/tmp"),
        extra_dirs: Vec::new(),
        binary: PathBuf::from("cursor-agent"),
        env: Vec::new(),
        resume: None,
        selection: Selection::default(),
        policy: RuntimePolicy::of(MistyMode::AcceptEdits, false),
        mcp: Value::Null,
        system: None,
        budget_usd: None,
        args: Vec::new(),
        reported_modes: Vec::new(),
        thread_config: Value::Null,
        writable: Vec::new(),
        observe: Vec::new(),
        caps: Caps::default(),
        interrupt_timeout_ms: None,
    };
    assert_eq!(spec.resolved_jsonl_protocol(), None);

    spec.args = vec!["--output-format".into(), "stream-json".into()];
    assert_eq!(
        spec.resolved_jsonl_protocol(),
        Some(JsonlProtocol::StreamJson)
    );

    spec.args = vec!["--mode".into(), "rpc".into()];
    assert_eq!(spec.resolved_jsonl_protocol(), Some(JsonlProtocol::PiRpc));

    spec.args = Vec::new();
    spec.thread_config = json!({ "protocol": "generic_jsonl" });
    assert_eq!(
        spec.resolved_jsonl_protocol(),
        Some(JsonlProtocol::GenericJsonl)
    );

    spec.thread_config = json!({ "protocol": "acp" });
    spec.args = vec!["--output-format".into(), "stream-json".into()];
    assert_eq!(spec.resolved_jsonl_protocol(), None);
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
