use super::AccountStore as Store;
use super::{
    policy,
    requests::{self, now_ms, Remember, Request},
};

const SEND: &str = "GMAIL_SEND_EMAIL";

pub(super) fn store() -> (tempfile::TempDir, Store) {
    let directory = tempfile::tempdir().unwrap();
    let store = Store::new(
        misty_core::storage::store::Store::at(directory.path().join("misty.db")),
        "a",
    );
    (directory, store)
}

/// A request that waits for the person's answer.
pub(super) fn asked(store: &Store, run_id: &str, kind: &str, grant: Option<Remember>) -> Request {
    let now = now_ms();
    let request = Request {
        id: format!("localapprq_{}", uuid::Uuid::new_v4()),
        run_id: run_id.to_owned(),
        kind: kind.to_owned(),
        subject: SEND.to_owned(),
        arguments_hash: "h".to_owned(),
        title: "Send email".to_owned(),
        summary: "To Ana".to_owned(),
        state: "pending".to_owned(),
        expires_at: now + 15 * 60 * 1000,
        created_at: now,
        decided_at: None,
        permission_mode: "auto".to_owned(),
        grant,
    };
    requests::save(store.account(), &store.connect().unwrap(), &request).unwrap();
    request
}

#[test]
fn expired_cards_read_as_expired_and_cant_be_answered() {
    let (_directory, store) = store();
    let mut request = asked(&store, "r", "approve", None);
    request.expires_at = 1;
    let connection = store.connect().unwrap();
    connection
        .execute(
            "UPDATE agent_chats SET document = ?1 WHERE kind = 'app_request'",
            [serde_json::to_string(&request).unwrap()],
        )
        .unwrap();
    assert_eq!(
        requests::get(&store, &request.id).unwrap().unwrap().state,
        "expired"
    );
    assert!(requests::decide(&store, &request.id, "continue").is_err());
}

#[test]
fn the_chat_commands_cant_write_an_approval() {
    let source = include_str!("../chats.rs");
    let kinds = source
        .lines()
        .find(|line| line.starts_with("const KINDS"))
        .unwrap();
    assert!(
        !kinds.contains("app_request") && !kinds.contains("app_grant"),
        "{kinds}"
    );
}

#[test]
fn classifies_tools_like_the_server() {
    let tags = |items: &[&str]| {
        items
            .iter()
            .map(|item| (*item).to_owned())
            .collect::<Vec<_>>()
    };
    for (slug, tagged, want) in [
        (
            "GMAIL_FETCH_EMAILS",
            tags(&["readOnlyHint"]),
            policy::Kind::Read,
        ),
        ("GMAIL_FETCH_EMAILS", tags(&[]), policy::Kind::Read),
        (
            "GMAIL_SEND_EMAIL",
            tags(&["createHint"]),
            policy::Kind::Consequential,
        ),
        ("GITHUB_DELETE_REPO", tags(&[]), policy::Kind::Destructive),
        (
            "NOTION_UPDATE_PAGE",
            tags(&["destructiveHint"]),
            policy::Kind::Destructive,
        ),
        (
            "NOTION_CREATE_PAGE",
            tags(&["createHint"]),
            policy::Kind::Write,
        ),
        (
            "GMAIL_GET_AND_SEND",
            tags(&["readOnlyHint"]),
            policy::Kind::Read,
        ),
        (
            "GMAIL_GET_THING",
            tags(&["updateHint"]),
            policy::Kind::Write,
        ),
        (
            "STRIPE_CREATE_REFUND",
            tags(&[]),
            policy::Kind::Consequential,
        ),
    ] {
        assert_eq!(policy::classify(slug, &tagged), want, "{slug}");
    }
}

#[test]
fn making_a_message_email_or_comment_is_a_send() {
    for slug in [
        "SLACK_CREATE_MESSAGE",
        "GITHUB_CREATE_ISSUE_COMMENT",
        "OUTLOOK_NEW_EMAIL",
        "TEAMS_ADD_MESSAGE",
    ] {
        assert_eq!(
            policy::classify(slug, &[]),
            policy::Kind::Consequential,
            "{slug}"
        );
    }
    assert_eq!(
        policy::classify("GMAIL_FETCH_EMAILS", &[]),
        policy::Kind::Read
    );
    assert_eq!(
        policy::classify("SLACK_GET_MESSAGE", &[]),
        policy::Kind::Read
    );
    assert_eq!(
        policy::classify("GMAIL_CREATE_EMAIL_DRAFT", &[]),
        policy::Kind::Write
    );
    assert_eq!(
        policy::classify("GMAIL_ADD_LABEL_TO_EMAIL", &[]),
        policy::Kind::Write
    );
    assert_eq!(
        policy::classify("NOTION_CREATE_PAGE", &[]),
        policy::Kind::Write
    );
}

#[test]
fn one_accounts_requests_and_approvals_are_not_anothers() {
    let directory = tempfile::tempdir().unwrap();
    let base = misty_core::storage::store::Store::at(directory.path().join("misty.db"));
    let (first, second) = (Store::new(base.clone(), "a"), Store::new(base.clone(), "b"));
    let request = asked(&first, "r", "approve", None);
    assert!(requests::get(&first, &request.id).unwrap().is_some());
    assert!(requests::get(&second, &request.id).unwrap().is_none());
    assert_eq!(
        Store::new(base.clone(), super::SIGNED_OUT).account(),
        "this_computer"
    );
    assert_eq!(Store::new(base, "").account(), "this_computer");
}
