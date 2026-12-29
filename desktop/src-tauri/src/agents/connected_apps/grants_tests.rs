use super::super::tests::store;
use super::*;

const ACTION_APP: &str = "app.action";

fn remember(scope: &str, label: &str) -> Remember {
    Remember {
        action: ACTION_APP.to_owned(),
        scope_kind: "connected_account".to_owned(),
        scope_id: scope.to_owned(),
        cap: None,
        label: label.to_owned(),
    }
}

fn write(store: &Store, remember: &Remember, now: i64) {
    let connection = store.connect().unwrap();
    write_grant(store.account(), &connection, remember, now).unwrap();
}

#[test]
fn a_grant_id_is_one_per_action_and_scope() {
    let id = grant_id("app.action", "connected_account", "gmail:default");
    assert!(id.starts_with(LOCAL_GRANT_PREFIX));
    assert_eq!(id.len(), LOCAL_GRANT_PREFIX.len() + 64);
    assert_eq!(
        id,
        grant_id("app.action", "connected_account", "gmail:default")
    );
    assert_ne!(
        id,
        grant_id("app.action", "connected_account", "gmail:work")
    );
}

#[test]
fn writing_a_grant_again_keeps_when_it_was_first_made() {
    let (_directory, store) = store();
    write(&store, &remember("gmail:default", "act in Gmail"), 100);
    write(
        &store,
        &remember("gmail:default", "act in Gmail again"),
        200,
    );
    let listed = grants(&store).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].created_at, 100);
    assert_eq!(listed[0].label, "act in Gmail again");
    assert_eq!(listed[0].use_count, 0);
    assert!(listed[0].last_used_at.is_none());
}

#[test]
fn grants_are_revoked_one_at_a_time_or_all_together() {
    let (_directory, store) = store();
    write(&store, &remember("gmail:default", "Gmail"), 1);
    write(&store, &remember("slack:default", "Slack"), 2);
    write(&store, &remember("notion:default", "Notion"), 3);
    assert_eq!(grants(&store).unwrap().len(), 3);
    let slack = grant_id(ACTION_APP, "connected_account", "slack:default");
    revoke_grants(&store, Some(&slack)).unwrap();
    let labels: Vec<String> = grants(&store)
        .unwrap()
        .into_iter()
        .map(|grant| grant.label)
        .collect();
    assert_eq!(labels.len(), 2);
    assert!(!labels.contains(&"Slack".to_owned()));
    revoke_grants(&store, Some("missing")).unwrap();
    revoke_grants(&store, None).unwrap();
    assert!(grants(&store).unwrap().is_empty());
}

#[test]
fn one_account_never_sees_or_revokes_anothers_grants() {
    let (directory, first) = store();
    let second = Store::new(
        misty_core::storage::store::Store::at(directory.path().join("misty.db")),
        "b",
    );
    write(&first, &remember("gmail:default", "Gmail"), 1);
    assert!(grants(&second).unwrap().is_empty());
    revoke_grants(&second, None).unwrap();
    assert_eq!(grants(&first).unwrap().len(), 1);
}

#[test]
fn an_unreadable_grant_is_left_out_of_the_list() {
    let (_directory, store) = store();
    store
        .connect()
        .unwrap()
        .execute(
            "INSERT INTO agent_chats (account, kind, id, document, updated_at) VALUES (?1, 'app_grant', 'x', '{', 0)",
            [store.account()],
        )
        .unwrap();
    assert!(grants(&store).unwrap().is_empty());
}
