use super::*;
use serde_json::json;

const ENGINE: &[EngineMode] = &[
    mode("default", "Default", ModeKind::Asks, "manual"),
    mode("accept", "Accept edits", ModeKind::Edits, "auto"),
    mode("plan", "Plan", ModeKind::Plans, "plan"),
    mode("yolo", "YOLO", ModeKind::NoAsking, "bypass"),
];

#[test]
fn a_named_mode_is_found_by_its_id_and_an_unknown_one_refused() {
    assert_eq!(chosen(ENGINE, "accept", None).unwrap().launch, "auto");
    assert_eq!(
        chosen(ENGINE, " plan ", None).unwrap().kind,
        ModeKind::Plans
    );
    assert!(chosen(ENGINE, "bypass", None).is_err());
    assert!(chosen(ENGINE, "auto", Some(ModeKind::Edits)).is_err());
}

#[test]
fn an_old_choice_takes_the_closest_mode_that_asks_no_less() {
    let only_asks = &ENGINE[..1];
    assert_eq!(
        chosen(ENGINE, "", ModeKind::of_legacy("auto")).unwrap().id,
        "accept"
    );
    assert_eq!(
        chosen(ENGINE, "", ModeKind::of_legacy("bypass"))
            .unwrap()
            .id,
        "yolo"
    );
    assert_eq!(chosen(ENGINE, "", None).unwrap().id, "accept");
    assert_eq!(chosen(&ENGINE[..3], "", None).unwrap().id, "accept");
    assert_eq!(chosen(only_asks, "", None).unwrap().id, "default");
    assert_eq!(
        chosen(only_asks, "", ModeKind::of_legacy("bypass"))
            .unwrap()
            .id,
        "default"
    );
    assert_eq!(
        chosen(only_asks, "", ModeKind::of_legacy("plan"))
            .unwrap()
            .id,
        "default"
    );
    let no_asks = &ENGINE[1..3];
    assert_eq!(
        chosen(no_asks, "", ModeKind::of_legacy("ask")).unwrap().id,
        "accept"
    );
    assert!(chosen(&[], "", None).is_err());
}

#[test]
fn a_no_asking_mode_is_offered_only_with_the_folder_sandbox() {
    assert_eq!(offered_from(ENGINE, true).len(), 4);
    assert!(offered_from(ENGINE, false)
        .iter()
        .all(|mode| mode.kind != ModeKind::NoAsking));
    assert_eq!(launch_levels(ENGINE, false), ["manual", "auto", "plan"]);
}

#[test]
fn a_mode_reaches_the_app_as_id_label_and_kind() {
    assert_eq!(
        serde_json::to_value(ENGINE[3]).unwrap(),
        json!({ "id": "yolo", "label": "YOLO", "kind": "no_asking" })
    );
    assert_eq!(offered_by_id(""), MISTY_MODES);
    assert!(offered_by_id("nope").is_empty());
}

#[test]
fn reads_each_cli_help_list_of_modes() {
    let claude = r#"
  --permission-mode <mode>              Permission mode to use for the session
                                        (choices: "acceptEdits", "auto",
                                        "bypassPermissions", "manual",
                                        "dontAsk", "plan")
  --plugin-dir <path>                   Load plugins
"#;
    assert_eq!(
        parse_help_choices(claude, "--permission-mode").unwrap(),
        [
            "acceptEdits",
            "auto",
            "bypassPermissions",
            "manual",
            "dontAsk",
            "plan"
        ]
    );
    let wrapped = "  --permission-mode <mode>   Set the permission mode (choices:\n         \
        default, accept_edits,\n         bypass_permissions, dont_ask, auto)\n  \
        --dangerously-skip-permissions   Bypass\n";
    assert_eq!(
        parse_help_choices(wrapped, "--permission-mode").unwrap(),
        [
            "default",
            "accept_edits",
            "bypass_permissions",
            "dont_ask",
            "auto"
        ]
    );
    assert_eq!(
        parse_help_choices("  --model <m>  A model", "--permission-mode"),
        None
    );
}

#[test]
fn mistys_own_mode_ids_read_as_their_kinds() {
    assert_eq!(ModeKind::of_legacy("supervised"), Some(ModeKind::Asks));
    assert_eq!(ModeKind::of_legacy("accept-edits"), Some(ModeKind::Edits));
    assert_eq!(ModeKind::of_legacy("plan"), Some(ModeKind::Plans));
    assert_eq!(ModeKind::of_legacy("full-access"), Some(ModeKind::NoAsking));
    assert_eq!(
        chosen(ENGINE, "", ModeKind::of_legacy("accept-edits"))
            .unwrap()
            .id,
        "accept"
    );
}

#[test]
fn only_modes_the_engine_layer_can_enforce_are_offered() {
    const AGY: &[EngineMode] = &[
        mode("default", "Default", ModeKind::Asks, "manual"),
        mode("accept-edits", "Accept edits", ModeKind::Edits, "auto"),
        mode("plan", "Plan", ModeKind::Plans, "plan"),
        mode("auto", "Auto", ModeKind::NoAsking, "bypass"),
    ];
    let ids = |modes: Vec<EngineMode>| modes.iter().map(|mode| mode.id).collect::<Vec<_>>();
    assert_eq!(
        ids(enforced("agy", AGY, true)),
        ["default", "accept-edits", "auto"]
    );
    assert_eq!(
        ids(enforced("agy", AGY, false)),
        ["default", "accept-edits"]
    );
    const GROK: &[EngineMode] = &[
        mode("default", "Default", ModeKind::Asks, "manual"),
        mode("accept", "Accept edits", ModeKind::Edits, "auto"),
        mode("plan", "Plan", ModeKind::Plans, "plan"),
    ];
    assert_eq!(ids(enforced("grok", GROK, false)), ["default", "plan"]);
    assert_eq!(ids(enforced("someone-else", GROK, false)).len(), 3);
    let agy = crate::starts::engine_by_id("agy").unwrap();
    assert!(!offered(agy.as_ref())
        .iter()
        .any(|mode| mode.kind == ModeKind::Plans));
    let grok = crate::starts::engine_by_id("grok").unwrap();
    let asking = offered(grok.as_ref())
        .iter()
        .filter(|mode| mode.kind == ModeKind::Asks)
        .count();
    assert_eq!(asking, 1);
}
