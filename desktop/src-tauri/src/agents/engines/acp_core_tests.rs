use super::*;
use misty_agents::engine::AcpFlavor;
use misty_agents::engine::{EngineKind, ThreadId, TurnId};
use serde_json::json;

#[test]
fn grok_runs_keep_the_engines_transcripts_denied() {
    let rules: Vec<String> = deny_rules(&crate::engines::SendRequest::for_test("/w", "hi"))
        .unwrap()
        .iter()
        .map(|rule| rule.to_string_lossy().into_owned())
        .collect();
    assert!(rules
        .chunks(2)
        .all(|pair| pair[0] == "--deny" && pair[1].ends_with(')')));
    assert!(rules.iter().any(|rule| rule.contains("/.grok/sessions/")));
}

fn edit(plan_approved: bool) -> GateAsk {
    GateAsk {
        engine: EngineKind::Acp(AcpFlavor::Grok),
        thread: ThreadId::from("thread"),
        turn: TurnId::from("t1"),
        kind: misty_agents::engine::approvals::RequestKind::FileChange,
        tool: "Write".into(),
        input: json!({ "kind": "edit", "locations": [{ "path": "/w/a.txt" }] }),
        rule: Some("edit:/w/a.txt".into()),
        plan_approved,
    }
}

#[test]
fn a_planning_run_refuses_changes_until_its_plan_is_approved_then_asks() {
    let roots = vec![PathBuf::from("/w")];
    assert_eq!(
        verdict(&edit(false), &roots, true),
        GateVerdict::Deny(client_policy::PLANNING.to_owned())
    );
    assert_eq!(verdict(&edit(true), &roots, true), GateVerdict::Ask);
    assert_eq!(verdict(&edit(false), &roots, false), GateVerdict::Ask);
}
