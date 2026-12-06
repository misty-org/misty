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
    assert!(!is_scratch(&db, Path::new("/tmp/misty-home/worktrees/prj_1/chat1")));
    assert!(!is_scratch(&db, Path::new("/tmp/misty-home/threads")));
    assert!(!is_scratch(&db, Path::new("/tmp/misty-home/data")));
}

fn data_store() -> (tempfile::TempDir, PathBuf, Store) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let db = Store::at(root.join("data/misty.db"));
    (dir, root, db)
}

fn repo_on(folder: &Path, branch: &str) {
    let repo = git2::Repository::init(folder).unwrap();
    let signature = git2::Signature::now("Ana", "ana@example.com").unwrap();
    let tree = repo.find_tree(repo.index().unwrap().write_tree().unwrap()).unwrap();
    let commit = repo
        .commit(Some("HEAD"), &signature, &signature, "start", &tree, &[])
        .unwrap();
    let commit = repo.find_commit(commit).unwrap();
    repo.branch(branch, &commit, true).unwrap();
    repo.set_head(&format!("refs/heads/{branch}")).unwrap();
}

fn record_branch(db: &Store, conversation: &str, folder: &Path) {
    db.connect()
        .unwrap()
        .execute(
            "INSERT INTO project_chat_branches (account, conversation, project_id, branch, mode, folder)
             VALUES ('ana', ?1, 'p1', 'ana/b1', 'direct', ?2)",
            params![conversation, folder.to_string_lossy()],
        )
        .unwrap();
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

#[test]
fn a_run_with_no_chat_gets_a_folder_of_its_own_that_ends_with_it() {
    let (_dir, root, db) = data_store();
    let folder = for_run(&db, "ana", "", "", "run_1").unwrap();
    assert_eq!(folder, root.join("runs/run_1"));
    assert!(folder.is_dir());
    assert!(is_scratch(&db, &folder));
    assert!(for_run(&db, "ana", "", "", "../escape").is_err());
    end_run(&db, "run_1");
    assert!(!folder.exists());
    end_run(&db, "../escape");
    end_run(&db, "never-made");
}

#[test]
fn a_chat_without_a_branch_is_asked_to_pick_one() {
    let (_dir, _root, db) = data_store();
    assert_eq!(current(&db, "ana", "chat1"), None);
    let error = for_run(&db, "ana", "chat1", "", "run_1").unwrap_err();
    assert_eq!(error, NO_BRANCH);
}

#[test]
fn a_chat_works_in_its_branch_folder() {
    let (_dir, root, db) = data_store();
    let clone = root.join("clones/p1");
    std::fs::create_dir_all(&clone).unwrap();
    repo_on(&clone, "ana/b1");
    record_branch(&db, "chat2", &clone);
    assert_eq!(current(&db, "ana", "chat2"), Some(clone.clone()));
    assert_eq!(for_run(&db, "ana", "chat2", "", "run").unwrap(), clone);
    assert_eq!(current(&db, "lee", "chat2"), None);
}

#[test]
fn a_side_thread_shares_its_chats_branch() {
    let (_dir, root, db) = data_store();
    let clone = root.join("clones/p1");
    std::fs::create_dir_all(&clone).unwrap();
    record_branch(&db, "chat3", &clone);
    assert!(share_branch(&db, "ana", "chat3", "thread3").unwrap());
    assert_eq!(current(&db, "ana", "thread3"), Some(clone));
    assert!(!share_branch(&db, "ana", "nobody", "thread4").unwrap());
    assert!(share_branch(&db, "ana", "chat3", "../x").is_err());
}

#[test]
fn an_agents_run_with_no_chat_uses_its_last_branch_with_the_asker() {
    let (_dir, root, db) = data_store();
    let old = root.join("clones/old");
    let new = root.join("clones/new");
    for folder in [&old, &new] {
        std::fs::create_dir_all(folder).unwrap();
        repo_on(folder, "ana/b1");
    }
    record_chat(&db, "chat_old", "juno", 1);
    record_chat(&db, "chat_new", "juno", 2);
    record_branch(&db, "chat_old", &old);
    record_branch(&db, "chat_new", &new);
    assert_eq!(for_run(&db, "ana", "", "juno", "run_a").unwrap(), new);
    assert_eq!(
        for_run(&db, "ana", "", "milo", "run_b").unwrap(),
        root.join("runs/run_b")
    );
}

#[tokio::test]
async fn forgetting_a_chat_clears_its_folders_and_rows() {
    let (_dir, root, db) = data_store();
    let thread = root.join("threads/chat5/turns");
    std::fs::create_dir_all(&thread).unwrap();
    let old = root.join("chats/chat5");
    std::fs::create_dir_all(&old).unwrap();
    record_branch(&db, "chat5", &root.join("clones/p1"));
    forget_chat(&db, "ana", "chat5").unwrap();
    assert!(!root.join("threads/chat5").exists());
    assert!(!old.exists());
    assert!(crate::project_repo::branches::chat_branch(&db, "ana", "chat5").is_none());
    assert!(forget_chat(&db, "ana", "../x").is_err());
}

#[test]
fn scratch_usage_counts_every_byte_under_the_scratch_roots() {
    let (_dir, root, db) = data_store();
    let one = root.join("threads/chat6/work");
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
