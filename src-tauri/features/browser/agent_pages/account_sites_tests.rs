use rusqlite::params;
use serde_json::json;
use url::Url;

use super::*;
use crate::agents::run_control::tool_gate::account_site_granted;
use crate::browser::agent_pages::page_agent::site_blocked;

const MAIL: &str = "https://mail.example.com";

fn store() -> (tempfile::TempDir, database::store::Store) {
    let directory = tempfile::tempdir().unwrap();
    let store = database::store::Store::at(directory.path().join("misty.db"));
    (directory, store)
}

fn always_allow(store: &database::store::Store, account: &str, agent: &str, origin: &str) {
    let id = format!("sitegrant_{agent}:account:{origin}");
    let document = json!({
        "id": id,
        "agent_id": agent,
        "action": "browser.account",
        "scope_kind": "origin",
        "scope_id": origin,
    });
    store
        .connect()
        .unwrap()
        .execute(
            "INSERT INTO agent_chats (account, kind, id, document, updated_at)
             VALUES (?1, 'agent', ?2, ?3, 0)",
            params![account, id, document.to_string()],
        )
        .unwrap();
}

fn request(agent: &str, task: &str) -> BrowserAgentExecuteRequest {
    BrowserAgentExecuteRequest {
        scope_id: "web-1".into(),
        grant_id: String::new(),
        agent_id: agent.into(),
        operation: "browser.snapshot".into(),
        input: json!({ "__mistyTaskId": task }),
        policy_call: None,
        policy: Default::default(),
    }
}

#[test]
fn always_allowing_a_site_holds_for_that_account_and_agent_only() {
    let (_directory, store) = store();
    always_allow(&store, "ana", "scout", MAIL);

    assert!(account_site_granted(&store, "ana", "scout", MAIL));
    assert!(!account_site_granted(&store, "ben", "scout", MAIL));
    assert!(!account_site_granted(&store, "ana", "writer", MAIL));
    assert!(!account_site_granted(
        &store,
        "ana",
        "scout",
        "https://calendar.example.com"
    ));
    assert!(!account_site_granted(&store, "", "scout", MAIL));
}

#[test]
fn a_plain_http_site_is_never_allowed_for_good() {
    let (_directory, store) = store();
    always_allow(&store, "ana", "scout", "http://mail.example.com");

    assert!(!account_site_granted(
        &store,
        "ana",
        "scout",
        "http://mail.example.com"
    ));
}

#[test]
fn allowing_once_covers_one_agent_one_task_and_one_site() {
    let allowed = once_key(&request("scout", "task-1"), MAIL);

    assert_eq!(allowed, once_key(&request("scout", "task-1"), MAIL));
    assert_ne!(allowed, once_key(&request("writer", "task-1"), MAIL));
    assert_ne!(allowed, once_key(&request("scout", "task-2"), MAIL));
    assert_ne!(
        allowed,
        once_key(&request("scout", "task-1"), "https://bank.example.com")
    );
}

#[test]
fn payment_crypto_and_banking_sites_are_blocked_before_anyone_is_asked() {
    let blocks = request("scout", "task-1")
        .policy
        .site_blocks
        .clone()
        .unwrap_or_default();

    for site in [
        "https://www.paypal.com/myaccount",
        "https://dashboard.stripe.com/payments",
        "https://account.venmo.com/",
        "https://www.binance.com/en/my/wallet",
        "https://online.wellsfargo.com/",
    ] {
        assert!(
            site_blocked(&Url::parse(site).unwrap(), &blocks).is_some(),
            "{site}"
        );
    }
    assert!(site_blocked(&Url::parse("https://mail.google.com/").unwrap(), &blocks).is_none());
}

#[test]
fn every_web_page_in_the_persons_own_tab_is_gated_but_never_an_app_or_agent_page() {
    for page in [
        "http://intranet.example.com/",
        "https://mail.example.com/inbox",
    ] {
        assert!(gated("web-7", &Url::parse(page).unwrap()), "{page}");
    }
    let mail = Url::parse("https://mail.example.com/").unwrap();
    assert!(!gated("app-whiteboard-1", &mail));
    assert!(!gated("agent-research", &mail));
    for page in [
        "file:///Users/ana/notes.txt",
        "data:text/html,hi",
        "misty://settings",
    ] {
        assert!(!gated("web-7", &Url::parse(page).unwrap()), "{page}");
    }
}

#[test]
fn allowing_once_without_a_task_holds_for_the_tab_it_was_asked_in() {
    let mut untasked = request("scout", "");
    untasked.input = json!({});
    let mut blank = request("scout", "");
    blank.input = json!({ "__mistyTaskId": "" });

    assert_eq!(once_key(&untasked, MAIL), once_key(&blank, MAIL));
    let mut other_tab = request("scout", "");
    other_tab.input = json!({});
    other_tab.scope_id = "web-2".into();
    assert_ne!(once_key(&untasked, MAIL), once_key(&other_tab, MAIL));
}
