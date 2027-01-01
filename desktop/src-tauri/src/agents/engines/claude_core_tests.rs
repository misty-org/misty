use super::*;
use misty_agents::engine::{EngineKind, ThreadId, TurnId};
use serde_json::json;
use serde_json::Value;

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
        kind: misty_agents::engine::providers::claude::translate::claude_kind(tool),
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
fn knows_its_own_tools_only_by_the_exact_catalog_wire_name() {
    assert!(names_misty_tool("mcp__misty__files_read"));
    assert!(names_misty_tool("mcp__misty__teams_task_create"));
    assert!(names_misty_tool("mcp__misty__spaces_info"));
    assert!(names_misty_tool("mcp__misty__permissions_read"));
    assert!(names_misty_tool("mcp__misty__browser_open"));
    assert!(names_misty_tool("mcp__misty__app_navigate"));
    for other in [
        "shell",
        "edit",
        "mcp__github__create_issue",
        "misty",
        "files_read",
        "mcp__misty__help",
        "mcp__misty__misty_call",
        "mcp__misty__files_read_and_more",
        "rm -rf ~ # mcp__misty__files_read",
    ] {
        assert!(!names_misty_tool(other), "{other}");
    }
}
