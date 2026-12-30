use std::path::PathBuf;

use serde_json::json;

use super::*;

#[test]
fn a_run_is_described_the_way_its_screen_knows_it() {
    let body = json!({
        "account": "ana",
        "conversation_id": "chat-1",
        "prompt": "\n  Fix the header, api_key=abc123\nand more",
        "parent_run_id": "invocation_parent",
        "engine": { "id": "claude", "model": "opus", "effort": "high" },
    });
    let facts = RunFacts::of_request("invocation_1", &body);
    let described = run_of(
        &facts,
        &body,
        Some(PathBuf::from("/work/site")),
        "Be short.".into(),
    );
    assert_eq!(described.run_id, "invocation_1");
    assert_eq!(described.session_id, "chat-1");
    assert_eq!(described.title, "Fix the header, ***");
    assert_eq!(described.engine, "claude");
    assert_eq!(described.mode, "approved_ahead");
    assert_eq!(described.folder, Some(PathBuf::from("/work/site")));
    assert_eq!(described.parent_run_id, "invocation_parent");
    assert!(described.space_ids.is_empty());
    assert_eq!(described.model, "opus");
    assert_eq!(described.effort, "high");
    assert_eq!(described.instructions, "Be short.");
    assert!(!described.buddy);

    let mode = |facts: RunFacts| run_of(&facts, &body, None, String::new()).mode;
    let ask = RunFacts {
        accepts_edits: false,
        ..facts.clone()
    };
    let edits = RunFacts {
        accepts_edits: true,
        ..ask.clone()
    };
    let bypass = RunFacts {
        bypass: true,
        ..edits.clone()
    };
    let plans = RunFacts {
        planning: true,
        ..facts
    };
    assert_eq!(mode(ask), "ask");
    assert_eq!(mode(edits), "approved_ahead");
    assert_eq!(mode(bypass), "bypass");
    assert_eq!(mode(plans), "ask");
}

#[test]
fn only_buddy_s_own_run_is_marked_as_buddy_s() {
    let marked = |body: Value| {
        let facts = RunFacts::of_request("invocation_1", &body);
        run_of(&facts, &body, None, String::new()).buddy
    };
    let mut body = json!({ "account": "ana", "prompt": "Hi", "engine": { "id": "claude" } });
    assert!(!marked(body.clone()));
    body["buddy"] = json!("yes");
    assert!(!marked(body.clone()));
    body["buddy"] = json!(true);
    assert!(marked(body));
}

#[test]
fn buddy_s_run_belongs_to_the_person_who_is_signed_in() {
    let mut body = json!({ "account": "desktop-copilot", "engine": { "id": "claude" } });
    let of = |body: &Value| facts_of("copilot-1", body, || Some("ana".into())).account;
    assert_eq!(of(&body), "desktop-copilot");
    body["buddy"] = json!(true);
    assert_eq!(of(&body), "ana");
    assert_eq!(facts_of("copilot-1", &body, || None).account, "");
}
