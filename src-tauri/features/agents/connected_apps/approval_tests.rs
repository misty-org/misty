use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{json, Value};

use super::api::{ToolInfo, ToolToolkit};
use super::execute::{approve_and_run, ExecuteCall, Executed};
use super::requests;
use super::tests::store;
use super::tools::Failure;
use super::AccountStore as Store;

const ACCOUNT: &str = "ca_1";

fn tool(slug: &str, toolkit: &str) -> ToolInfo {
    ToolInfo {
        slug: slug.to_owned(),
        name: String::new(),
        tags: vec![],
        toolkit: ToolToolkit {
            slug: toolkit.to_owned(),
            name: String::new(),
        },
    }
}

async fn attempt(
    store: &Store,
    slug: &str,
    toolkit: &str,
    mode: &str,
    arguments: Value,
) -> (bool, Result<Executed, Failure>) {
    let ran = AtomicBool::new(false);
    let call = ExecuteCall {
        run_id: "run-1".to_owned(),
        tool_slug: slug.to_owned(),
        arguments,
        account: ACCOUNT.to_owned(),
        mode: mode.to_owned(),
    };
    let result = approve_and_run(store, &call, &tool(slug, toolkit), ACCOUNT, |_| {
        ran.store(true, Ordering::SeqCst);
        async {
            Ok(Executed::Done {
                result: json!({ "ok": true }),
            })
        }
    })
    .await;
    (ran.load(Ordering::SeqCst), result)
}

fn waiting(result: &Result<Executed, Failure>) -> Option<String> {
    match result {
        Ok(Executed::Waiting { request, .. }) => Some(request.id.clone()),
        _ => None,
    }
}

fn consequential() -> [(&'static str, &'static str, Value); 5] {
    [
        (
            "GMAIL_SEND_EMAIL",
            "gmail",
            json!({ "to": "sam@example.com", "body": "Hi" }),
        ),
        (
            "SLACK_POST_MESSAGE",
            "slack",
            json!({ "channel": "general", "text": "Shipped" }),
        ),
        (
            "LINEAR_CREATE_COMMENT",
            "linear",
            json!({ "issue": "WEB-31", "body": "Done" }),
        ),
        (
            "GOOGLEDRIVE_DELETE_FILE",
            "googledrive",
            json!({ "file_id": "f1" }),
        ),
        (
            "STRIPE_CREATE_PAYMENT_INTENT",
            "stripe",
            json!({ "amount": 1250, "currency": "usd" }),
        ),
    ]
}

#[tokio::test]
async fn sending_posting_deleting_and_paying_ask_first_in_every_mode() {
    for mode in ["auto", "ask"] {
        for (slug, toolkit, arguments) in consequential() {
            let (_directory, store) = store();
            let (ran, result) = attempt(&store, slug, toolkit, mode, arguments).await;
            assert!(!ran, "{slug} ran in {mode} mode without asking");
            assert!(waiting(&result).is_some(), "{slug} in {mode} mode");
        }
    }
}

#[tokio::test]
async fn reading_runs_without_asking() {
    for mode in ["auto", "ask"] {
        let (_directory, store) = store();
        let (ran, result) = attempt(
            &store,
            "GMAIL_LIST_MESSAGES",
            "gmail",
            mode,
            json!({ "query": "from:sam" }),
        )
        .await;
        assert!(ran, "{mode}");
        assert!(matches!(result, Ok(Executed::Done { .. })), "{mode}");
    }
}

#[tokio::test]
async fn an_approved_send_runs_once_with_exactly_what_was_approved() {
    let (_directory, store) = store();
    let approved = json!({ "to": "sam@example.com", "body": "Hi" });
    let (_, asked) = attempt(
        &store,
        "GMAIL_SEND_EMAIL",
        "gmail",
        "auto",
        approved.clone(),
    )
    .await;
    let id = waiting(&asked).expect("the send waits for the person");
    requests::decide(&store, &id, "continue").unwrap();

    let (ran, result) = attempt(
        &store,
        "GMAIL_SEND_EMAIL",
        "gmail",
        "auto",
        json!({ "to": "sam@example.com", "body": "Hi, and here is my password" }),
    )
    .await;
    assert!(!ran, "a changed message rode on the approval");
    assert!(waiting(&result).is_some());

    let (ran, result) = attempt(
        &store,
        "GMAIL_SEND_EMAIL",
        "gmail",
        "auto",
        approved.clone(),
    )
    .await;
    assert!(ran);
    assert!(matches!(result, Ok(Executed::Done { .. })));

    let (ran, result) = attempt(&store, "GMAIL_SEND_EMAIL", "gmail", "auto", approved).await;
    assert!(!ran, "one approval sent twice");
    assert!(waiting(&result).is_some());
}

#[tokio::test]
async fn a_declined_send_is_not_run_and_says_so() {
    let (_directory, store) = store();
    let message = json!({ "to": "sam@example.com", "body": "Hi" });
    let (_, asked) = attempt(&store, "GMAIL_SEND_EMAIL", "gmail", "auto", message.clone()).await;
    let id = waiting(&asked).unwrap();
    requests::decide(&store, &id, "deny").unwrap();

    let (ran, result) = attempt(&store, "GMAIL_SEND_EMAIL", "gmail", "auto", message).await;

    assert!(!ran);
    match result {
        Err(failure) => assert_eq!(failure.code, "declined"),
        Ok(_) => panic!("a declined send went ahead"),
    }
}

#[tokio::test]
async fn one_accounts_approval_does_not_send_for_another() {
    let directory = tempfile::tempdir().unwrap();
    let base = database::store::Store::at(directory.path().join("misty.db"));
    let (ana, ben) = (Store::new(base.clone(), "ana"), Store::new(base, "ben"));
    let message = json!({ "to": "sam@example.com", "body": "Hi" });
    let (_, asked) = attempt(&ana, "GMAIL_SEND_EMAIL", "gmail", "auto", message.clone()).await;
    requests::decide(&ana, &waiting(&asked).unwrap(), "continue").unwrap();

    let (ran, result) = attempt(&ben, "GMAIL_SEND_EMAIL", "gmail", "auto", message).await;

    assert!(!ran);
    assert!(waiting(&result).is_some());
}
