use misty_core::project::run_snapshots::Record;
use serde_json::json;

use super::*;
use crate::agents::run_control::step_pictures::tests::Fixture;

fn folder_with(text: &str) -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("a.txt"), text).unwrap();
    folder
}

#[test]
fn a_turn_keeps_its_first_snapshot_and_then_its_last() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder_with("one");
    begin_record(
        root.path(),
        "turn-1".into(),
        "me".into(),
        "c1".into(),
        folder.path(),
    );
    let started = snapshots::read_record(root.path(), "turn-1").unwrap();
    assert_eq!(
        (started.account.as_str(), started.conversation.as_str()),
        ("me", "c1")
    );
    assert!(started.before.is_some() && started.after.is_none());
    begin_record(
        root.path(),
        "turn-1".into(),
        "other".into(),
        "c2".into(),
        folder.path(),
    );
    assert_eq!(
        snapshots::read_record(root.path(), "turn-1").unwrap(),
        started
    );
    std::fs::write(folder.path().join("a.txt"), "two").unwrap();
    finish_record(root.path(), "turn-1");
    let ended = snapshots::read_record(root.path(), "turn-1").unwrap();
    assert!(ended.after.is_some());
    assert_ne!(ended.after, ended.before);
    std::fs::write(folder.path().join("a.txt"), "three").unwrap();
    finish_record(root.path(), "turn-1");
    assert_eq!(
        snapshots::read_record(root.path(), "turn-1").unwrap(),
        ended
    );
}

#[test]
fn a_turn_without_a_first_snapshot_is_never_finished() {
    let root = tempfile::tempdir().unwrap();
    let folder = folder_with("one");
    snapshots::write_record(
        root.path(),
        &Record {
            run_id: "no-before".into(),
            account: "me".into(),
            conversation: "c".into(),
            folder: folder.path().to_string_lossy().into_owned(),
            before: None,
            after: None,
            started_at: 0,
        },
    )
    .unwrap();
    finish_record(root.path(), "no-before");
    assert!(snapshots::read_record(root.path(), "no-before")
        .unwrap()
        .after
        .is_none());
    finish_record(root.path(), "never-started");
    assert!(snapshots::read_record(root.path(), "never-started").is_none());
}

#[test]
fn a_snapshot_needs_misty_running() {
    let bare = Fixture::bare();
    let folder = folder_with("one");
    assert_eq!(
        snapshot_of(bare.app.handle(), folder.path()).unwrap_err(),
        "Misty isn't ready yet."
    );
    let fixture = Fixture::new();
    let (root, id) = snapshot_of(fixture.app.handle(), folder.path()).unwrap();
    assert!(root.ends_with("turn-snapshots"));
    assert!(snapshot_repository(&root, folder.path())
        .unwrap()
        .find_tree(id)
        .is_ok());
}

#[tokio::test]
async fn only_a_chats_run_with_a_folder_that_may_write_is_snapshotted() {
    let fixture = Fixture::new();
    let app = fixture.handle();
    let root = root(&app).unwrap();
    before_run(
        &app,
        "sub-run",
        &json!({ "account": "me", "conversation_id": "c", "parent_run_id": "top" }),
    )
    .await;
    before_run(&app, "no-chat", &json!({ "account": "me" })).await;
    before_run(
        &app,
        "no-folder",
        &json!({ "account": "me", "conversation_id": "c" }),
    )
    .await;
    for run in ["sub-run", "no-chat", "no-folder"] {
        assert!(snapshots::read_record(&root, run).is_none(), "{run}");
    }
    let bare = Fixture::bare();
    before_run(
        &bare.handle(),
        "not-ready",
        &json!({ "account": "me", "conversation_id": "c" }),
    )
    .await;
}

#[test]
fn only_a_finished_run_takes_its_last_snapshot() {
    let fixture = Fixture::new();
    let app = fixture.handle();
    let root = root(&app).unwrap();
    let folder = folder_with("one");
    begin_record(
        &root,
        "still-going".into(),
        "me".into(),
        "c".into(),
        folder.path(),
    );
    for kind in ["tool.completed", "approval.required"] {
        after_run(&app, "still-going", &json!({ "type": kind }));
    }
    assert!(snapshots::read_record(&root, "still-going")
        .unwrap()
        .after
        .is_none());
    after_run(
        &Fixture::bare().handle(),
        "still-going",
        &json!({ "type": "invocation.completed" }),
    );
}
