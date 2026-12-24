use serde_json::json;

use super::*;

const CHANGES: &[&str] = &[
    "files.create_folder",
    "files.rename",
    "files.move",
    "files.copy",
    "files.trash",
    "files.tag",
    "files.zip",
    "files.extract",
];

const READS: &[&str] = &[
    "files.list",
    "files.places",
    "files.search",
    "files.info",
    "files.read",
    "files.reveal",
];

fn every_mode() -> Vec<RunFacts> {
    let facts = |accepts_edits: bool, bypass: bool, planning: bool| RunFacts {
        accepts_edits,
        bypass,
        planning,
        person_prompt: "tidy my downloads".into(),
        ..RunFacts::default()
    };
    vec![
        facts(false, false, false),
        facts(true, false, false),
        facts(true, true, false),
        facts(true, true, true),
        facts(false, false, true),
    ]
}

fn refused(decision: &Decision, wanted: &str) -> bool {
    matches!(decision, Decision::Refuse { code, .. } if *code == wanted)
}

#[test]
fn permanent_file_delete_is_always_refused_in_every_mode() {
    let taint = Taint::default();
    for facts in every_mode() {
        let decision = decide(&facts, &taint, "files.delete", &json!({ "paths": ["/x"] }));
        assert!(refused(&decision, "delete_off"), "{facts:?}");
    }
}

#[test]
fn any_other_delete_like_tool_is_refused_in_every_mode() {
    let taint = Taint::default();
    for facts in every_mode() {
        for name in [
            "files.remove",
            "files.purge",
            "disk.rm",
            "folder_unlink",
            "notes.erase_all",
        ] {
            assert!(
                refused(&decide(&facts, &taint, name, &json!({})), "delete_off"),
                "{name}"
            );
        }
    }
    assert!(!deletes("item.delete"));
    assert!(!deletes("browser.fill_form"));
    assert!(!deletes("app.notes.delete_note"));
    assert!(deletes("files.delete"));
}

#[test]
fn plan_mode_refuses_every_change_and_reads_run() {
    let taint = Taint::default();
    let planning = RunFacts {
        planning: true,
        accepts_edits: true,
        bypass: true,
        ..RunFacts::default()
    };
    for name in CHANGES {
        assert!(
            refused(&decide(&planning, &taint, name, &json!({})), "plan_mode"),
            "{name}"
        );
    }
    for name in READS {
        assert_eq!(
            decide(&planning, &taint, name, &json!({})),
            Decision::Run,
            "{name}"
        );
    }
}

#[test]
fn changes_ask_unless_the_engine_asks_nothing() {
    let taint = Taint::default();
    let asking = RunFacts::default();
    let edits = RunFacts {
        accepts_edits: true,
        ..RunFacts::default()
    };
    let no_asking = RunFacts {
        accepts_edits: true,
        bypass: true,
        ..RunFacts::default()
    };
    for name in CHANGES {
        assert!(
            matches!(
                decide(&asking, &taint, name, &json!({})),
                Decision::Ask { .. }
            ),
            "{name}"
        );
        assert!(
            matches!(
                decide(&edits, &taint, name, &json!({})),
                Decision::Ask { .. }
            ),
            "{name}"
        );
        assert_eq!(
            decide(&no_asking, &taint, name, &json!({})),
            Decision::Run,
            "{name}"
        );
    }
    for name in READS {
        assert_eq!(
            decide(&asking, &taint, name, &json!({})),
            Decision::Run,
            "{name}"
        );
    }
}

#[test]
fn files_trash_never_deletes_outright() {
    let tool = include_str!("../../files/agent_tools_changes.rs");
    let moves = include_str!("../../files/agent_trash.rs");
    assert!(tool.contains("move_to_trash_for_agent("));
    let direct = ["trash", "::delete("].concat();
    for source in [tool, moves] {
        assert!(!source.contains(direct.as_str()));
    }
}

#[test]
fn request_flags_never_enable_permanent_delete() {
    let facts = RunFacts::of_request(
        "r",
        &json!({ "agent_delete": true, "permission_mode": "bypass" }),
    );
    assert!(refused(
        &decide(
            &facts,
            &Taint::default(),
            "files.delete",
            &json!({ "paths": ["/x"] })
        ),
        "delete_off"
    ));
}

#[test]
fn an_approval_names_the_other_computer() {
    let said = |input: serde_json::Value| other_computers(&input);
    assert_eq!(said(json!({ "paths": ["/x"] })), "");
    assert_eq!(
        said(json!({ "computer": "Studio Mac" })),
        "This is on Studio Mac, not on this computer."
    );
    assert_eq!(
        said(json!({ "to_computer": "Studio Mac" })),
        "This goes from this computer to Studio Mac."
    );
    assert_eq!(
        said(json!({ "computer": "Studio Mac", "to_computer": "this" })),
        "This goes from Studio Mac to this computer."
    );
}
