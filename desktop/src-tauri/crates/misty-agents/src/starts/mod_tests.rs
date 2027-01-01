use super::*;

#[test]
fn internal_contributions_append_after_the_visible_prompt_in_stable_order() {
    let prompt = effective_prompt(
        "visible",
        vec![
            PromptContribution {
                content: "system context".into(),
                placement: PromptPlacement::SystemTail,
                visibility: "internal".into(),
            },
            PromptContribution {
                content: "request context".into(),
                placement: PromptPlacement::RequestTail,
                visibility: "internal".into(),
            },
        ],
    );

    assert_eq!(
        prompt,
        "visible\n\n[Misty internal system-tail]\nsystem context\n\n[Misty internal request-tail]\nrequest context"
    );
}

#[test]
fn engine_bin_prefers_codex_home_bin() {
    let dir = std::env::temp_dir().join(format!("misty-codex-home-bin-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let candidate = dir.join("bin").join("codex");
    std::fs::write(&candidate, "#!/bin/sh\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&candidate, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut settings = crate::starts::config::engine_support::settings::AppSettings {
        codex_home: Some(dir.to_string_lossy().into_owned()),
        ..Default::default()
    };
    let resolved = engine_bin(&settings, "codex");
    assert_eq!(std::path::PathBuf::from(&resolved), candidate);

    #[cfg(unix)]
    {
        settings.bin_overrides.insert(
            "codexBin".to_string(),
            serde_json::Value::String("/bin/sh".to_string()),
        );
        assert_eq!(engine_bin(&settings, "codex"), "/bin/sh");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_model_from_the_space_is_a_plain_name_never_an_option() {
    for name in [
        "gemini-2.5-pro",
        "claude-opus-4[1m]",
        "grok-code-fast-1:beta",
        "openai/gpt-5",
        "high",
    ] {
        assert!(plain_choice(name), "{name}");
    }
    for name in ["--yolo", "-y", "x --yolo", "x\n--yolo", "", "x;rm", "$(id)"] {
        assert!(!plain_choice(name), "{name}");
    }
}

#[test]
fn every_registered_engine_has_an_adapter() {
    for id in crate::starts::config::engine_support::config::ENGINES {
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
    let _home = crate::starts::config::support::HOME_ENV_LOCK.lock();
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
