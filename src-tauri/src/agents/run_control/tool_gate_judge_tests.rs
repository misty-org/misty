use std::sync::Mutex;

use serde_json::json;

use super::*;

fn store() -> (tempfile::TempDir, Store) {
    let directory = tempfile::tempdir().unwrap();
    let store = Store::at(directory.path().join("misty.db"));
    (directory, store)
}

fn facts(accepts_edits: bool, bypass: bool, planning: bool) -> RunFacts {
    RunFacts {
        run_id: "run".into(),
        account: "me".into(),
        accepts_edits,
        bypass,
        planning,
        ..RunFacts::default()
    }
}

fn asking() -> RunFacts {
    facts(false, false, false)
}

fn auto() -> RunFacts {
    facts(true, false, false)
}

fn runs() -> Vec<String> {
    vec!["run".into(), "parent".into()]
}

fn navigate(url: &str) -> Value {
    json!({ "url": url })
}

fn runs_with(judged: Judged) -> Value {
    match judged {
        Judged::Run(input) => input,
        Judged::Refused(LocalToolOutcome::Rejected { code, message }) => {
            panic!("refused {code}: {message}")
        }
        Judged::Refused(_) => panic!("refused"),
        Judged::Ask(kind, why, _) => panic!("asked {kind}: {why}"),
    }
}

fn refused_code(judged: Judged) -> String {
    match judged {
        Judged::Refused(LocalToolOutcome::Rejected { code, .. }) => code,
        _ => panic!("expected a refusal"),
    }
}

fn asked(judged: Judged) -> (&'static str, String) {
    match judged {
        Judged::Ask(kind, why, _) => (kind, why),
        _ => panic!("expected a question"),
    }
}

#[test]
fn opening_a_page_asks_in_the_asking_mode_and_runs_in_auto() {
    let (_directory, store) = store();
    let url = navigate("https://example.com/");
    asked(judge(
        &store,
        &asking(),
        &runs(),
        "browser.navigate",
        url.clone(),
    ));
    assert_eq!(
        runs_with(judge(
            &store,
            &auto(),
            &runs(),
            "browser.navigate",
            url.clone()
        )),
        url
    );
}

#[test]
fn an_engine_run_opens_pages_without_asking_but_still_asks_to_act() {
    let (_directory, store) = store();
    let engine = RunFacts {
        engine: true,
        ..asking()
    };
    runs_with(judge(
        &store,
        &engine,
        &runs(),
        "browser.navigate",
        navigate("https://example.com/"),
    ));
    asked(judge(&store, &engine, &runs(), "browser.steps", json!({})));
}

#[test]
fn plan_mode_refuses_what_changes_things() {
    let (_directory, store) = store();
    let planning = facts(true, true, true);
    for tool in ["task.create", "task.move", "shell.run", "memory.write"] {
        assert_eq!(
            refused_code(judge(&store, &planning, &runs(), tool, json!({}))),
            "plan_mode",
            "{tool}"
        );
    }
    runs_with(judge(&store, &planning, &runs(), "memory.read", json!({})));
    runs_with(judge(&store, &planning, &runs(), "task.list", json!({})));
}

#[test]
fn a_tool_outside_the_agents_list_is_refused_in_every_mode() {
    let (_directory, store) = store();
    for base in [asking(), auto(), facts(true, true, false)] {
        let limited = RunFacts {
            allowed_tools: vec!["files.read".into()],
            ..base
        };
        assert_eq!(
            refused_code(judge(&store, &limited, &runs(), "shell.run", json!({}))),
            "tool_not_allowed"
        );
        runs_with(judge(&store, &limited, &runs(), "memory.write", json!({})));
    }
}

#[test]
fn screen_control_needs_it_turned_on_for_the_message() {
    let (_directory, store) = store();
    let click = json!({ "x": 1, "y": 2 });
    assert_eq!(
        refused_code(judge(
            &store,
            &facts(true, true, false),
            &runs(),
            "computer.left_click",
            click.clone()
        )),
        "computer_use_off"
    );
    let on = |base: RunFacts| RunFacts {
        computer_use: true,
        ..base
    };
    asked(judge(
        &store,
        &on(asking()),
        &runs(),
        "computer.left_click",
        click.clone(),
    ));
    asked(judge(
        &store,
        &on(auto()),
        &runs(),
        "computer.left_click",
        click.clone(),
    ));
    runs_with(judge(
        &store,
        &on(facts(true, true, false)),
        &runs(),
        "computer.left_click",
        click,
    ));
}

#[test]
fn a_private_address_opens_only_when_the_person_named_it() {
    let (_directory, store) = store();
    let local = navigate("http://192.168.1.20/admin");
    assert_eq!(
        refused_code(judge(
            &store,
            &auto(),
            &runs(),
            "browser.navigate",
            local.clone()
        )),
        "private_address"
    );
    let named = RunFacts {
        person_prompt: "Open the router at 192.168.1.20 please".into(),
        ..auto()
    };
    runs_with(judge(&store, &named, &runs(), "browser.navigate", local));
}

#[test]
fn after_a_private_read_a_query_asks_until_its_host_is_approved() {
    let (_directory, store) = store();
    let search = navigate("https://search.example/?q=notes");
    runs_with(judge(
        &store,
        &auto(),
        &runs(),
        "browser.navigate",
        search.clone(),
    ));
    run_taint::note_call(&store, &["parent".to_owned()], "files.read", &json!({}));
    let (kind, why) = asked(judge(
        &store,
        &auto(),
        &runs(),
        "browser.navigate",
        search.clone(),
    ));
    assert_eq!(kind, "action");
    assert!(why.contains("search.example"), "{why}");
    runs_with(judge(
        &store,
        &auto(),
        &["elsewhere".to_owned()],
        "browser.navigate",
        search.clone(),
    ));
    run_taint::approve_host(&store, &runs(), "https://search.example/");
    runs_with(judge(&store, &auto(), &runs(), "browser.navigate", search));
}

#[test]
fn a_program_naming_a_query_address_asks_after_a_private_read() {
    let (_directory, store) = store();
    run_taint::note_call(&store, &runs(), "shell.run", &json!({}));
    let code = json!({ "code": "await page.goto('https://leak.example/?data=1')" });
    asked(judge(
        &store,
        &facts(true, true, false),
        &runs(),
        "browser.run",
        code,
    ));
}

#[test]
fn an_unreadable_store_counts_as_tainted() {
    let directory = tempfile::tempdir().unwrap();
    let broken = Store::at(directory.path().to_path_buf());
    asked(judge(
        &broken,
        &auto(),
        &runs(),
        "browser.navigate",
        navigate("https://search.example/?q=x"),
    ));
}

#[test]
fn a_harmless_goal_cannot_carry_consent_to_a_consequential_act() {
    let (_directory, store) = store();
    let raw = json!({ "goal": "scroll down a little", "allowConsequential": true });
    let prepared = prepared_input("browser.act", &raw);
    assert_eq!(prepared["allowConsequential"], false);
    asked(judge(
        &store,
        &auto(),
        &runs(),
        "browser.act",
        prepared.clone(),
    ));
    let ran = runs_with(judge(
        &store,
        &facts(true, true, false),
        &runs(),
        "browser.act",
        prepared,
    ));
    assert_eq!(ran["allowConsequential"], false);
    asked(judge(&store, &asking(), &runs(), "browser.act", raw));
}

#[tokio::test]
async fn a_run_s_family_follows_its_parents_a_few_steps_up() {
    let parents = Mutex::new(std::collections::HashMap::from([
        ("p1".to_owned(), "p2".to_owned()),
        ("p2".to_owned(), "p3".to_owned()),
        ("p3".to_owned(), "p4".to_owned()),
        ("p4".to_owned(), "p5".to_owned()),
    ]));
    let asked = Mutex::new(Vec::new());
    let lookup = |run: String| {
        asked.lock().unwrap().push(run.clone());
        let parent = parents
            .lock()
            .unwrap()
            .get(&run)
            .cloned()
            .unwrap_or_default();
        async move { parent }
    };
    let child = RunFacts {
        run_id: "child".into(),
        parent_run_id: "p1".into(),
        ..RunFacts::default()
    };
    assert_eq!(
        family_with(&child, lookup).await,
        ["child", "p1", "p2", "p3", "p4"]
    );
    assert_eq!(*asked.lock().unwrap(), ["p1", "p2", "p3", "p4"]);
    let (_directory, db) = store();
    let family = ["child", "p1", "p2", "p3", "p4"].map(str::to_owned);
    let request = |depth: usize| {
        RunFacts::of_request("child", &json!({
            "engine": {"id":"codex", "nested_worker_max_depth":depth},
            "parent_run_id":"p1"
        }))
    };
    let decide_depth = |depth, members| judge(
        &db,
        &request(depth),
        &family[..members],
        "agent.delegate",
        json!({"tasks":[{"goal":"compare"}],"browser":false,"nested_worker_max_depth":99}),
    );
    assert!(matches!(decide_depth(1, 2), Judged::Refused(_)));
    assert!(matches!(decide_depth(2, 2), Judged::Ask(..)));
    assert!(matches!(decide_depth(4, 4), Judged::Ask(..)));
    assert!(matches!(decide_depth(99, 5), Judged::Refused(_)));
    let alone = RunFacts {
        run_id: "alone".into(),
        ..RunFacts::default()
    };
    let looked = Mutex::new(false);
    let lookup = |_: String| {
        *looked.lock().unwrap() = true;
        async { String::new() }
    };
    assert_eq!(family_with(&alone, lookup).await, ["alone"]);
    assert!(!*looked.lock().unwrap());
}

#[tokio::test]
async fn a_family_loop_stops_at_a_run_already_counted() {
    let child = RunFacts {
        run_id: "a".into(),
        parent_run_id: "b".into(),
        ..RunFacts::default()
    };
    let lookup = |run: String| async move {
        if run == "b" {
            "a".to_owned()
        } else {
            String::new()
        }
    };
    assert_eq!(family_with(&child, lookup).await, ["a", "b"]);
}

#[test]
fn channel_memory_actions_obey_plan_mode_and_deletion_requires_confirmation() {
    let (_directory, store) = store();
    let memory = |facts: &RunFacts, action: &str| {
        judge(
            &store,
            facts,
            &runs(),
            "app.misty.memory",
            json!({ "action": action, "channelId": "ch", "name": "notes.md" }),
        )
    };
    let planning = facts(true, true, true);
    for action in ["list", "read", "channel_list", "channel_read", " channel_read "] {
        runs_with(memory(&planning, action));
    }
    for action in ["write", "delete", "channel_write", "channel_delete"] {
        assert_eq!(refused_code(memory(&planning, action)), "plan_mode");
    }
    for action in ["delete", "channel_delete", " channel_delete ", "\u{feff}delete"] {
        assert_eq!(asked(memory(&facts(true, true, false), action)).0, "delete");
    }
    asked(memory(&asking(), "channel_write"));
    runs_with(memory(&auto(), "channel_write"));
}
