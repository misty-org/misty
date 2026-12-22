use super::*;
use engine::ThreadId;

#[test]
fn acp_adapter_routes_exclude_native_protocols() {
    assert_eq!(super::flavor_of("gemini"), Some(AcpFlavor::Gemini));
    assert_eq!(super::flavor_of("grok"), Some(AcpFlavor::Grok));
    assert_eq!(super::flavor_of("agy"), Some(AcpFlavor::Agy));
    assert_eq!(super::flavor_of("claude"), None);
    assert_eq!(super::flavor_of("codex"), None);
}

#[test]
fn launch_levels_map_onto_misty_s_modes() {
    assert_eq!(super::mode_of("bypass"), MistyMode::FullAccess);
    assert_eq!(super::mode_of("auto"), MistyMode::AcceptEdits);
    assert_eq!(super::mode_of("plan"), MistyMode::Plan);
    assert_eq!(super::mode_of("ask"), MistyMode::Supervised);
    assert_eq!(super::mode_of("manual"), MistyMode::Supervised);
}

#[test]
fn grok_runs_keep_the_engines_transcripts_denied() {
    let rules: Vec<String> = super::deny_rules()
        .iter()
        .map(|rule| rule.to_string_lossy().into_owned())
        .collect();
    assert!(rules
        .chunks(2)
        .all(|pair| pair[0] == "--deny" && pair[1].starts_with("Read(")));
    assert!(rules.iter().any(|rule| rule.contains("/.grok/sessions/")));
}

fn edit(plan_approved: bool) -> GateAsk {
    GateAsk {
        engine: EngineKind::Acp(AcpFlavor::Grok),
        thread: ThreadId::from("thread"),
        turn: TurnId::from("t1"),
        kind: engine::approvals::RequestKind::FileChange,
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
