use super::*;
use engine::ThreadId;
use engine::TurnId;

fn ask(kind: RequestKind, input: Value, plan_approved: bool) -> GateAsk {
    GateAsk {
        engine: EngineKind::Codex,
        thread: ThreadId::from("thread"),
        turn: TurnId::from("t1"),
        kind,
        tool: "apply_patch".into(),
        input,
        rule: None,
        plan_approved,
    }
}

fn change(path: &str, kind: &str) -> Value {
    json!({ "changes": [{ "path": path, "kind": kind }], "grantRoot": null })
}

#[test]
fn accept_edits_passes_a_patch_only_inside_the_runs_folders() {
    let folder = tempfile::tempdir().unwrap();
    let roots = vec![folder.path().to_path_buf()];
    let inside = folder
        .path()
        .join("notes.txt")
        .to_string_lossy()
        .into_owned();
    let edit = ask(RequestKind::FileChange, change(&inside, "add"), false);
    assert_eq!(
        verdict(ModeKind::Edits, false, &edit, &roots),
        GateVerdict::Allow
    );
    assert_eq!(
        verdict(ModeKind::Asks, false, &edit, &roots),
        GateVerdict::Ask
    );
    let outside = ask(
        RequestKind::FileChange,
        change("/etc/hosts", "update"),
        false,
    );
    assert_eq!(
        verdict(ModeKind::Edits, false, &outside, &roots),
        GateVerdict::Ask
    );
    let removal = ask(RequestKind::FileChange, change(&inside, "delete"), false);
    assert_eq!(
        verdict(ModeKind::Edits, false, &removal, &roots),
        GateVerdict::Ask
    );
    let widen = ask(
        RequestKind::FileChange,
        json!({ "changes": [{ "path": inside, "kind": "add" }], "grantRoot": "/" }),
        false,
    );
    assert_eq!(
        verdict(ModeKind::Edits, false, &widen, &roots),
        GateVerdict::Ask
    );
    let unknown = ask(RequestKind::FileChange, json!({ "changes": [] }), false);
    assert_eq!(
        verdict(ModeKind::Edits, false, &unknown, &roots),
        GateVerdict::Ask
    );
}

#[test]
fn commands_ask_unless_the_run_has_full_access() {
    let roots = vec![PathBuf::from("/work")];
    let command = ask(RequestKind::Command, json!({ "command": "ls" }), false);
    assert_eq!(
        verdict(ModeKind::Edits, false, &command, &roots),
        GateVerdict::Ask
    );
    assert_eq!(
        verdict(ModeKind::NoAsking, false, &command, &roots),
        GateVerdict::Allow
    );
}

#[test]
fn a_plan_changes_nothing_until_it_is_approved() {
    let folder = tempfile::tempdir().unwrap();
    let roots = vec![folder.path().to_path_buf()];
    let inside = folder.path().join("a.md").to_string_lossy().into_owned();
    let before = ask(RequestKind::FileChange, change(&inside, "add"), false);
    assert!(matches!(
        verdict(ModeKind::Plans, true, &before, &roots),
        GateVerdict::Deny(_)
    ));
    let after = ask(RequestKind::FileChange, change(&inside, "add"), true);
    assert_eq!(
        verdict(ModeKind::Plans, true, &after, &roots),
        GateVerdict::Allow
    );
    let command = ask(RequestKind::Command, json!({ "command": "ls" }), true);
    assert_eq!(
        verdict(ModeKind::Plans, true, &command, &roots),
        GateVerdict::Ask
    );
}

#[test]
fn launch_levels_map_to_mistys_modes() {
    assert_eq!(mode_of("read-only"), MistyMode::Supervised);
    assert_eq!(mode_of("auto"), MistyMode::AcceptEdits);
    assert_eq!(mode_of("plan"), MistyMode::Plan);
    assert_eq!(mode_of("bypass"), MistyMode::FullAccess);
}

#[test]
fn a_recorded_codex_turn_projects_its_patch_and_command_as_tool_rows() {
    use engine::codex::translate::{Effect, State};
    use engine::output::EngineOutput;
    let fixture = include_str!("../../crates/engine/testdata/codex/edit_passes_command_asks.ndjson");
    let mut state = State::new(ThreadId::from("thread"), None, false);
    let mut projector = super::Projector::default();
    let mut payloads = Vec::new();
    let mut project = |projector: &mut super::Projector, outputs: Vec<EngineOutput>| {
        for output in outputs {
            payloads.extend(projector.project(&output));
        }
    };
    let input = TurnInput {
        turn: TurnId::from("run-1"),
        text: "go".into(),
        attachments: vec![],
        sender: "ana".into(),
        intent: InputIntent::TurnStart,
    };
    projector.expect_turn(&input.turn);
    let opened = state.opened("codex-thread", None, None);
    project(&mut projector, opened);
    let begun = state.begin_turn(&input, 1);
    project(&mut projector, begun);
    for line in fixture.lines() {
        let entry: Value = serde_json::from_str(line).unwrap();
        if entry["type"] != "emit_inbound" || entry["frame"]["method"].is_null() {
            continue;
        }
        let mut frame = entry["frame"].clone();
        if frame["params"]["threadId"].is_string() {
            frame["params"]["threadId"] = json!("codex-thread");
        }
        let effects = state.on_message(&frame, 2);
        let mut outputs = Vec::new();
        for effect in effects {
            match effect {
                Effect::Out(output) => outputs.push(output),
                Effect::Gate { native, ask } => {
                    let verdict = if ask.kind == RequestKind::FileChange {
                        GateVerdict::Allow
                    } else {
                        GateVerdict::Ask
                    };
                    for effect in state.gate_result(&native, verdict, 3) {
                        if let Effect::Out(output) = effect {
                            outputs.push(output);
                        }
                    }
                }
                _ => {}
            }
        }
        project(&mut projector, outputs);
    }
    let names: Vec<String> = payloads
        .iter()
        .filter(|payload| payload.kind == "message")
        .filter_map(|payload| payload.data["text"].as_str().map(str::to_owned))
        .collect();
    assert!(names.iter().any(|name| name == "apply_patch"), "{names:?}");
    assert!(names.iter().any(|name| name == "Bash"), "{names:?}");
    assert!(payloads.iter().any(|payload| payload.kind == "waiting"));
    assert!(payloads.iter().any(|payload| payload.kind == "done"));
}
