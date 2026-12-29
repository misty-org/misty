use super::*;

const FOLDER: &str = "/Users/ana/app";

fn step(name: &str, input: Value) -> Option<Step> {
    step_of(name, &input, FOLDER, "")
}

fn action_of_step(name: &str, input: Value) -> String {
    step(name, input).map_or_else(String::new, |step| step.action)
}

#[test]
fn the_person_s_files_are_checked_by_what_is_done_to_them() {
    let one = json!({ "path": "/Users/ana/a.txt", "content": "Hi" });
    for (name, wanted) in [
        ("files.places", "files.places"),
        ("files.list", "files.list"),
        ("files.grep", "files.read"),
        ("files.history", "files.read"),
        ("files.write", "files.write"),
        ("files.create_folder", "files.write"),
        ("files.restore", "files.write"),
        ("files.zip", "files.write"),
        ("files.rename", "files.move"),
        ("files.trash", "files.trash"),
    ] {
        let found = step(name, one.clone()).unwrap();
        assert_eq!(found.action, wanted, "{name}");
        assert_eq!(found.page, Page::MyWork, "{name}");
    }
    for (name, input, wanted) in [
        (
            "files.move",
            json!({ "from": "/a", "to": "/Users/ana/Old/a" }),
            json!({ "from": "/a", "to": "/Users/ana/Old/a" }),
        ),
        (
            "files.copy",
            json!({ "paths": ["/a", "/b"], "to": "/Users/ana/Old" }),
            json!({ "from": "/a, /b", "to": "/Users/ana/Old" }),
        ),
        (
            "files.edit",
            json!({ "path": "/a", "oldText": "one", "newText": "two" }),
            json!({ "path": "/a", "content": "two" }),
        ),
    ] {
        assert_eq!(step(name, input).unwrap().arguments, wanted, "{name}");
    }
    let long = step(
        "files.write",
        json!({ "path": "/a", "content": "x".repeat(9_000), "encoding": "utf8" }),
    )
    .unwrap();
    assert!(long.arguments["content"].as_str().unwrap().len() < 9_000);
    assert!(long.arguments.get("encoding").is_none());
}

#[test]
fn projects_and_the_look_of_misty_are_checked_and_the_app_s_own_ways_are_not() {
    let push = step(
        "app.misty.forge",
        json!({ "action": "branch_push", "branch": "next" }),
    )
    .unwrap();
    assert_eq!(push.action, "forge.branch_push");
    assert_eq!(
        push.arguments,
        json!({ "projectId": FOLDER, "branch": "next" })
    );
    assert_eq!(
        action_of_step(
            "app.misty.forge",
            json!({ "action": "pr_create", "title": "Fix" })
        ),
        "forge.pr_create_draft"
    );
    let look = step(
        "app.misty.theme",
        json!({ "action": "set", "theme": "dark" }),
    )
    .unwrap();
    assert_eq!(look.page, Page::Settings);
    for (name, input) in [
        (
            "app.misty.app",
            json!({ "action": "navigate", "page": "work" }),
        ),
        ("app.misty.preview", json!({ "action": "list" })),
        ("app.misty.device", json!({ "action": "boot", "udid": "x" })),
        ("app.misty.help", json!({})),
        ("agent.wait", json!({})),
        ("browser.navigate", json!({ "url": "https://example.com" })),
        ("computer.left_click", json!({ "x": 1 })),
    ] {
        assert!(step(name, input).is_none(), "{name}");
    }
}

#[test]
fn every_way_to_start_an_agent_is_one_action() {
    let batch = json!({ "tasks": [
        { "goal": "Compare the plans\nin detail", "context": "Two of them", "engine": "codex" },
        { "goal": "Check" },
    ] });
    let found = step("agent.delegate", batch).unwrap();
    assert_eq!(found.action, "agents.start");
    assert_eq!(found.page, Page::MyWork);
    assert_eq!(
        found.arguments["tasks"][0],
        json!({
            "agent": "codex",
            "title": "Compare the plans",
            "task": "Compare the plans\nin detail\n\nTwo of them",
        })
    );
    assert_eq!(found.arguments["tasks"][1]["title"], "Check");

    let worker = json!({ "action": "worker-start", "spec": "Build it", "taskTitle": "Build" });
    let asked = step_of(
        "agent.orchestration",
        &worker,
        FOLDER,
        "In a separate checkout?",
    )
    .unwrap();
    assert_eq!(asked.action, "agents.start");
    assert_eq!(
        asked.arguments["tasks"][0]["title"],
        "In a separate checkout?"
    );
    assert_eq!(asked.arguments["tasks"][0]["task"], "Build it");
    assert!(step("agent.orchestration", json!({ "action": "inbox" })).is_none());
    assert!(step(
        "agent.orchestration",
        json!({ "action": "send", "body": "Hi" })
    )
    .is_none());
}

#[test]
fn a_question_never_carries_a_secret() {
    let write = json!({ "path": "/Users/ana/.env", "content": "api_key=abc123" });
    let found = step("files.write", write).unwrap();
    assert_eq!(found.arguments["content"], "***");
    let start = json!({ "tasks": [{ "goal": "Deploy with api_key=abc123" }] });
    let found = step("agent.delegate", start).unwrap();
    assert_eq!(found.arguments["tasks"][0]["title"], "Deploy with ***");
    assert_eq!(found.arguments["tasks"][0]["task"], "Deploy with ***");
}

#[test]
fn an_answer_that_never_came_is_not_a_yes() {
    let answer = |allowed: bool, approved: bool| AgentAnswer {
        allowed,
        approved,
        result: json!({ "content": [{ "type": "text", "text": "Ana's agents may not push." }] }),
        reads: AgentReads {
            private: true,
            ..AgentReads::default()
        },
    };
    assert!(matches!(
        answered(Ok(answer(true, true)), true),
        Checked::Allowed { approved: true, reads } if reads.private
    ));
    let refused = |checked: Checked| match checked {
        Checked::Refused(LocalToolOutcome::Rejected { code, message }, _) => (code, message),
        _ => panic!("expected a refusal"),
    };
    assert_eq!(
        refused(answered(Ok(answer(false, false)), true)),
        ("not_allowed".into(), "Ana's agents may not push.".into())
    );
    assert_eq!(
        refused(answered(Err(Missed::Unanswered("Gone.".into())), true)).0,
        "not_checked"
    );
    // When signed in, an unreachable or outdated background program fails closed so
    // permissions documents cannot be bypassed in Bypass/Edits mode.
    assert_eq!(
        refused(answered(Err(Missed::NotReady("Old host.".into())), true)),
        ("not_checked".into(), NOT_CHECKED.to_owned())
    );
    // When nobody is signed in, no permissions document applies, so the app decides locally.
    assert!(matches!(
        answered(Err(Missed::NotReady("Signed out.".into())), false),
        Checked::Here
    ));
}

#[tokio::test]
async fn signed_in_page_checks_fail_closed_when_host_is_unavailable() {
    let write_step = step(
        "files.write",
        json!({ "path": "/Users/ana/a.txt", "content": "hi" }),
    );
    let signed_in = RunFacts {
        run_id: "unregistered-run-for-page-check-test".into(),
        account: "ana".into(),
        accepts_edits: true,
        bypass: true,
        ..RunFacts::default()
    };
    // No page applies -> local decision even when signed in.
    assert!(matches!(
        check(&signed_in, "c1", None, Vec::new()).await,
        Checked::Here
    ));
    // A page applies (`my_work`) and the run belongs to a signed-in account -> fails closed.
    match check(&signed_in, "c2", write_step.as_ref(), Vec::new()).await {
        Checked::Refused(LocalToolOutcome::Rejected { code, message }, _) => {
            assert_eq!(code, "not_checked");
            assert_eq!(message, NOT_CHECKED);
        }
        _ => panic!("expected signed-in page check to fail closed when host is unavailable"),
    }
    // Genuinely signed out -> local decision.
    let signed_out = RunFacts {
        run_id: "unregistered-run-for-page-check-test".into(),
        account: String::new(),
        ..RunFacts::default()
    };
    if crate::host::signed_account().is_none() {
        assert!(matches!(
            check(&signed_out, "c3", write_step.as_ref(), Vec::new()).await,
            Checked::Here
        ));
    }
}
