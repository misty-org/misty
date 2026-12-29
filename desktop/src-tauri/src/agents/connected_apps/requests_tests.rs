use super::super::policy::{Amount, ACTION_PAYMENT};
use super::super::tests::{asked as open, store};
use super::*;

fn remember() -> Remember {
    Remember {
        action: "app.action".to_owned(),
        scope_kind: "connected_account".to_owned(),
        scope_id: "gmail:default".to_owned(),
        cap: None,
        label: "act in Gmail".to_owned(),
    }
}

#[test]
fn an_unknown_request_cannot_be_answered() {
    let (_directory, store) = store();
    assert_eq!(
        decide(&store, "missing", "continue").unwrap_err(),
        "That request does not exist."
    );
    assert!(get(&store, "missing").unwrap().is_none());
}

#[test]
fn a_request_is_answered_once() {
    let (_directory, store) = store();
    let asked = open(&store, "run", "approve", None);
    assert_eq!(
        decide(&store, &asked.id, "continue").unwrap().state,
        "approved"
    );
    assert!(decide(&store, &asked.id, "deny").is_err());
}

#[test]
fn only_an_approval_request_can_be_approved_and_odd_answers_are_refused() {
    let (_directory, store) = store();
    let confirm = open(&store, "run", "confirm", None);
    assert!(decide(&store, &confirm.id, "continue").is_err());
    assert!(decide(&store, &confirm.id, "maybe").is_err());
    assert_eq!(get(&store, &confirm.id).unwrap().unwrap().state, "pending");
    assert_eq!(
        decide(&store, &confirm.id, "deny").unwrap().state,
        "declined"
    );
}

#[test]
fn remembering_needs_something_to_remember() {
    let (_directory, store) = store();
    let bare = open(&store, "run", "approve", None);
    assert_eq!(
        decide(&store, &bare.id, "remember").unwrap_err(),
        "This can't be remembered."
    );
    assert_eq!(get(&store, &bare.id).unwrap().unwrap().state, "pending");
    let kept = open(&store, "run", "approve", Some(remember()));
    assert_eq!(
        decide(&store, &kept.id, "remember").unwrap().state,
        "approved"
    );
    let grants: i64 = store
        .connect()
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM agent_chats WHERE kind = 'app_grant'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(grants, 1);
}

#[test]
fn a_request_reads_as_its_card() {
    let (_directory, store) = store();
    let mut grant = remember();
    grant.action = ACTION_PAYMENT.to_owned();
    grant.cap = Some(Amount {
        max_amount_minor: 900,
        currency: "eur".to_owned(),
    });
    let asked = open(&store, "run", "approve", Some(grant));
    let view = asked.view();
    assert!(view.rememberable);
    assert_eq!(view.remember_label.as_deref(), Some("act in Gmail"));
    assert_eq!(view.permission_mode.as_deref(), Some("auto"));
    assert_eq!(view.payment_cap.unwrap().max_amount_minor, 900);
    assert!(view.expires_at.contains('T'));
    let mut plain = asked.clone();
    plain.grant = None;
    plain.permission_mode = String::new();
    let view = plain.view();
    assert!(!view.rememberable);
    assert!(view.permission_mode.is_none() && view.payment_cap.is_none());
}

#[test]
fn storage_failures_name_the_requests() {
    assert!(storage(rusqlite::Error::InvalidQuery).starts_with("Misty couldn't read"));
}
