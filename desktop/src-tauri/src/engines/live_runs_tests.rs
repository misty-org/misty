use super::*;

#[test]
fn only_engines_with_an_adapter_have_a_kind() {
    assert_eq!(kind_of("claude"), Some(EngineKind::Claude));
    assert_eq!(kind_of("codex"), Some(EngineKind::Codex));
    assert_eq!(kind_of("gemini"), Some(EngineKind::Acp(AcpFlavor::Gemini)));
    assert_eq!(kind_of("acp"), None);
    assert_eq!(kind_of("something-else"), None);
}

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
    assert!(live_of("no-such-run").is_none());
    assert!(!stop("no-such-run"));
}
