use super::*;

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::at(dir.path().join("misty.db"));
    (dir, store)
}

#[test]
fn within_means_the_root_itself_or_below_it() {
    assert!(within(Path::new("/a/b/c"), Path::new("/a/b")));
    assert!(within(Path::new("/a/b"), Path::new("/a/b")));
    assert!(!within(Path::new("/a/bc"), Path::new("/a/b")));
    assert!(!within(Path::new("/a"), Path::new("/a/b")));
}

#[test]
fn projects_are_kept_per_account_most_recent_first() {
    let (_dir, store) = store();
    add_project(&store, "ana", "/work/one").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(3));
    add_project(&store, "ana", "/work/two").unwrap();
    add_project(&store, "lee", "/work/one").unwrap();

    let listed: Vec<String> = projects(&store, "ana")
        .unwrap()
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    assert_eq!(listed, ["/work/two", "/work/one"]);

    std::thread::sleep(std::time::Duration::from_millis(3));
    add_project(&store, "ana", "/work/one").unwrap();
    assert_eq!(projects(&store, "ana").unwrap()[0].0, "/work/one");
    assert_eq!(projects(&store, "ana").unwrap().len(), 2);

    let mut every = all_folders(&store).unwrap();
    every.sort();
    assert_eq!(
        every,
        [PathBuf::from("/work/one"), PathBuf::from("/work/two")]
    );
}

#[test]
fn removing_a_project_says_whether_another_account_still_has_it() {
    let (_dir, store) = store();
    add_project(&store, "ana", "/shared").unwrap();
    add_project(&store, "lee", "/shared").unwrap();
    add_project(&store, "ana", "/mine").unwrap();
    assert!(remove_project(&store, "ana", "/shared").unwrap());
    assert!(!remove_project(&store, "ana", "/mine").unwrap());
    assert!(projects(&store, "ana").unwrap().is_empty());
}

#[test]
fn a_folder_is_linked_inside_one_of_the_accounts_projects() {
    let (_dir, store) = store();
    add_project(&store, "ana", "/work/app").unwrap();
    assert!(is_linked(&store, "ana", Path::new("/work/app/src")).unwrap());
    assert!(is_linked(&store, "ana", Path::new("/work/app")).unwrap());
    assert!(!is_linked(&store, "ana", Path::new("/work/apple")).unwrap());
    assert!(!is_linked(&store, "lee", Path::new("/work/app/src")).unwrap());
}

#[test]
fn chat_folders_are_set_replaced_listed_and_dropped_by_kind() {
    let (_dir, store) = store();
    assert!(chat_folder(&store, "ana", "c1").is_none());
    set_chat_folder(&store, "ana", "c1", "/scratch/c1", "scratch").unwrap();
    set_chat_folder(&store, "ana", "c2", "/work/app", "project").unwrap();
    set_chat_folder(&store, "lee", "c3", "/scratch/c3", "scratch").unwrap();
    assert_eq!(
        chat_folder(&store, "ana", "c1"),
        Some(("/scratch/c1".into(), "scratch".into()))
    );

    let mut scratch = scratch_chats(&store).unwrap();
    scratch.sort();
    assert_eq!(
        scratch,
        [("ana".into(), "c1".into()), ("lee".into(), "c3".into())]
    );
    assert_eq!(
        project_chats(&store, "ana").unwrap(),
        [("c2".to_string(), "/work/app".to_string())]
    );

    set_chat_folder(&store, "ana", "c1", "/work/app", "project").unwrap();
    assert_eq!(project_chats(&store, "ana").unwrap().len(), 2);

    drop_chat_folder(&store, "ana", "c1", "scratch").unwrap();
    assert!(chat_folder(&store, "ana", "c1").is_some());
    drop_chat_folder(&store, "ana", "c1", "project").unwrap();
    assert!(chat_folder(&store, "ana", "c1").is_none());
}

#[test]
fn the_projects_home_is_one_path_per_account() {
    let (_dir, store) = store();
    assert!(projects_home(&store, "ana").is_none());
    set_projects_home(&store, "ana", "/home/ana/code").unwrap();
    set_projects_home(&store, "ana", "/home/ana/src").unwrap();
    assert_eq!(
        projects_home(&store, "ana").as_deref(),
        Some("/home/ana/src")
    );
    assert!(projects_home(&store, "lee").is_none());
}

#[test]
fn sessions_are_kept_per_engine_and_matched_by_folder() {
    let (_dir, store) = store();
    keep_session(&store, "ana", "c1", "codex", "/a", "s-codex").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(3));
    keep_session(&store, "ana", "c1", "claude", "/a", "s-claude").unwrap();

    assert_eq!(
        session(&store, "ana", "c1", "codex", "/a").as_deref(),
        Some("s-codex")
    );
    assert!(session(&store, "ana", "c1", "codex", "/b").is_none());
    assert_eq!(
        chat_session(&store, "ana", "c1"),
        Some(("claude".into(), "s-claude".into()))
    );

    keep_session(&store, "ana", "c1", "codex", "/b", "s-codex-2").unwrap();
    assert!(session(&store, "ana", "c1", "codex", "/a").is_none());
    assert_eq!(
        session(&store, "ana", "c1", "codex", "/b").as_deref(),
        Some("s-codex-2")
    );

    forget_session(&store, "ana", "c1").unwrap();
    assert!(chat_session(&store, "ana", "c1").is_none());
}

#[test]
fn forgetting_a_chat_drops_its_folder_and_sessions_only() {
    let (_dir, store) = store();
    set_chat_folder(&store, "ana", "c1", "/s/c1", "scratch").unwrap();
    set_chat_folder(&store, "ana", "c2", "/s/c2", "scratch").unwrap();
    keep_session(&store, "ana", "c1", "codex", "/s/c1", "s1").unwrap();
    keep_session(&store, "ana", "c2", "codex", "/s/c2", "s2").unwrap();

    forget_chat(&store, "ana", "c1").unwrap();
    assert!(chat_folder(&store, "ana", "c1").is_none());
    assert!(chat_session(&store, "ana", "c1").is_none());
    assert!(chat_folder(&store, "ana", "c2").is_some());
    assert!(chat_session(&store, "ana", "c2").is_some());
}

#[test]
fn chat_ids_are_the_saved_conversations() {
    let (_dir, store) = store();
    let connection = store.connect().unwrap();
    for (kind, id) in [
        ("conversation", "c1"),
        ("conversation", "c2"),
        ("draft", "d1"),
    ] {
        connection
            .execute(
                "INSERT INTO agent_chats (account, kind, id, document, updated_at)
                 VALUES ('ana', ?1, ?2, '{}', 0)",
                [kind, id],
            )
            .unwrap();
    }
    let ids = all_chat_ids(&store).unwrap();
    assert_eq!(ids.len(), 2);
    assert!(ids.contains("c1") && ids.contains("c2"));
}

#[test]
fn old_agent_folders_are_read_then_cleared() {
    let (_dir, store) = store();
    let connection = store.connect().unwrap();
    let columns: Vec<String> = connection
        .prepare("SELECT name FROM pragma_table_info('agent_folders')")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .flatten()
        .collect();
    let values: Vec<String> = columns
        .iter()
        .map(|column| match column.as_str() {
            "account" => "'ana'".into(),
            "path" => "'/old/agent'".into(),
            _ => "0".into(),
        })
        .collect();
    connection
        .execute(
            &format!(
                "INSERT INTO agent_folders ({}) VALUES ({})",
                columns.join(", "),
                values.join(", ")
            ),
            [],
        )
        .unwrap();
    assert_eq!(
        old_agent_folders(&store).unwrap(),
        [("ana".to_string(), "/old/agent".to_string())]
    );
    clear_old_agent_folders(&store).unwrap();
    assert!(old_agent_folders(&store).unwrap().is_empty());
}
