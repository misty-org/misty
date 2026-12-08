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
fn removing_a_project_says_whether_another_account_still_has_it() {
    let (_dir, store) = store();
    add_project(&store, "ana", "/shared").unwrap();
    add_project(&store, "lee", "/shared").unwrap();
    add_project(&store, "ana", "/mine").unwrap();
    assert!(remove_project(&store, "ana", "/shared").unwrap());
    assert!(!remove_project(&store, "ana", "/mine").unwrap());
    assert!(!is_linked(&store, "ana", Path::new("/shared")).unwrap());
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
fn forgetting_a_chat_drops_its_sessions_only() {
    let (_dir, store) = store();
    keep_session(&store, "ana", "c1", "codex", "/s/c1", "s1").unwrap();
    keep_session(&store, "ana", "c2", "codex", "/s/c2", "s2").unwrap();

    forget_chat(&store, "ana", "c1").unwrap();
    assert!(chat_session(&store, "ana", "c1").is_none());
    assert!(chat_session(&store, "ana", "c2").is_some());
}
