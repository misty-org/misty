use serde_json::json;

use super::*;
use crate::agents::run_control::step_pictures::tests::Fixture;

fn settle() {
    let (sender, receiver) = std::sync::mpsc::channel();
    in_order(move || {
        let _ = sender.send(());
    });
    receiver
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
}

fn begin(store: &Store, run: &str, account: &str, chat: &str, at: i64) {
    let connection = store.connect().unwrap();
    record_start(
        &connection,
        run,
        &json!({ "account": account, "conversation_id": chat, "engine": { "id": "codex" } }),
        at,
    )
    .unwrap();
}

#[tokio::test]
async fn only_a_profile_window_reads_the_timeline() {
    let fixture = Fixture::new();
    let result = agent_run_timeline(
        fixture.handle(),
        fixture.window("settings", ""),
        vec!["c".into()],
        None,
    )
    .await;
    assert_eq!(
        result.unwrap_err(),
        "Only a profile's window can read the timeline."
    );
}

#[tokio::test]
async fn the_timeline_lists_this_accounts_runs_in_the_asked_chats() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let later = now_ms() + 60_000;
    begin(&store, "tl-old", "me", "chat-a", now_ms() - 60_000);
    begin(&store, "tl-new", "me", "chat-a", later);
    begin(&store, "tl-other-chat", "me", "chat-b", later);
    begin(&store, "tl-theirs", "them", "chat-a", later);
    session_started();
    let window = fixture.window("window-7301", "me");
    let found = agent_run_timeline(
        fixture.handle(),
        window.clone(),
        vec!["chat-a".into()],
        None,
    )
    .await
    .unwrap();
    let runs: Vec<(&str, &str, &str)> = found
        .iter()
        .map(|row| (row.run_id.as_str(), row.state.as_str(), row.engine.as_str()))
        .collect();
    assert_eq!(
        runs,
        [
            ("tl-new", "running", "codex"),
            ("tl-old", "canceled", "codex")
        ]
    );
    let one = agent_run_timeline(
        fixture.handle(),
        window.clone(),
        vec!["chat-a".into()],
        Some(1),
    )
    .await
    .unwrap();
    assert_eq!(one.len(), 1);
    assert!(
        agent_run_timeline(fixture.handle(), window, Vec::new(), None)
            .await
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_started_run_is_recorded_in_order_and_old_pictures_are_pruned() {
    let fixture = Fixture::new();
    let base = fixture.pictures();
    std::fs::create_dir_all(base.join("stray-run")).unwrap();
    note_start(
        fixture.app.handle(),
        "note-child",
        &json!({ "account": "me", "conversation_id": "note-chat", "parent_run_id": "note-root" }),
    );
    settle();
    assert!(base.join("stray-run").exists());
    note_start(
        fixture.app.handle(),
        "note-root",
        &json!({ "account": "me", "conversation_id": "note-chat" }),
    );
    settle();
    assert!(!base.join("stray-run").exists());
    let connection = fixture.store().connect().unwrap();
    let found = rows(&connection, "me", &["note-chat".into()], 10).unwrap();
    assert_eq!(
        found
            .iter()
            .map(|row| row.run_id.as_str())
            .collect::<Vec<_>>(),
        ["note-root"]
    );
    let (root, nested) = super::super::run_steps::root_of(&connection, "note-child").unwrap();
    assert_eq!((root.as_str(), nested), ("note-root", true));
}

#[test]
fn before_misty_starts_a_run_is_not_recorded() {
    let fixture = Fixture::bare();
    note_start(
        fixture.app.handle(),
        "never",
        &json!({ "account": "me", "conversation_id": "c" }),
    );
    settle();
    assert!(store_if_ready(fixture.app.handle()).is_none());
}
