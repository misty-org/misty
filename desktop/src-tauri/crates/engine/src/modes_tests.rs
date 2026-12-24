use super::*;

fn support_for(engine: EngineKind, sandboxed: bool, acp_modes: &[&str]) -> ModeSupport {
    let modes: Vec<String> = acp_modes.iter().map(|id| id.to_string()).collect();
    support(engine, &Capabilities::for_engine(engine), sandboxed, &modes)
}

#[test]
fn ids_round_trip() {
    for mode in MistyMode::ALL {
        assert_eq!(MistyMode::from_id(mode.id()), Some(mode));
        assert_eq!(MistyMode::of(mode.runtime(), mode.interaction()), mode);
    }
    assert_eq!(MistyMode::from_id("auto"), Some(MistyMode::Auto));
    assert_eq!(MistyMode::from_id("unknown"), None);
    assert_eq!(MistyMode::Plan.runtime(), RuntimeMode::Supervised);
    assert_eq!(MistyMode::Auto.runtime(), RuntimeMode::Auto);
    assert_eq!(MistyMode::AcceptEdits.label(), "Accept edits");
    assert_eq!(MistyMode::Auto.label(), "Auto");
}

#[test]
fn the_offered_modes_follow_what_each_engine_enforces() {
    use MistyMode::*;
    assert_eq!(
        support_for(EngineKind::Claude, true, &[]).offered,
        [Supervised, AcceptEdits, Auto, Plan, FullAccess]
    );
    assert_eq!(
        support_for(EngineKind::Claude, false, &[]).offered,
        [Supervised, AcceptEdits, Auto, Plan]
    );
    assert_eq!(
        support_for(EngineKind::Codex, true, &[]).offered,
        [Supervised, AcceptEdits, Auto, Plan, FullAccess]
    );
    assert_eq!(
        support_for(EngineKind::GROK, true, &[]).offered,
        [Supervised, Plan, FullAccess]
    );
    assert_eq!(
        support_for(EngineKind::AGY, true, &[]).offered,
        [Supervised, AcceptEdits, Auto, FullAccess]
    );
    assert_eq!(
        support_for(EngineKind::OPENCODE, true, &[]).offered,
        [Supervised, AcceptEdits, Auto, Plan, FullAccess]
    );
    assert_eq!(
        support_for(EngineKind::PI, true, &[]).offered,
        [Supervised, AcceptEdits, FullAccess]
    );
    assert_eq!(
        support_for(EngineKind::ACP, true, &[]).offered,
        [Supervised]
    );
    assert_eq!(
        support_for(EngineKind::ACP, true, &["default", "acceptEdits"]).offered,
        [Supervised, AcceptEdits]
    );
}

#[test]
fn new_threads_default_to_accept_edits_where_offered() {
    assert_eq!(
        support_for(EngineKind::Claude, false, &[]).default,
        MistyMode::AcceptEdits
    );
    assert_eq!(
        support_for(EngineKind::GROK, true, &[]).default,
        MistyMode::Supervised
    );
    assert_eq!(
        support_for(EngineKind::ACP, true, &[]).default,
        MistyMode::Supervised
    );
}

#[test]
fn an_unoffered_stored_mode_falls_back_to_supervised() {
    let grok = support_for(EngineKind::GROK, false, &[]);
    assert_eq!(
        grok.resolve(Some(MistyMode::AcceptEdits)),
        MistyMode::Supervised
    );
    assert_eq!(
        grok.resolve(Some(MistyMode::FullAccess)),
        MistyMode::Supervised
    );
    assert_eq!(grok.resolve(Some(MistyMode::Plan)), MistyMode::Plan);
    assert_eq!(grok.resolve(None), MistyMode::Supervised);
    let claude = support_for(EngineKind::Claude, false, &[]);
    assert_eq!(claude.resolve(None), MistyMode::AcceptEdits);
}

#[test]
fn native_controls_per_engine() {
    let claude = support_for(EngineKind::Claude, true, &[]);
    assert_eq!(
        native(
            EngineKind::Claude,
            MistyMode::AcceptEdits,
            &claude,
            &[],
            &[]
        ),
        Some(NativeMode::Claude {
            permission_mode: "acceptEdits".into(),
            skip_permissions: false
        })
    );
    assert_eq!(
        native(EngineKind::Claude, MistyMode::FullAccess, &claude, &[], &[]),
        Some(NativeMode::Claude {
            permission_mode: "bypassPermissions".into(),
            skip_permissions: true
        })
    );
    let reported = vec!["default".to_string(), "plan".to_string()];
    assert_eq!(
        native(
            EngineKind::Claude,
            MistyMode::Supervised,
            &claude,
            &[],
            &reported
        ),
        Some(NativeMode::Claude {
            permission_mode: "default".into(),
            skip_permissions: false
        })
    );
    let codex = support_for(EngineKind::Codex, true, &[]);
    assert_eq!(
        native(EngineKind::Codex, MistyMode::AcceptEdits, &codex, &[], &[]),
        Some(NativeMode::Codex {
            approval_policy: "untrusted".into(),
            sandbox: "workspace-write".into(),
            plan: false
        })
    );
    assert_eq!(
        native(EngineKind::Codex, MistyMode::Supervised, &codex, &[], &[]),
        Some(NativeMode::Codex {
            approval_policy: "untrusted".into(),
            sandbox: "read-only".into(),
            plan: false
        })
    );
    assert_eq!(
        native(EngineKind::Codex, MistyMode::FullAccess, &codex, &[], &[]),
        Some(NativeMode::Codex {
            approval_policy: "never".into(),
            sandbox: "workspace-write".into(),
            plan: false
        })
    );
    assert_eq!(
        native(EngineKind::Codex, MistyMode::Plan, &codex, &[], &[]),
        Some(NativeMode::Codex {
            approval_policy: "untrusted".into(),
            sandbox: "workspace-write".into(),
            plan: true
        })
    );
    let grok = support_for(EngineKind::GROK, true, &[]);
    assert_eq!(
        native(EngineKind::GROK, MistyMode::AcceptEdits, &grok, &[], &[]),
        None
    );
    assert_eq!(
        native(EngineKind::GROK, MistyMode::FullAccess, &grok, &[], &[]),
        Some(NativeMode::Grok {
            always_approve: true,
            plan: false
        })
    );
    let agy = support_for(EngineKind::AGY, true, &[]);
    assert_eq!(
        native(EngineKind::AGY, MistyMode::FullAccess, &agy, &[], &[]),
        Some(NativeMode::Agy {
            mode_id: "auto".into(),
            sandbox: true
        })
    );
    let modes = vec!["acceptEdits".to_string()];
    let acp = support(
        EngineKind::ACP,
        &Capabilities::for_engine(EngineKind::ACP),
        true,
        &modes,
    );
    assert_eq!(
        native(EngineKind::ACP, MistyMode::AcceptEdits, &acp, &modes, &[]),
        Some(NativeMode::Acp {
            mode_id: Some("acceptEdits".into())
        })
    );
    assert_eq!(
        native(EngineKind::ACP, MistyMode::FullAccess, &acp, &modes, &[]),
        None
    );
}

#[test]
fn saved_modes_migrate_per_engine() {
    use MistyMode::*;
    assert_eq!(
        migrate_saved(EngineKind::Claude, None, Some("auto")),
        Some(Auto)
    );
    assert_eq!(
        migrate_saved(EngineKind::AGY, None, Some("auto")),
        Some(Auto)
    );
    assert_eq!(
        migrate_saved(EngineKind::AGY, Some("auto"), None),
        Some(Auto)
    );
    assert_eq!(
        migrate_saved(EngineKind::Claude, Some("auto"), None),
        Some(Auto)
    );
    assert_eq!(
        migrate_saved(EngineKind::Codex, Some("auto"), None),
        Some(Auto)
    );
    assert_eq!(
        migrate_saved(EngineKind::GROK, Some("auto"), None),
        Some(Auto)
    );
    assert_eq!(
        migrate_saved(EngineKind::Codex, Some("default"), None),
        Some(AcceptEdits)
    );
    assert_eq!(
        migrate_saved(EngineKind::Codex, Some("read-only"), None),
        Some(Supervised)
    );
    assert_eq!(
        migrate_saved(EngineKind::Claude, Some("default"), None),
        Some(Supervised)
    );
    assert_eq!(
        migrate_saved(EngineKind::GROK, Some("default"), None),
        Some(Supervised)
    );
    assert_eq!(
        migrate_saved(EngineKind::GROK, Some("always-approve"), None),
        Some(FullAccess)
    );
    assert_eq!(
        migrate_saved(EngineKind::Claude, None, Some("bypass")),
        Some(FullAccess)
    );
    assert_eq!(
        migrate_saved(EngineKind::Claude, None, Some("ask")),
        Some(Supervised)
    );
    assert_eq!(
        migrate_saved(EngineKind::Codex, Some("plan"), None),
        Some(Plan)
    );
    assert_eq!(
        migrate_saved(EngineKind::Codex, Some("full-access"), Some("ask")),
        Some(FullAccess)
    );
    assert_eq!(
        migrate_saved(EngineKind::Codex, Some(" "), Some("ask")),
        Some(Supervised)
    );
    assert_eq!(
        migrate_saved(EngineKind::Codex, Some("weird"), Some("plan")),
        Some(Plan)
    );
    assert_eq!(migrate_saved(EngineKind::Codex, None, None), None);
}

#[test]
fn modes_serialize_by_id() {
    assert_eq!(
        serde_json::to_value(MistyMode::FullAccess).unwrap(),
        serde_json::json!("full-access")
    );
    assert_eq!(
        serde_json::to_value(NativeMode::Codex {
            approval_policy: "untrusted".into(),
            sandbox: "read-only".into(),
            plan: false
        })
        .unwrap(),
        serde_json::json!({ "engine": "codex", "approvalPolicy": "untrusted", "sandbox": "read-only", "plan": false })
    );
}

#[test]
fn fx_and_kiro_are_told_to_ask_unless_given_full_access() {
    let sent = |engine: EngineKind, mode, ids: &[&str]| {
        let ids: Vec<String> = ids.iter().map(|id| (*id).to_owned()).collect();
        let support = support(engine, &Capabilities::for_engine(engine), true, &ids);
        native(engine, mode, &support, &ids, &[]).unwrap()
    };
    let acp = |id: &str| NativeMode::Acp {
        mode_id: Some(id.into()),
    };
    let fx = ["ask", "auto", "full-access"];
    for mode in [MistyMode::Supervised, MistyMode::AcceptEdits] {
        assert_eq!(sent(EngineKind::FX, mode, &fx), acp("ask"));
        assert_eq!(
            sent(EngineKind::KIRO, mode, &[]),
            NativeMode::Kiro { autopilot: false }
        );
    }
    assert_eq!(sent(EngineKind::FX, MistyMode::Auto, &fx), acp("auto"));
    assert_eq!(
        sent(EngineKind::FX, MistyMode::Auto, &["ask", "code"]),
        acp("code")
    );
    assert_eq!(
        sent(EngineKind::FX, MistyMode::FullAccess, &fx),
        acp("full-access")
    );
    assert_eq!(
        sent(EngineKind::KIRO, MistyMode::FullAccess, &[]),
        NativeMode::Kiro { autopilot: true }
    );
}
