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
fn scratch_lives_beside_the_database() {
    let db = Store::at("/tmp/misty-home/data/misty.db");
    assert_eq!(
        scratch_for(&db, "chat1").unwrap(),
        PathBuf::from("/tmp/misty-home/threads/chat1/work")
    );
    assert!(is_scratch(
        &db,
        Path::new("/tmp/misty-home/threads/chat1/work/src")
    ));
    assert!(is_scratch(
        &db,
        Path::new("/tmp/misty-home/worktrees/prj_1/chat1")
    ));
    assert!(is_scratch(&db, Path::new("/tmp/misty-home/runs/run1")));
    assert!(!is_scratch(&db, Path::new("/tmp/misty-home/threads")));
    assert!(!is_scratch(&db, Path::new("/tmp/misty-home/data")));
}

fn data_store() -> (tempfile::TempDir, PathBuf, Store) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let db = Store::at(root.join("data/misty.db"));
    (dir, root, db)
}

fn project(repo: &str) -> super::super::project_clones::ChatProject {
    super::super::project_clones::ChatProject {
        space_id: "space".into(),
        project_id: "prj_1".into(),
        repo: repo.into(),
        key: "WEB".into(),
        name: "Website".into(),
        task: "WEB-1".into(),
    }
}

#[test]
fn a_run_with_no_chat_gets_a_folder_of_its_own_that_ends_with_it() {
    let (_dir, root, db) = data_store();
    let folder = for_run(&db, "ana", "", "run_1", "").unwrap();
    assert_eq!(folder, root.join("runs/run_1"));
    assert!(folder.is_dir());
    assert!(is_scratch(&db, &folder));
    assert!(for_run(&db, "ana", "", "../escape", "").is_err());
    end_run(&db, "run_1");
    assert!(!folder.exists());
    end_run(&db, "../escape");
    end_run(&db, "never-made");
}

#[test]
fn a_chat_without_a_project_works_in_its_scratch_folder() {
    let (_dir, root, db) = data_store();
    assert_eq!(current(&db, "ana", "chat1"), None);
    let folder = for_run(&db, "ana", "chat1", "run_1", "").unwrap();
    assert_eq!(folder, root.join("threads/chat1/work"));
    assert!(folder.is_dir());
    assert_eq!(
        store::chat_folder(&db, "ana", "chat1"),
        Some((folder.to_string_lossy().into_owned(), SCRATCH.to_string()))
    );
    assert_eq!(current(&db, "ana", "chat1"), Some(folder.clone()));
    let waiting = waiting_folder(&db, "chat1");
    assert_eq!(waiting.kind, SCRATCH);
    assert_eq!(waiting.path, folder.to_string_lossy());
    assert_eq!(waiting_folder(&db, "other").path, "");
    assert!(for_run(&db, "ana", "bad id", "run", "").is_err());
}

#[test]
fn a_linked_project_folder_is_used_and_remembered() {
    let (_dir, root, db) = data_store();
    let work = root.join("work/app");
    std::fs::create_dir_all(&work).unwrap();
    let named = work.to_string_lossy().into_owned();
    let unlinked = for_run(&db, "ana", "chat2", "run", &named).unwrap();
    assert_eq!(unlinked, root.join("threads/chat2/work"));

    store::add_project(&db, "ana", &named).unwrap();
    store::forget_chat(&db, "ana", "chat2").unwrap();
    assert_eq!(for_run(&db, "ana", "chat2", "run", &named).unwrap(), work);
    assert_eq!(
        store::chat_folder(&db, "ana", "chat2"),
        Some((named.clone(), PROJECT.to_string()))
    );
    assert_eq!(for_run(&db, "ana", "chat2", "run", "").unwrap(), work);
    assert_eq!(current(&db, "ana", "chat2"), Some(work.clone()));
    assert!(usable_project(&db, "ana", &work));
    assert!(!usable_project(&db, "lee", &work));
    assert!(!usable_project(
        &db,
        "ana",
        &root.join("threads/chat2/work")
    ));

    std::fs::remove_dir_all(&work).unwrap();
    assert_eq!(
        for_run(&db, "ana", "chat2", "run", "").unwrap(),
        root.join("threads/chat2/work")
    );
}

#[test]
fn a_project_chat_waits_for_its_worktree() {
    let (_dir, root, db) = data_store();
    super::super::project_clones::set_chat_project(&db, "ana", "chat3", &project("org/site"))
        .unwrap();
    let error = for_run(&db, "ana", "chat3", "run", "").unwrap_err();
    assert!(error.contains("no worktree yet"), "{error}");
    assert_eq!(current(&db, "ana", "chat3"), None);
    let pending = repo_folder(&db, "ana", "chat3").unwrap();
    assert_eq!((pending.path.as_str(), pending.kind.as_str()), ("", REPO));
    let worktree = root.join("worktrees/prj_1/chat3");
    std::fs::create_dir_all(&worktree).unwrap();
    assert_eq!(current(&db, "ana", "chat3"), Some(worktree.clone()));
    assert_eq!(
        repo_folder(&db, "ana", "chat3").unwrap().path,
        worktree.to_string_lossy()
    );
    assert!(repo_folder(&db, "ana", "chat4").is_none());
}

#[tokio::test]
async fn forgetting_a_chat_clears_its_folders_and_rows() {
    let (_dir, root, db) = data_store();
    let scratch = for_run(&db, "ana", "chat5", "run", "").unwrap();
    std::fs::write(scratch.join("notes.txt"), "x").unwrap();
    let old = root.join("chats/chat5");
    std::fs::create_dir_all(&old).unwrap();
    forget_chat(&db, "ana", "chat5").unwrap();
    assert!(!root.join("threads/chat5").exists());
    assert!(!old.exists());
    assert_eq!(store::chat_folder(&db, "ana", "chat5"), None);
    assert!(forget_chat(&db, "ana", "../x").is_err());
}

#[test]
fn scratch_usage_counts_every_byte_under_the_scratch_roots() {
    let (_dir, root, db) = data_store();
    let one = for_run(&db, "ana", "chat6", "run", "").unwrap();
    std::fs::create_dir_all(one.join("deep/er")).unwrap();
    std::fs::write(one.join("a.txt"), "12345").unwrap();
    std::fs::write(one.join("deep/er/b.txt"), "123").unwrap();
    std::fs::create_dir_all(root.join("chats/oldchat")).unwrap();
    std::fs::write(root.join("chats/oldchat/c.txt"), "12").unwrap();
    std::fs::create_dir_all(root.join("chats/.hidden")).unwrap();
    std::fs::write(root.join("chats/stray.txt"), "1").unwrap();
    let mut names: Vec<String> = scratch_folders(&db)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    names.sort();
    assert_eq!(names, ["chat6", "oldchat"]);
    assert_eq!(folder_bytes(&root.join("threads/chat6")), 8);
    assert_eq!(folder_bytes(&root.join("nothing")), 0);
}
