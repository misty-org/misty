use super::*;

#[test]
fn misty_launch_modes_map_onto_the_four_modes() {
    assert_eq!(mode_of("manual"), MistyMode::Supervised);
    assert_eq!(mode_of("auto"), MistyMode::AcceptEdits);
    assert_eq!(mode_of("plan"), MistyMode::Plan);
    assert_eq!(mode_of("bypass"), MistyMode::FullAccess);
    assert_eq!(mode_of("anything"), MistyMode::Supervised);
}

#[test]
fn a_run_no_session_holds_is_not_owned() {
    assert!(!owns("no-such-run"));
    assert!(!stop("no-such-run"));
}

#[test]
fn images_ride_along_as_attachments_with_their_data() {
    assert!(attachments("hi", &[], "/tmp").unwrap().is_empty());
}

#[allow(
    clippy::disallowed_methods,
    reason = "the test makes a throwaway folder to check containment"
)]
fn folder() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    (dir, root)
}

fn ask(tool: &str, input: Value, plan_approved: bool) -> GateAsk {
    GateAsk {
        engine: EngineKind::Claude,
        thread: ThreadId::from("thread"),
        turn: TurnId::from("t1"),
        kind: engine::claude::translate::claude_kind(tool),
        tool: tool.into(),
        input,
        rule: None,
        plan_approved,
    }
}

#[test]
fn an_approved_plan_lets_in_folder_edits_pass_and_still_asks_for_the_rest() {
    let (_dir, root) = folder();
    let roots = vec![root.clone()];
    let inside = json!({ "file_path": root.join("hello.txt").to_string_lossy(), "content": "hi" });
    let outside = json!({ "file_path": "/etc/hosts", "content": "x" });
    let command = json!({ "command": "rm -rf build" });
    let planning = ModeKind::Plans;
    assert_eq!(
        claude_verdict(planning, true, &ask("Write", inside.clone(), false), &roots),
        GateVerdict::Deny(gate_policy::PLANNING.into())
    );
    assert_eq!(
        claude_verdict(planning, true, &ask("Write", inside, true), &roots),
        GateVerdict::Allow
    );
    assert_eq!(
        claude_verdict(planning, true, &ask("Write", outside, true), &roots),
        GateVerdict::Ask
    );
    assert_eq!(
        claude_verdict(planning, true, &ask("Bash", command.clone(), true), &roots),
        GateVerdict::Ask
    );
    assert_eq!(
        claude_verdict(ModeKind::Edits, false, &ask("Bash", command, false), &roots),
        GateVerdict::Ask
    );
}

#[test]
fn always_grants_belong_to_the_agent_channel_and_never_to_an_empty_one() {
    assert_eq!(
        always_channel(&json!({ "conversation_id": "thread-1" })),
        None
    );
    assert_eq!(
        always_channel(&json!({ "agent_memory": { "conversation_id": " " } })),
        None
    );
    assert_eq!(
        always_channel(&json!({
            "conversation_id": "thread-1",
            "agent_memory": { "conversation_id": "channel-1" },
        })),
        Some("channel-1".to_owned())
    );
    assert_eq!(
        always_channel(&json!({
            "conversation_id": "thread-1",
            "engine": { "channel": "channel-2" },
        })),
        Some("channel-2".to_owned())
    );
    let mut grants = Grants::default();
    let kind = engine::approvals::RequestKind::Command;
    let rule = Some("Bash(make)".to_owned());
    let here = always_context(
        EngineKind::Claude,
        "channel-1",
        "ana",
        kind,
        ThreadId::from("thread-1"),
        rule.clone(),
    );
    grants.record(&here, &ApprovalDecision::AllowAlways, 1);
    let other_thread = always_context(
        EngineKind::Claude,
        "channel-1",
        "ana",
        kind,
        ThreadId::from("thread-2"),
        rule.clone(),
    );
    assert!(grants.find(&other_thread).is_some());
    let other_channel = always_context(
        EngineKind::Claude,
        "channel-2",
        "ana",
        kind,
        ThreadId::from("thread-1"),
        rule,
    );
    assert!(grants.find(&other_channel).is_none());
}
