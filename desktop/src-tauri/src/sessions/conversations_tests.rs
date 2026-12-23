use super::*;

fn store() -> (tempfile::TempDir, Store) {
    let directory = tempfile::tempdir().unwrap();
    let store = Store::at(directory.path().join("misty.db"));
    (directory, store)
}

fn about(id: &str) -> Conversation {
    Conversation {
        id: id.into(),
        workspace_id: "w1".into(),
        engine_id: "claude".into(),
        title: "Fix tests".into(),
        folder: "/Users/sam/app".into(),
    }
}

fn turn(n: i64, state: &str, text: &str) -> Turn {
    Turn {
        id: format!("run_{n:02}"),
        state: state.into(),
        started_at: n,
        document: format!(r#"{{"n":{n},"text":"{text}"}}"#),
    }
}

fn ids(unsent: &Unsent) -> Vec<&str> {
    unsent.turns.iter().map(|turn| turn.id.as_str()).collect()
}

fn mark_sent(store: &Store, batch: &Unsent) {
    let turns: Vec<_> = batch
        .turns
        .iter()
        .map(|turn| SentTurn {
            id: turn.id.clone(),
            change: turn.change,
        })
        .collect();
    sent(
        store,
        "me",
        &batch.conversation,
        batch.revision + 1,
        "told",
        &turns,
    )
    .unwrap();
}

#[test]
fn turns_come_back_in_pages_oldest_first() {
    let (_directory, store) = store();
    let turns: Vec<_> = (1..=32).map(|n| turn(n, "completed", "x")).collect();
    assert!(save(&store, "me", &about("c1"), &turns).unwrap());
    let newest = page(&store, "me", "c1", None).unwrap();
    assert_eq!((newest.turns.len(), newest.has_older), (30, true));
    assert!(newest.turns[0].contains("\"n\":3,") && newest.turns[29].contains("\"n\":32,"));
    let older = page(&store, "me", "c1", Some("run_03")).unwrap();
    assert_eq!((older.turns.len(), older.has_older), (2, false));
    assert!(page(&store, "someone else", "c1", None)
        .unwrap()
        .turns
        .is_empty());
}

#[test]
fn a_turn_is_sent_once_and_again_only_after_it_changes() {
    let (_directory, store) = store();
    save(
        &store,
        "me",
        &about("c1"),
        &[
            turn(1, "completed", "in /Users/sam/app/a.ts"),
            turn(2, "running", "x"),
        ],
    )
    .unwrap();
    let first = unsent(&store, "me").unwrap().unwrap();
    assert_eq!(ids(&first), ["run_01", "run_02"]);
    assert_eq!(
        first.turns[0].document.as_deref(),
        Some(r#"{"n":1,"text":"in ./a.ts"}"#)
    );
    assert_eq!(first.open_turn.as_deref(), Some("run_02"));
    assert_eq!((first.revision, first.sent_as.as_str()), (0, ""));

    // The agent goes on while the first copy is on its way.
    save(&store, "me", &about("c1"), &[turn(2, "completed", "y")]).unwrap();
    mark_sent(&store, &first);
    let second = unsent(&store, "me").unwrap().unwrap();
    assert_eq!(ids(&second), ["run_02"]);
    assert_eq!(
        (second.revision, second.sent_as.as_str(), second.open_turn),
        (1, "told", None)
    );
    let second = unsent(&store, "me").unwrap().unwrap();
    mark_sent(&store, &second);
    save(&store, "me", &about("c1"), &[turn(2, "completed", "y")]).unwrap();
    assert!(unsent(&store, "me").unwrap().is_none());
}

#[test]
fn turns_follow_a_conversation_to_its_lasting_id() {
    let (_directory, store) = store();
    save(
        &store,
        "me",
        &about("workspace:w1:pty"),
        &[turn(1, "running", "x")],
    )
    .unwrap();
    mark_sent(&store, &unsent(&store, "me").unwrap().unwrap());
    move_to(&store, "me", "workspace:w1:pty", "sess_1").unwrap();
    assert!(page(&store, "me", "workspace:w1:pty", None)
        .unwrap()
        .turns
        .is_empty());
    let moved = unsent(&store, "me").unwrap().unwrap();
    assert_eq!((moved.conversation.as_str(), moved.revision), ("sess_1", 0));

    save(
        &store,
        "me",
        &about("workspace:w1:pty"),
        &[turn(2, "running", "x")],
    )
    .unwrap();
    move_to(&store, "me", "workspace:w1:pty", "sess_1").unwrap();
    assert_eq!(page(&store, "me", "sess_1", None).unwrap().turns.len(), 2);
    move_to(&store, "me", "never saved", "sess_2").unwrap();
}

#[test]
fn a_deleted_conversation_does_not_come_back() {
    let (_directory, store) = store();
    save(&store, "me", &about("c1"), &[turn(1, "running", "x")]).unwrap();
    assert_eq!(unfinished(&store, "me").unwrap().len(), 1);
    assert!(sent_conversations(&store, "me").unwrap().is_empty());
    mark_sent(&store, &unsent(&store, "me").unwrap().unwrap());
    forget(&store, "me", "c1").unwrap();
    let known = sent_conversations(&store, "me").unwrap();
    assert_eq!((known[0].id.as_str(), known[0].forgotten), ("c1", true));
    assert!(!save(&store, "me", &about("c1"), &[turn(1, "completed", "x")]).unwrap());
    assert!(page(&store, "me", "c1", None).unwrap().turns.is_empty());
    assert!(unsent(&store, "me").unwrap().is_none());
    assert!(unfinished(&store, "me").unwrap().is_empty());
}
