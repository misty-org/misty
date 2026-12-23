use serde_json::json;

use super::super::policy::{ACTION_APP, ACTION_PAYMENT};
use super::super::requests::{Draft, Remember};
use super::super::tests::store as account_store;
use super::*;

fn remember(action: &str, label: &str) -> Remember {
    Remember {
        action: action.to_owned(),
        scope_kind: "connected_account".to_owned(),
        scope_id: "gmail:default".to_owned(),
        cap: None,
        label: label.to_owned(),
    }
}

fn ask(store: &AccountStore, run_id: &str, kind: &'static str, grant: Option<Remember>) -> String {
    requests::open(
        store,
        Draft {
            run_id: run_id.to_owned(),
            kind,
            subject: "MCP_GMAIL_SEND".to_owned(),
            arguments_hash: format!("{run_id}-{kind}"),
            title: "Send email".to_owned(),
            summary: "To Ana".to_owned(),
            permission_mode: "ask".to_owned(),
            grant,
        },
    )
    .unwrap()
    .id
}

#[test]
fn only_a_profile_window_speaks_for_a_person() {
    let refused = person_of("settings").unwrap_err();
    assert_eq!(refused.code, "not_allowed");
    assert!(person_of("window-0").is_err());
    assert_eq!(person_of("window-4242").unwrap(), super::super::SIGNED_OUT);
    crate::agents::run_control::windows::note_window("window-4243", "acct-9");
    assert_eq!(person_of("window-4243").unwrap(), "acct-9");
    crate::agents::run_control::windows::note_window("window-4244", "");
    assert_eq!(person_of("window-4244").unwrap(), super::super::SIGNED_OUT);
}

#[test]
fn only_direct_tools_can_run() {
    assert!(known_tool("MCP_GMAIL_SEND").is_ok());
    let refused = known_tool("GMAIL_SEND").unwrap_err();
    assert_eq!(refused.code, "invalid_request");
    assert!(
        refused.message.contains("GMAIL_SEND") && refused.message.contains("integration_search")
    );
}

#[tokio::test]
async fn a_request_is_read_back_as_its_view() {
    let (_directory, store) = account_store();
    let id = ask(&store, "run-1", "approve", None);
    let read = request_of(&store, &id).await.unwrap();
    assert_eq!(read["request"]["id"], id);
    assert_eq!(read["request"]["state"], "pending");
    assert_eq!(read["request"]["rememberable"], false);
    let missing = request_of(&store, "localapprq_nobody").await.unwrap_err();
    assert_eq!(missing.code, "not_found");
}

#[tokio::test]
async fn an_approval_is_answered_once() {
    let (_directory, store) = account_store();
    let id = ask(&store, "run-1", "approve", None);
    let approved = decide_on(&store, id.clone(), "continue".into())
        .await
        .unwrap();
    assert_eq!(approved["request"]["state"], "approved");
    let again = decide_on(&store, id.clone(), "deny".into())
        .await
        .unwrap_err();
    assert_eq!(again.code, "request_stale");
    assert!(again.message.contains("already been answered"));
    assert_eq!(
        request_of(&store, &id).await.unwrap()["request"]["state"],
        "approved"
    );
}

#[tokio::test]
async fn a_decline_stays_declined_and_no_grant_is_made() {
    let (_directory, store) = account_store();
    let id = ask(
        &store,
        "run-1",
        "approve",
        Some(remember(ACTION_APP, "act in Gmail")),
    );
    let declined = decide_on(&store, id, "deny".into()).await.unwrap();
    assert_eq!(declined["request"]["state"], "declined");
    assert_eq!(grants_of(&store).await.unwrap()["grants"], json!([]));
}

#[tokio::test]
async fn an_unknown_answer_or_request_is_refused_as_stale() {
    let (_directory, store) = account_store();
    let id = ask(&store, "run-1", "approve", None);
    let odd = decide_on(&store, id.clone(), "maybe".into())
        .await
        .unwrap_err();
    assert_eq!(odd.code, "request_stale");
    assert_eq!(
        request_of(&store, &id).await.unwrap()["request"]["state"],
        "pending"
    );
    let unknown = decide_on(&store, "localapprq_x".into(), "deny".into())
        .await
        .unwrap_err();
    assert_eq!(unknown.code, "request_stale");
    assert_eq!(unknown.message, "That request does not exist.");
}

#[tokio::test]
async fn a_confirmation_can_be_refused_but_not_approved() {
    let (_directory, store) = account_store();
    let id = ask(&store, "run-1", "confirm", None);
    let refused = decide_on(&store, id.clone(), "continue".into())
        .await
        .unwrap_err();
    assert_eq!(refused.code, "request_stale");
    let declined = decide_on(&store, id, "deny".into()).await.unwrap();
    assert_eq!(declined["request"]["state"], "declined");
}

#[tokio::test]
async fn remembering_needs_something_to_remember() {
    let (_directory, store) = account_store();
    let id = ask(&store, "run-1", "approve", None);
    let refused = decide_on(&store, id.clone(), "remember".into())
        .await
        .unwrap_err();
    assert_eq!(refused.message, "This can't be remembered.");
    assert_eq!(
        request_of(&store, &id).await.unwrap()["request"]["state"],
        "pending"
    );
}

#[tokio::test]
async fn remembered_choices_are_listed_for_every_agent_and_can_be_revoked() {
    let (_directory, store) = account_store();
    let id = ask(
        &store,
        "run-1",
        "approve",
        Some(remember(ACTION_APP, "act in Gmail")),
    );
    let other = ask(
        &store,
        "run-2",
        "approve",
        Some(remember(ACTION_PAYMENT, "pay with Stripe")),
    );
    let view = request_of(&store, &other).await.unwrap();
    assert_eq!(view["request"]["rememberable"], true);
    assert_eq!(view["request"]["rememberLabel"], "pay with Stripe");
    decide_on(&store, id, "remember".into()).await.unwrap();
    decide_on(&store, other, "remember".into()).await.unwrap();
    let listed = grants_of(&store).await.unwrap();
    let items = listed["grants"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    for item in items {
        assert_eq!(item["agent_id"], THIS_COMPUTER);
        assert_eq!(item["agent_name"], "All agents");
        assert_eq!(item["use_count"], 0);
        assert!(item.get("last_used_at").is_none());
        assert!(item["created_at"].as_str().unwrap().contains('T'));
    }
    let labels: Vec<&str> = items
        .iter()
        .map(|item| item["label"].as_str().unwrap())
        .collect();
    assert!(labels.contains(&"Act in Gmail") && labels.contains(&"Pay with Stripe"));
    let first = items[0]["id"].as_str().unwrap().to_owned();
    revoke_on(&store, Some(first.clone())).await.unwrap();
    let left = grants_of(&store).await.unwrap();
    assert_eq!(left["grants"].as_array().unwrap().len(), 1);
    assert_ne!(left["grants"][0]["id"], first);
    revoke_on(&store, Some("localgrant_nobody".into()))
        .await
        .unwrap();
    revoke_on(&store, None).await.unwrap();
    assert_eq!(grants_of(&store).await.unwrap()["grants"], json!([]));
}

#[tokio::test]
async fn a_used_grant_shows_when_it_was_last_used() {
    let (_directory, store) = account_store();
    let id = ask(&store, "run-1", "approve", Some(remember(ACTION_APP, "")));
    decide_on(&store, id, "remember".into()).await.unwrap();
    let mut grant = grants::grants(&store).unwrap().remove(0);
    grant.last_used_at = Some(0);
    grant.use_count = 3;
    let mut document = serde_json::to_value(&grant).unwrap();
    document["last_used_at"] = json!(0);
    store
        .connect()
        .unwrap()
        .execute(
            "UPDATE agent_chats SET document = ?1 WHERE id = ?2",
            rusqlite::params![document.to_string(), grant.id],
        )
        .unwrap();
    let listed = grants_of(&store).await.unwrap();
    let item = &listed["grants"][0];
    assert_eq!(item["label"], "");
    assert_eq!(item["use_count"], 3);
    assert_eq!(item["last_used_at"], "1970-01-01T00:00:00+00:00");
}

#[tokio::test]
async fn a_run_sees_only_its_own_requests() {
    let (_directory, store) = account_store();
    let id = ask(&store, "run-1", "approve", None);
    let event = request_event(&store, "run-1", id.clone()).await.unwrap();
    assert_eq!(event["type"], "app.request");
    assert_eq!(event["id"], format!("app-request-{id}-pending"));
    assert_eq!(event["appRequest"]["id"], id);
    let other = request_event(&store, "run-2", id.clone())
        .await
        .unwrap_err();
    assert_eq!(other.code, "not_found");
    decide_on(&store, id.clone(), "deny".into()).await.unwrap();
    let after = request_event(&store, "run-1", id.clone()).await.unwrap();
    assert_eq!(after["id"], format!("app-request-{id}-declined"));
    assert_eq!(
        request_event(&store, "run-1", "localapprq_x".into())
            .await
            .unwrap_err()
            .code,
        "not_found"
    );
}

#[tokio::test]
async fn each_account_reads_its_own_requests_from_the_device_store() {
    let directory = tempfile::tempdir().unwrap();
    let app = tauri::test::mock_app();
    app.manage(MistyRuntime::new_with_data_root(Some(
        directory.path().to_path_buf(),
    )));
    let handle = app.handle();
    let signed_out = store(handle, "");
    assert_eq!(signed_out.account(), "this_computer");
    assert_eq!(
        store(handle, super::super::SIGNED_OUT).account(),
        "this_computer"
    );
    let mine = store(handle, "acct-1");
    assert_eq!(mine.account(), "acct-1");
    let id = ask(&mine, "run-1", "approve", None);
    assert!(request_of(&mine, &id).await.is_ok());
    assert_eq!(
        request_of(&store(handle, "acct-2"), &id)
            .await
            .unwrap_err()
            .code,
        "not_found"
    );
    assert_eq!(
        request_of(&signed_out, &id).await.unwrap_err().code,
        "not_found"
    );
    assert!(device_store(handle).connect().is_ok());
}
