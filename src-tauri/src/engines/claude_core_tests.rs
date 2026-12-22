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

