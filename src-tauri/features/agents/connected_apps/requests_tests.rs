use super::super::policy::{Amount, ACTION_APP, ACTION_PAYMENT};
use super::super::tests::store;
use super::*;

fn draft(kind: &'static str, subject: &str, hash: &str, grant: Option<Remember>) -> Draft {
    Draft {
        run_id: "run".to_owned(),
        kind,
        subject: subject.to_owned(),
        arguments_hash: hash.to_owned(),
        title: "Send".to_owned(),
        summary: "To Ana".to_owned(),
        permission_mode: "auto".to_owned(),
        grant,
    }
}

fn remember() -> Remember {
    Remember {
        action: ACTION_APP.to_owned(),
        scope_kind: "connected_account".to_owned(),
        scope_id: "gmail:default".to_owned(),
        cap: None,
        label: "act in Gmail".to_owned(),
    }
}

fn rewrite(store: &Store, request: &Request) {
    store
        .connect()
        .unwrap()
        .execute(
            "UPDATE agent_chats SET document = ?1 WHERE kind = 'app_request' AND id = ?2",
            rusqlite::params![serde_json::to_string(request).unwrap(), request.id],
        )
        .unwrap();
}

#[test]
fn asking_twice_for_the_same_thing_reuses_the_open_request() {
    let (_directory, store) = store();
    let first = open(&store, draft("approve", "GMAIL_SEND_EMAIL", "h1", None)).unwrap();
    assert!(first.id.starts_with(LOCAL_REQUEST_PREFIX));
    assert_eq!(first.state, "pending");
    assert_eq!(first.expires_at - first.created_at, REQUEST_TTL_MS);
    let again = open(&store, draft("approve", "GMAIL_SEND_EMAIL", "h1", None)).unwrap();
    assert_eq!(again.id, first.id);
    let other = open(&store, draft("approve", "GMAIL_SEND_EMAIL", "h2", None)).unwrap();
    assert_ne!(other.id, first.id);
    let another_kind = open(&store, draft("confirm", "GMAIL_SEND_EMAIL", "h1", None)).unwrap();
    assert_ne!(another_kind.id, first.id);
}

#[test]
fn a_fresh_decline_is_remembered_and_an_old_one_is_not() {
    let (_directory, store) = store();
    let asked = open(&store, draft("approve", "SLACK_POST", "h", None)).unwrap();
    let declined = decide(&store, &asked.id, "deny").unwrap();
    assert_eq!(declined.state, "declined");
    assert!(declined.decided_at.is_some());
    let reopened = open(&store, draft("approve", "SLACK_POST", "h", None)).unwrap();
    assert_eq!(reopened.id, asked.id);
    assert_eq!(reopened.state, "declined");
    let mut old = declined.clone();
    old.decided_at = Some(now_ms() - DECLINE_MEMORY_MS - 1);
    rewrite(&store, &old);
    let fresh = open(&store, draft("approve", "SLACK_POST", "h", None)).unwrap();
    assert_ne!(fresh.id, asked.id);
    assert_eq!(fresh.state, "pending");
}

#[test]
fn an_expired_request_is_not_reused() {
    let (_directory, store) = store();
    let mut asked = open(&store, draft("approve", "X_SEND", "h", None)).unwrap();
    asked.expires_at = 1;
    rewrite(&store, &asked);
    let fresh = open(&store, draft("approve", "X_SEND", "h", None)).unwrap();
    assert_ne!(fresh.id, asked.id);
    assert_eq!(get(&store, &asked.id).unwrap().unwrap().state, "expired");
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
    let asked = open(&store, draft("approve", "X_SEND", "h", None)).unwrap();
    assert_eq!(
        decide(&store, &asked.id, "continue").unwrap().state,
        "approved"
    );
    assert!(decide(&store, &asked.id, "deny").is_err());
}

#[test]
fn only_an_approval_request_can_be_approved_and_odd_answers_are_refused() {
    let (_directory, store) = store();
    let confirm = open(&store, draft("confirm", "X_SEND", "h", None)).unwrap();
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
    let bare = open(&store, draft("approve", "X_SEND", "h", None)).unwrap();
    assert_eq!(
        decide(&store, &bare.id, "remember").unwrap_err(),
        "This can't be remembered."
    );
    assert_eq!(get(&store, &bare.id).unwrap().unwrap().state, "pending");
    let kept = open(&store, draft("approve", "X_SEND", "h2", Some(remember()))).unwrap();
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
fn running_an_approved_request_uses_up_only_the_matching_ones() {
    let (_directory, store) = store();
    let send = open(&store, draft("approve", "X_SEND", "h", None)).unwrap();
    let other = open(&store, draft("approve", "X_SEND", "other", None)).unwrap();
    let pending = open(&store, draft("approve", "X_POST", "h", None)).unwrap();
    decide(&store, &send.id, "continue").unwrap();
    decide(&store, &other.id, "continue").unwrap();
    use_matching(&store, "X_SEND", "h").unwrap();
    assert_eq!(get(&store, &send.id).unwrap().unwrap().state, "used");
    assert_eq!(get(&store, &other.id).unwrap().unwrap().state, "approved");
    assert_eq!(get(&store, &pending.id).unwrap().unwrap().state, "pending");
}

#[test]
fn resolving_moves_a_request_only_from_the_expected_state() {
    let (_directory, store) = store();
    let asked = open(&store, draft("confirm", "X_SEND", "h", None)).unwrap();
    assert!(resolve(&store, &asked.id, "approved", "done")
        .unwrap()
        .is_none());
    assert!(resolve(&store, "missing", "pending", "done")
        .unwrap()
        .is_none());
    let moved = resolve(&store, &asked.id, "pending", "done")
        .unwrap()
        .unwrap();
    assert_eq!(moved.state, "done");
    let stamped = moved.decided_at.unwrap();
    let again = resolve(&store, &asked.id, "done", "closed")
        .unwrap()
        .unwrap();
    assert_eq!(again.decided_at, Some(stamped));
}

#[test]
fn something_pending_is_seen_across_accounts_until_it_expires() {
    let (_directory, store) = store();
    let raw = database::store::Store::at(_directory.path().join("misty.db"));
    assert!(!any_pending(&raw));
    let mut asked = open(&store, draft("approve", "X_SEND", "h", None)).unwrap();
    assert!(any_pending(&raw));
    asked.expires_at = 1;
    rewrite(&store, &asked);
    assert!(!any_pending(&raw));
}

#[test]
fn an_unreadable_store_counts_as_pending() {
    let directory = tempfile::tempdir().unwrap();
    let raw =
        database::store::Store::at(directory.path().join("missing").join("x").join("misty.db"));
    let _ = std::fs::write(directory.path().join("missing"), "a file, not a folder");
    assert!(any_pending(&raw));
}

#[test]
fn a_rememberable_need_becomes_a_grant_to_remember() {
    let need = GrantNeed {
        action: ACTION_PAYMENT,
        scope_kind: "merchant",
        scope_id: "stripe".to_owned(),
        label: "pay".to_owned(),
        amount: Some(Amount {
            max_amount_minor: 500,
            currency: "usd".to_owned(),
        }),
    };
    let kept = Remember::of(&need).unwrap();
    assert_eq!(kept.action, ACTION_PAYMENT);
    assert_eq!(kept.cap.unwrap().max_amount_minor, 500);
    let uncapped = GrantNeed {
        amount: None,
        ..need
    };
    assert!(Remember::of(&uncapped).is_none());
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
    let asked = open(&store, draft("approve", "STRIPE_PAY", "h", Some(grant))).unwrap();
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
