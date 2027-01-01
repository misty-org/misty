use serde_json::json;

use super::*;
use crate::engines::modes::ModeKind;

fn run(accepts_edits: bool) -> RunFacts {
    RunFacts {
        accepts_edits,
        person_prompt: "look something up".into(),
        ..RunFacts::default()
    }
}

fn no_asking() -> RunFacts {
    RunFacts {
        bypass: true,
        ..run(true)
    }
}

#[test]
fn the_mode_comes_from_the_saved_request_and_unknown_reads_as_accept_edits() {
    let auto = RunFacts::of_request("r", &json!({ "permission_mode": "auto", "prompt": "p" }));
    assert!(auto.accepts_edits && !auto.bypass);
    assert_eq!(auto.person_prompt, "p");
    let ask = RunFacts::of_request("r", &json!({ "permission_mode": "ask" }));
    assert!(!ask.accepts_edits && !ask.bypass);
    for unknown in [json!({}), json!({ "permission_mode": "AUTO" }), json!(null)] {
        let facts = RunFacts::of_request("r", &unknown);
        assert!(facts.accepts_edits && !facts.bypass, "{unknown}");
        assert_eq!(facts.mode_id, "auto", "{unknown}");
    }
    let engine = RunFacts::of_request("r", &json!({ "engine": { "id": "claude" } }));
    assert_eq!(engine.mode_id, "acceptEdits");
    assert!(engine.accepts_edits && !engine.bypass);
}

#[test]
fn the_mode_kind_reads_back_from_the_facts() {
    for (mode, kind) in [
        ("ask", ModeKind::Asks),
        ("auto", ModeKind::Edits),
        ("plan", ModeKind::Plans),
        ("bypass", ModeKind::NoAsking),
    ] {
        let facts = RunFacts::of_request(
            "r",
            &json!({ "engine": { "id": "claude" }, "permission_mode": mode,
                     "conversation_id": "c", "collaboration_mode": if mode == "plan" { "plan" } else { "act" } }),
        );
        let sandboxed =
            crate::engines::engine_by_id("claude").is_some_and(|claude| claude.folder_sandbox());
        let expected = if kind == ModeKind::NoAsking && !sandboxed {
            ModeKind::Edits
        } else {
            kind
        };
        assert_eq!(facts.mode_kind(), expected, "{mode}");
    }
    assert_eq!(RunFacts::default().mode_kind(), ModeKind::Asks);
    assert_eq!(no_asking().mode_kind(), ModeKind::NoAsking);
    assert_eq!(run(true).mode_kind(), ModeKind::Edits);
}

#[test]
fn plan_mode_is_the_turns_or_the_chats_as_the_prompt_reads_it() {
    assert!(
        RunFacts::of_request(
            "r",
            &json!({ "collaboration_mode": "plan", "conversation_id": "c" })
        )
        .planning
    );
    assert!(
        RunFacts::of_request(
            "r",
            &json!({ "collaboration": { "mode": "plan" }, "conversation_id": "c" })
        )
        .planning
    );
    assert!(!RunFacts::of_request("r", &json!({ "collaboration_mode": "act", "collaboration": { "mode": "plan" }, "conversation_id": "c" })).planning);
    assert!(!RunFacts::of_request("r", &json!({ "collaboration_mode": "plan" })).planning);
}

#[test]
fn the_engines_own_mode_decides_by_its_kind_and_a_page_cant_name_another() {
    let on = |engine: &str, mode: &str| {
        RunFacts::of_request(
            "r",
            &json!({ "engine": { "id": engine }, "engine_mode": mode, "permission_mode": "bypass" }),
        )
    };
    let manual = on("claude", "default");
    assert!(!manual.accepts_edits && !manual.bypass && !manual.planning);
    assert_eq!(manual.mode_id, "default");
    let edits = on("claude", "acceptEdits");
    assert!(edits.accepts_edits && !edits.bypass);
    assert!(on("claude", "plan").planning);
    assert!(on("codex", "plan").planning);
    let yolo = on("agy", "auto");
    assert_eq!(yolo.bypass, cfg!(target_os = "macos"));
    assert_eq!(yolo.accepts_edits, cfg!(target_os = "macos"));
    let unknown = on("codex", "yolo");
    assert!(!unknown.accepts_edits && !unknown.bypass && unknown.mode_id.is_empty());
}

#[test]
fn a_sub_agent_has_no_person_prompt() {
    let child = RunFacts::of_request(
        "r",
        &json!({ "permission_mode": "auto", "prompt": "open 192.168.1.1", "delegated_from": "x" }),
    );
    assert_eq!(child.person_prompt, "");
}

#[test]
fn plan_refuses_what_changes_something_including_opening_an_address() {
    let planning = RunFacts {
        planning: true,
        ..run(true)
    };
    for name in [
        "screen.open",
        "browser.navigate",
        "shell.run",
        "browser.request_user_action",
    ] {
        assert!(
            matches!(
                decide(&planning, name, &json!({ "url": "https://example.com" })),
                Decision::Refuse {
                    code: "plan_mode",
                    ..
                }
            ),
            "{name}"
        );
    }
    assert_eq!(
        decide(
            &planning,
            "web.fetch",
            &json!({ "url": "https://example.com" })
        ),
        Decision::Run
    );
}

#[test]
fn private_addresses_need_the_persons_own_words() {
    for url in [
        "http://192.168.1.1/admin",
        "http://localhost:3000",
        "http://[::1]/",
        "http://printer.local/",
    ] {
        assert!(
            matches!(
                decide(&run(true), "browser.navigate", &json!({ "url": url })),
                Decision::Refuse {
                    code: "private_address",
                    ..
                }
            ),
            "{url}"
        );
    }
    let named = RunFacts {
        person_prompt: "Open http://192.168.1.1 and read the status".into(),
        ..run(true)
    };
    assert_eq!(
        decide(
            &named,
            "browser.navigate",
            &json!({ "url": "http://192.168.1.1/admin" })
        ),
        Decision::Run
    );
    assert_eq!(
        decide(
            &run(true),
            "browser.navigate",
            &json!({ "url": "https://example.com" })
        ),
        Decision::Run
    );
}

fn planning() -> RunFacts {
    RunFacts {
        planning: true,
        ..run(true)
    }
}

fn in_app(facts: &RunFacts, domain: &str, input: Value) -> Decision {
    decide(facts, &format!("app.misty.{domain}"), &input)
}

fn refused_as(decision: &Decision, wanted: &str) -> bool {
    matches!(decision, Decision::Refuse { code, .. } if *code == wanted)
}

/// Whether it needs a yes was settled before a call gets here.
#[test]
fn what_may_be_asked_about_runs_in_every_mode() {
    for facts in [run(false), run(true), no_asking()] {
        for (domain, input) in [
            ("help", json!({})),
            ("worktree", json!({ "action": "list" })),
            ("worktree", json!({ "action": "remove", "path": "/tmp/x" })),
            ("app", json!({ "action": "navigate", "page": "build" })),
            ("device", json!({ "action": "boot", "udid": "x" })),
            (
                "forge",
                json!({ "action": "branch_push", "branch": "next" }),
            ),
            (
                "forge",
                json!({ "action": "issue_comment", "number": 4, "body": "Done" }),
            ),
        ] {
            assert_eq!(in_app(&facts, domain, input), Decision::Run, "{domain}");
        }
        for name in ["browser.navigate", "browser.run", "shell.run", "web.fetch"] {
            let input = json!({ "url": "https://example.com/a?b=c", "code": "1" });
            assert_eq!(decide(&facts, name, &input), Decision::Run, "{name}");
        }
    }
    let create = json!({ "action": "create", "branch": "next" });
    assert!(refused_as(
        &in_app(&planning(), "worktree", create),
        "plan_mode"
    ));
}

#[test]
fn a_harmless_goal_loses_the_flag_of_a_consequential_one() {
    let buy = json!({ "goal": "Buy the blue kettle", "allowConsequential": true });
    assert_eq!(prepared_input("browser.act", &buy), buy);
    let sum = json!({ "goal": "enter 55500 and click Calculate", "allowConsequential": true });
    assert_eq!(
        prepared_input("browser.act", &sum)["allowConsequential"],
        false
    );
}

#[test]
fn some_things_are_refused_in_every_mode() {
    let refused = |domain: &str, input: Value, code: &str| {
        let decision = in_app(&no_asking(), domain, input);
        assert!(refused_as(&decision, code), "{domain}: {decision:?}");
    };
    refused(
        "integrations",
        json!({ "action": "execute" }),
        "unknown_action",
    );
    refused("theme", json!({ "action": "delete" }), "unknown_action");
    for page in ["plugins", "activity", "shell"] {
        refused(
            "app",
            json!({ "action": "navigate", "page": page }),
            "not_allowed",
        );
    }
    refused(
        "app",
        json!({ "action": "settings_update", "key": "agents.turn_cost_cap", "value": 999 }),
        "not_allowed",
    );
}

#[test]
fn coordinator_read_write_and_worker_boundaries() {
    let choose = |facts: &RunFacts, action: &str| {
        decide(facts, "agent.orchestration", &json!({"action":action}))
    };
    let mut parent = no_asking();
    let follow_up = |facts: &RunFacts| {
        decide(
            facts,
            "agent.orchestration",
            &json!({"action":"send","followUp":true}),
        )
    };
    let checkout = |target: &str| {
        decide(
            &parent,
            "agent.orchestration",
            &json!({"action":"worker-start","worktree":target}),
        )
    };
    assert_eq!(checkout("new-child"), Decision::Run);
    assert_eq!(checkout("new-top-level"), Decision::Run);
    assert!(matches!(
        checkout("/tmp/untrusted"),
        Decision::Refuse { .. }
    ));
    assert_eq!(follow_up(&parent), Decision::Run);
    assert_eq!(choose(&parent, "reset"), Decision::Run);
    assert_eq!(choose(&parent, "worker-stop"), Decision::Run);
    assert!(matches!(
        choose(&parent, "made-up"),
        Decision::Refuse { .. }
    ));
    parent.planning = true;
    assert!(matches!(
        choose(&parent, "dispatch"),
        Decision::Refuse { .. }
    ));
    assert!(matches!(choose(&parent, "check"), Decision::Refuse { .. }));
    assert!(matches!(choose(&parent, "inbox"), Decision::Run));
    parent.planning = false;
    parent.parent_run_id = "parent".into();
    assert!(matches!(choose(&parent, "send"), Decision::Run));
    assert!(matches!(follow_up(&parent), Decision::Refuse { .. }));
    for action in [
        "run-list",
        "worker-start",
        "worker-stop",
        "gate-resolve",
        "reset",
    ] {
        assert!(matches!(choose(&parent, action), Decision::Refuse { .. }));
    }
}
