use super::*;

#[test]
fn ids_never_climb_out() {
    assert!(folder_name("conv_123-abc").is_ok());
    for bad in ["", "..", "a/b", "a\\b", ".hidden", "with space"] {
        assert!(folder_name(bad).is_err(), "{bad}");
    }
    assert!(folder_name(&"x".repeat(129)).is_err());
}

#[test]
fn scratch_roots_live_beside_the_database() {
    let db = Store::at("/tmp/misty-home/data/misty.db");
    assert!(is_scratch(
        &db,
        Path::new("/tmp/misty-home/threads/chat1/work/src")
    ));
    assert!(is_scratch(&db, Path::new("/tmp/misty-home/runs/run1")));
    assert!(is_scratch(
        &db,
        Path::new("/tmp/misty-home/chats/chat1/outputs")
    ));
    assert!(!is_scratch(
        &db,
        Path::new("/tmp/misty-home/worktrees/prj_1/chat1")
    ));
    assert!(!is_scratch(&db, Path::new("/tmp/misty-home/threads")));
    assert!(!is_scratch(&db, Path::new("/tmp/misty-home/chats")));
    assert!(!is_scratch(&db, Path::new("/tmp/misty-home/data")));
}

fn data_store() -> (tempfile::TempDir, PathBuf, Store) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let db = Store::at(root.join("data/misty.db"));
    (dir, root, db)
}

fn record_chat(db: &Store, conversation: &str, agent: &str, updated: i64) {
    db.connect()
        .unwrap()
        .execute(
            "INSERT INTO agent_chats (account, kind, id, document, updated_at)
             VALUES ('ana', 'conversation', ?1, json_object('agentId', ?2), ?3)",
            params![conversation, agent, updated],
        )
        .unwrap();
}

fn record_agent(db: &Store, agent: &str, project: &str) {
    db.connect()
        .unwrap()
        .execute(
            "INSERT INTO agent_chats (account, kind, id, document, updated_at)
             VALUES ('ana', 'agent', ?1, json_object('id', ?1, 'project_id', ?2), 0)",
            params![agent, project],
        )
        .unwrap();
}

#[test]
fn a_run_with_no_chat_gets_a_folder_of_its_own_that_ends_with_it() {
    let (_dir, root, db) = data_store();
    let folder = for_run(&db, "ana", "", "", "run_1").unwrap();
    assert_eq!(folder, root.join("runs/run_1"));
    assert!(folder.join(OUTPUTS).is_dir());
    assert!(is_scratch(&db, &folder));
    assert!(for_run(&db, "ana", "", "", "../escape").is_err());
    end_run(&db, "run_1");
    assert!(!folder.exists());
    end_run(&db, "../escape");
    end_run(&db, "never-made");
}

#[test]
fn every_chat_works_in_a_folder_of_its_own_made_on_its_first_run() {
    let (_dir, root, db) = data_store();
    assert_eq!(current(&db, "chat1"), None);
    let folder = for_run(&db, "ana", "chat1", "", "run_1").unwrap();
    assert_eq!(folder, root.join("chats/chat1"));
    assert!(outputs_of(&folder).is_dir());
    assert_eq!(current(&db, "chat1"), Some(folder.clone()));
    assert_eq!(for_run(&db, "ana", "chat1", "", "run_2").unwrap(), folder);
    assert_eq!(chat_of_folder(&db, &folder).as_deref(), Some("chat1"));
    assert_eq!(chat_of_folder(&db, &folder.join(OUTPUTS)), None);
    assert_eq!(chat_of_folder(&db, &root.join("runs/run_1")), None);
    assert!(for_run(&db, "ana", "../x", "", "run_3").is_err());
}

#[test]
fn an_agents_run_with_no_chat_uses_its_last_chat_folder_with_the_asker() {
    let (_dir, root, db) = data_store();
    record_chat(&db, "chat_old", "juno", 1);
    record_chat(&db, "chat_new", "juno", 2);
    record_chat(&db, "chat_never_ran", "juno", 3);
    working_folder(&db, "chat_old").unwrap();
    let newest = working_folder(&db, "chat_new").unwrap();
    assert_eq!(for_run(&db, "ana", "", "juno", "run_a").unwrap(), newest);
    assert_eq!(
        for_run(&db, "ana", "", "milo", "run_b").unwrap(),
        root.join("runs/run_b")
    );
}

#[test]
fn a_chats_project_is_its_agents_project() {
    let (_dir, _root, db) = data_store();
    record_chat(&db, "chat1", "juno", 1);
    record_chat(&db, "chat2", "milo", 1);
    record_agent(&db, "juno", "prj_1");
    record_agent(&db, "milo", "");
    assert_eq!(project_of(&db, "ana", "chat1").as_deref(), Some("prj_1"));
    assert_eq!(project_of(&db, "ana", "chat2"), None);
    assert_eq!(project_of(&db, "ana", "nobody"), None);
    assert_eq!(project_of(&db, "lee", "chat1"), None);
}

#[test]
fn a_thread_starts_from_a_copy_of_its_chat_and_carries_its_artifact_links() {
    let (_dir, _root, db) = data_store();
    let chat = working_folder(&db, "chat3").unwrap();
    std::fs::write(outputs_of(&chat).join("deck.pdf"), b"pdf").unwrap();
    let link = crate::artifacts::outputs::Link {
        space: "sp".into(),
        id: "art_1".into(),
        version: 2,
    };
    crate::artifacts::outputs::remember(&db, "ana", "chat3", "deck.pdf", &link).unwrap();
    let thread = start_thread(&db, "ana", "chat3", "thread3").unwrap();
    assert_ne!(thread, chat);
    assert_eq!(
        std::fs::read(outputs_of(&thread).join("deck.pdf")).unwrap(),
        b"pdf"
    );
    assert_eq!(
        crate::artifacts::outputs::link_of(&db, "ana", "thread3", "deck.pdf"),
        Some(link)
    );
    let fresh = start_thread(&db, "ana", "nobody", "thread4").unwrap();
    assert!(outputs_of(&fresh).is_dir());
    assert_eq!(std::fs::read_dir(outputs_of(&fresh)).unwrap().count(), 0);
    assert!(start_thread(&db, "ana", "chat3", "../x").is_err());
}

#[tokio::test]
async fn forgetting_a_chat_clears_its_folders_and_rows() {
    let (_dir, root, db) = data_store();
    let thread = root.join("threads/chat5/turns");
    std::fs::create_dir_all(&thread).unwrap();
    let folder = working_folder(&db, "chat5").unwrap();
    let link = crate::artifacts::outputs::Link {
        space: "sp".into(),
        id: "art_1".into(),
        version: 1,
    };
    crate::artifacts::outputs::remember(&db, "ana", "chat5", "a.md", &link).unwrap();
    forget_chat(&db, "ana", "chat5").unwrap();
    assert!(!root.join("threads/chat5").exists());
    assert!(!folder.exists());
    assert_eq!(
        crate::artifacts::outputs::link_of(&db, "ana", "chat5", "a.md"),
        None
    );
    assert!(forget_chat(&db, "ana", "../x").is_err());
}
