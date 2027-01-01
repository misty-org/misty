use serde_json::json;

use super::*;

fn store_with(rows: &[(&str, Value)]) -> (tempfile::TempDir, Store) {
    let directory = tempfile::tempdir().unwrap();
    let store = Store::at(directory.path().join("misty.db"));
    let connection = store.connect().unwrap();
    for (account, document) in rows {
        connection
            .execute(
                "INSERT INTO agent_chats (account, kind, id, document, updated_at) VALUES (?1, 'agent', ?2, ?3, 0)",
                rusqlite::params![account, document["id"].as_str().unwrap(), document.to_string()],
            )
            .unwrap();
    }
    (directory, store)
}

fn grant(id: &str, agent: &str, action: &str, origin: &str) -> Value {
    json!({ "id": id, "agent_id": agent, "action": action, "scope_kind": "origin", "scope_id": origin })
}

fn rejected_code(outcome: Option<LocalToolOutcome>) -> (String, String) {
    match outcome {
        Some(LocalToolOutcome::Rejected { code, message }) => (code, message),
        _ => panic!("expected a refusal"),
    }
}

#[test]
fn an_answer_becomes_a_refusal_unless_allowed() {
    assert!(refusal_of(confirm::Answer::Allowed, "Send email").is_none());
    let (code, message) = rejected_code(refusal_of(confirm::Answer::Refused, "Send email"));
    assert_eq!(code, "approval_declined");
    assert!(message.contains("“Send email”") && message.contains("Do not retry"));
    let (code, message) = rejected_code(refusal_of(confirm::Answer::Unanswered, "Send email"));
    assert_eq!(code, "approval_expired");
    assert!(message.contains("counts as declined"));
}

#[test]
fn misty_s_own_runs_use_the_built_in_agent_s_grants() {
    let (_directory, store) = store_with(&[
        (
            "a",
            json!({ "id": "personal_misty", "system_managed": true }),
        ),
        (
            "a",
            grant(
                "sitegrant_m",
                "personal_misty",
                "browser.send",
                "https://mail.example",
            ),
        ),
        (
            "a",
            grant(
                "sitegrant_s",
                "scout",
                "browser.delete",
                "https://files.example",
            ),
        ),
        (
            "a",
            grant(
                "sitegrant_p",
                "scout",
                "browser.publish",
                "https://blog.example",
            ),
        ),
    ]);
    let facts = |agent: &str| RunFacts {
        account: "a".into(),
        agent_id: agent.into(),
        ..RunFacts::default()
    };
    for own in ["", "misty-unified"] {
        let grants = site_grants(&store, &facts(own));
        assert_eq!(grants.len(), 1);
        assert_eq!(
            (grants[0].kind.as_str(), grants[0].origin.as_str()),
            ("send", "https://mail.example")
        );
    }
    let mut kinds: Vec<String> = site_grants(&store, &facts("scout"))
        .into_iter()
        .map(|grant| grant.kind)
        .collect();
    kinds.sort();
    assert_eq!(kinds, ["delete", "publish"]);
}

#[test]
fn without_a_built_in_agent_misty_s_runs_have_no_grants() {
    let (_directory, store) = store_with(&[(
        "a",
        grant(
            "sitegrant_m",
            "personal_misty",
            "browser.send",
            "https://mail.example",
        ),
    )]);
    let facts = RunFacts {
        account: "a".into(),
        ..RunFacts::default()
    };
    assert!(site_grants(&store, &facts).is_empty());
}

#[test]
fn a_no_asking_call_carries_its_agent_s_grants_and_an_asking_or_accept_edits_one_none() {
    let (_directory, store) = store_with(&[(
        "a",
        grant(
            "sitegrant_1",
            "scout",
            "browser.send",
            "https://mail.example",
        ),
    )]);
    let facts = RunFacts {
        run_id: "r".into(),
        account: "a".into(),
        agent_id: "scout".into(),
        accepts_edits: true,
        bypass: true,
        ..RunFacts::default()
    };
    begin_active("gate-test-auto", &facts, "browser.steps");
    begin_active(
        "gate-test-ask",
        &RunFacts {
            accepts_edits: false,
            bypass: false,
            ..facts.clone()
        },
        "browser.steps",
    );
    begin_active(
        "gate-test-edits",
        &RunFacts {
            bypass: false,
            ..facts.clone()
        },
        "browser.steps",
    );
    let edits = page_policy(&store, Some("gate-test-edits"))
        .grant_set
        .unwrap();
    assert_eq!(edits.mode, "ask");
    assert!(edits.grants.is_empty());
    end_active("gate-test-edits");
    let auto = page_policy(&store, Some("gate-test-auto"))
        .grant_set
        .unwrap();
    assert_eq!(auto.mode, "auto");
    assert_eq!(auto.grants.len(), 1);
    let ask = page_policy(&store, Some("gate-test-ask"))
        .grant_set
        .unwrap();
    assert_eq!(ask.mode, "ask");
    assert!(ask.grants.is_empty());
    assert_eq!(active_call("gate-test-ask").unwrap().tool, "browser.steps");
    end_active("gate-test-auto");
    end_active("gate-test-ask");
    assert!(active_call("gate-test-auto").is_none());
}

#[test]
fn chosen_confirm_kinds_are_read_with_the_rest_of_the_settings() {
    let (_directory, store) = store_with(&[]);
    store
        .connect()
        .unwrap()
        .execute(
            "INSERT INTO settings_state(scope,revision,document) VALUES('device:agent-settings',1,?1)",
            [json!({ "settings": { "agent_confirm_kinds": ["send", 4, "delete"] } }).to_string()],
        )
        .unwrap();
    let read = agent_settings(&store);
    assert_eq!(read.confirm_kinds.unwrap(), ["send", "delete"]);
    let policy = page_policy(&store, None);
    assert_eq!(policy.confirm_kinds.unwrap(), ["send", "delete"]);
}

#[test]
fn a_click_asks_about_every_act_unless_the_run_goes_without_asking() {
    let (_directory, store) = store_with(&[]);
    let asks_rest = |tool: &str, bypass: bool| {
        let id = format!("{tool}-{bypass}");
        let facts = RunFacts {
            run_id: "r".into(),
            account: "a".into(),
            bypass,
            ..RunFacts::default()
        };
        begin_active(&id, &facts, tool);
        let asks = page_policy(&store, Some(&id)).ask_rest;
        end_active(&id);
        asks
    };
    assert!(asks_rest(PAGE_CLICK, false));
    assert!(!asks_rest(PAGE_CLICK, true));
    assert!(!asks_rest("browser.steps", false));
}

#[tokio::test]
async fn a_run_s_family_follows_its_parents_a_few_steps_up() {
    let parents = std::sync::Mutex::new(std::collections::HashMap::from([
        ("p1".to_owned(), "p2".to_owned()),
        ("p2".to_owned(), "p3".to_owned()),
    ]));
    let asked = std::sync::Mutex::new(Vec::new());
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
    assert_eq!(family_with(&child, lookup).await, ["child", "p1", "p2"]);
    assert_eq!(*asked.lock().unwrap(), ["p1", "p2"]);
    let alone = RunFacts {
        run_id: "alone".into(),
        ..RunFacts::default()
    };
    let looked = std::sync::Mutex::new(false);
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
