use super::*;

#[test]
fn every_registered_engine_has_an_adapter() {
    for id in crate::engines::support::config::ENGINES {
        assert!(engine_by_id(id).is_some(), "{id}");
    }
}

fn req(permission: Option<&str>) -> SendRequest {
    SendRequest {
        permission: permission.map(str::to_string),
        ..SendRequest::for_test("/tmp", "hi")
    }
}

fn build(engine: &dyn Engine, req: &SendRequest) -> Result<BuiltCommand, String> {
    let _home = crate::engines::support::paths::HOME_ENV_LOCK.lock();
    engine.build_command(req, "fake-bin")
}

fn argv(engine: &dyn Engine, req: &SendRequest) -> Vec<String> {
    let built = build(engine, req).unwrap();
    built
        .command
        .as_std()
        .get_args()
        .map(|a| a.to_string_lossy().to_string())
        .collect()
}

#[test]
fn unsupported_mode_falls_back_to_first_supported() {
    let codex = codex::CodexEngine;
    assert_eq!(codex.resolve_permission(Some("plan")), "plan");
    assert_eq!(codex.resolve_permission(Some("read-only")), "read-only");
    assert_eq!(codex.resolve_permission(Some("manual")), "read-only");
    assert_eq!(codex.resolve_permission(None), "read-only");
    let grok = grok::GrokEngine;
    assert_eq!(grok.resolve_permission(Some("auto")), "manual");
    assert_eq!(grok.resolve_permission(Some("plan")), "plan");
    assert_eq!(grok.resolve_permission(Some("read-only")), "manual");
}

#[test]
fn claude_maps_modes_to_permission_flags() {
    let e = claude::ClaudeEngine::new();
    let auto = argv(&e, &req(Some("auto")));
    assert!(auto.contains(&"--permission-mode".to_string()));
    assert!(auto.contains(&"acceptEdits".to_string()));
    assert!(!auto.contains(&"--dangerously-skip-permissions".to_string()));
    assert!(auto
        .windows(3)
        .any(|w| w == ["--allowedTools", "WebSearch", "WebFetch"]));

    let manual = argv(&e, &req(Some("manual")));
    assert!(manual.contains(&"default".to_string()));
    assert!(!manual.contains(&"--allowedTools".to_string()));

    let plan = argv(&e, &req(Some("plan")));
    assert!(plan.contains(&"plan".to_string()));

    let bypass = argv(&e, &req(Some("bypass")));
    if e.supported_permissions().contains(&"bypass") {
        assert!(bypass.contains(&"--dangerously-skip-permissions".to_string()));
        assert!(bypass.contains(&"--settings".to_string()));
        assert!(!bypass.contains(&"--permission-mode".to_string()));
    } else {
        assert!(!bypass.contains(&"--dangerously-skip-permissions".to_string()));
    }
}

#[test]
fn plan_capability_matrix_matches_the_adapter_evidence() {
    let typed: Vec<(Box<dyn Engine>, plan_review::PlanReviewKind)> = vec![
        (
            Box::new(codex::CodexEngine),
            plan_review::PlanReviewKind::NextTurn,
        ),
        (
            Box::new(grok::GrokEngine),
            plan_review::PlanReviewKind::NativeRequest,
        ),
    ];
    for (engine, kind) in typed {
        let id = engine.id().to_string();
        match engine.plan_approval() {
            PlanApproval::Typed { review_kind, .. } => assert_eq!(review_kind, kind, "{id}"),
            other => panic!("{id} must be Typed, got {other:?}"),
        }
        assert!(
            engine.supported_permissions().contains(&"plan"),
            "{id} picker must offer plan"
        );
    }
}

#[test]
fn claude_passes_granted_dirs_as_add_dir() {
    let e = claude::ClaudeEngine::new();
    let mut r = req(Some("auto"));
    r.additional_dirs = vec![
        "/data/shared".to_string(),
        "/tmp".to_string(),
        "   ".to_string(),
        "/data/shared".to_string(),
    ];
    let args = argv(&e, &r);
    let pairs: Vec<&[String]> = args.windows(2).filter(|w| w[0] == "--add-dir").collect();
    assert_eq!(pairs.len(), 1, "{args:?}");
    assert_eq!(pairs[0][1], "/data/shared");
}
