use std::sync::{Arc, Mutex};

use tauri::Listener;

use super::*;
use crate::agents::run_control::step_pictures::tests::Fixture;

fn owned_by(run_id: &str, account: &str) {
    log().accounts.insert(run_id.to_owned(), account.to_owned());
}

fn heard(fixture: &Fixture) -> Arc<Mutex<Vec<Value>>> {
    let heard = Arc::new(Mutex::new(Vec::new()));
    let into = Arc::clone(&heard);
    fixture
        .app
        .listen_any("misty://agent-run-event", move |event| {
            into.lock()
                .unwrap()
                .push(serde_json::from_str(event.payload()).unwrap());
        });
    heard
}

#[test]
fn a_run_belongs_to_the_account_that_started_it() {
    let fixture = Fixture::new();
    owned_by("owned-run", "me");
    let main = fixture.window("settings", "");
    assert_eq!(
        window_of_run(&main, "owned-run").unwrap_err(),
        "Only a profile's window can run agents."
    );
    let theirs = fixture.window("window-7501", "them");
    assert_eq!(
        window_of_run(&theirs, "owned-run").unwrap_err(),
        "That run belongs to another account."
    );
    assert!(window_of_run(&fixture.window("window-7502", "me"), "owned-run").is_ok());
    assert!(window_of_run(&fixture.window("window-7503", ""), "owned-run").is_ok());
    assert!(window_of_run(&theirs, "unknown-run").is_ok());
}

#[test]
fn a_window_tells_its_own_account_what_it_saw() {
    let fixture = Fixture::new();
    let heard = heard(&fixture);
    owned_by("published-run", "me");
    let mine = fixture.window("window-7504", "me");
    let event = json!({ "type": "local.artifact_answer", "id": "a1" });
    agent_run_publish(
        fixture.handle(),
        mine.clone(),
        "published-run".into(),
        event.clone(),
    )
    .unwrap();
    let kept = log().events.get("published-run").cloned().unwrap();
    assert_eq!(kept, std::slice::from_ref(&event));
    assert_eq!(follow_state(&kept, false), "running");
    let heard = heard.lock().unwrap();
    assert!(heard
        .iter()
        .any(|payload| payload["runId"] == "published-run"
            && payload["from"] == "window-7504"
            && payload["event"] == event));
}

#[test]
fn a_window_cannot_end_a_run_or_speak_for_an_app() {
    let fixture = Fixture::new();
    owned_by("guarded-run", "me");
    let mine = fixture.window("window-7505", "me");
    for kind in ["invocation.completed", "invocation.failed", "app.call"] {
        assert_eq!(
            agent_run_publish(
                fixture.handle(),
                mine.clone(),
                "guarded-run".into(),
                json!({ "type": kind }),
            )
            .unwrap_err(),
            "A window can't say that about a run."
        );
    }
    assert!(!log().events.contains_key("guarded-run"));
    assert_eq!(
        agent_run_publish(
            fixture.handle(),
            fixture.window("window-7506", "them"),
            "guarded-run".into(),
            json!({ "type": "local.note" }),
        )
        .unwrap_err(),
        "That run belongs to another account."
    );
}

#[tokio::test]
async fn receipts_are_read_only_for_this_windows_account() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let connection = store.connect().unwrap();
    for (account, call) in [("me", "a"), ("them", "b")] {
        connection
            .execute(
                "INSERT INTO agent_tool_journal (run_id, call_id, name, account, outcome, updated_at)
                 VALUES ('receipt-run', ?1, 'file.update', ?2, ?3, 0)",
                rusqlite::params![call, account, json!({ "result": { "ok": true } }).to_string()],
            )
            .unwrap();
    }
    assert_eq!(
        agent_run_receipts(
            fixture.handle(),
            fixture.window("settings", ""),
            vec!["receipt-run".into()],
        )
        .await
        .unwrap_err(),
        "Only a profile's window can run agents."
    );
    let receipts = agent_run_receipts(
        fixture.handle(),
        fixture.window("window-7507", "me"),
        vec!["receipt-run".into()],
    )
    .await
    .unwrap();
    assert_eq!(receipts.len(), 1);
    assert_eq!(
        (receipts[0]["tool"].as_str(), receipts[0]["state"].as_str()),
        (Some("file.update"), Some("completed"))
    );
}

#[test]
fn a_profile_window_names_its_account_once_asked() {
    let fixture = Fixture::new();
    assert_eq!(
        super::super::windows::agent_window_account(fixture.window("settings", ""), "me".into())
            .unwrap_err(),
        "Only a profile's window has an account."
    );
    let window = fixture.window("window-7508", "");
    super::super::windows::agent_window_account(window, "named".into()).unwrap();
    assert_eq!(account_of_window("window-7508").as_deref(), Some("named"));
}
