#![allow(clippy::disallowed_methods)]

use super::*;

fn data_store() -> (tempfile::TempDir, PathBuf, Store) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let db = Store::at(root.join("data/misty.db"));
    (dir, root, db)
}

fn project(repo: &str, name: &str) -> ChatProject {
    ChatProject {
        space_id: "space".into(),
        project_id: "prj_1".into(),
        repo: repo.into(),
        key: "WEB".into(),
        name: name.into(),
        task: String::new(),
    }
}

fn sh(folder: &Path, arguments: &[&str]) -> String {
    let output = std::process::Command::new(git_program().unwrap())
        .args(arguments)
        .current_dir(folder)
        .env("GIT_AUTHOR_NAME", "Tester")
        .env("GIT_AUTHOR_EMAIL", "tester@localhost")
        .env("GIT_COMMITTER_NAME", "Tester")
        .env("GIT_COMMITTER_EMAIL", "tester@localhost")
        .output()
        .unwrap();
    assert!(output.status.success(), "git {arguments:?}: {output:?}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn repository(at: &Path, commit: bool) {
    std::fs::create_dir_all(at).unwrap();
    sh(at, &["init", "--quiet", "-b", "trunk"]);
    sh(at, &["config", "commit.gpgsign", "false"]);
    if commit {
        std::fs::write(at.join("README.md"), "hello\n").unwrap();
        sh(at, &["add", "-A"]);
        sh(at, &["commit", "--quiet", "-m", "start"]);
    }
}

#[test]
fn a_chat_keeps_one_project_per_account() {
    let (_dir, _root, db) = data_store();
    assert!(chat_project(&db, "ana", "c1").is_none());
    set_chat_project(&db, "ana", "c1", &project("org/site", "Site")).unwrap();
    let mut changed = project("", "Docs");
    changed.task = "DOC-2".into();
    set_chat_project(&db, "ana", "c1", &changed).unwrap();
    let kept = chat_project(&db, "ana", "c1").unwrap();
    assert_eq!(
        (kept.repo.as_str(), kept.name.as_str(), kept.task.as_str()),
        ("", "Docs", "DOC-2")
    );
    assert!(chat_project(&db, "lee", "c1").is_none());
    drop_chat_project(&db, "ana", "c1").unwrap();
    assert!(chat_project(&db, "ana", "c1").is_none());
}

#[test]
fn clones_are_kept_per_account_space_and_project() {
    let (_dir, _root, db) = data_store();
    assert!(all_clones(&db).is_empty());
    set_clone(&db, "ana", "space", "prj_1", "/work/site").unwrap();
    set_clone(&db, "ana", "space", "prj_1", "/work/site2").unwrap();
    set_clone(&db, "lee", "space", "prj_1", "/work/site2").unwrap();
    assert_eq!(
        clone_path(&db, "ana", "space", "prj_1"),
        Some(PathBuf::from("/work/site2"))
    );
    assert_eq!(clone_path(&db, "ana", "other", "prj_1"), None);
    assert_eq!(all_clones(&db), [PathBuf::from("/work/site2")]);
}

#[test]
fn a_projects_name_falls_back_to_its_repository() {
    assert_eq!(label(&project("org/site", " Site ")), "Site");
    assert_eq!(label(&project("org/site", " ")), "org/site");
    assert_eq!(label(&project("", "")), "this Project");
    let (_dir, root, db) = data_store();
    assert_eq!(
        worktree_of(&db, "prj_1", "c1").unwrap(),
        root.join("worktrees/prj_1/c1")
    );
    assert!(worktree_of(&db, "../x", "c1").is_err());
    assert!(worktree_of(&db, "prj_1", "a/b").is_err());
    assert_eq!(worktree_root(&db), Some(root.join("worktrees")));
    assert!(safe_id("prj_1").is_ok());
    assert!(safe_id("").is_err());
}

#[test]
fn a_project_without_a_repository_works_in_the_picked_folder() {
    let (_dir, root, db) = data_store();
    let folder = root.join("my-docs");
    std::fs::create_dir_all(&folder).unwrap();
    set_chat_project(&db, "ana", "c1", &project("", "Docs")).unwrap();
    assert_eq!(thread_folder(&db, "ana", "c1"), None);
    set_clone(&db, "ana", "space", "prj_1", &folder.to_string_lossy()).unwrap();
    assert_eq!(thread_folder(&db, "ana", "c1"), Some(folder.clone()));
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    assert!(has_own_git(&folder));
    assert_eq!(thread_folder(&db, "ana", "c1"), None);
    set_chat_project(&db, "ana", "c2", &project("org/site", "Site")).unwrap();
    assert_eq!(thread_folder(&db, "ana", "c2"), None);
    assert_eq!(thread_folder(&db, "ana", "nobody"), None);
}

#[tokio::test]
async fn a_thread_waits_for_its_clone_or_folder() {
    let (_dir, root, db) = data_store();
    assert_eq!(thread_worktree(&db, "ana", "c0").await.unwrap(), None);
    set_chat_project(&db, "ana", "c1", &project("org/site", "Site")).unwrap();
    let error = thread_worktree(&db, "ana", "c1").await.unwrap_err();
    assert_eq!(error, "Choose where to keep the clone of org/site first.");
    set_chat_project(&db, "ana", "c2", &project("", "Docs")).unwrap();
    let error = thread_worktree(&db, "ana", "c2").await.unwrap_err();
    assert_eq!(error, "Choose Docs's folder on this computer first.");
    let folder = root.join("docs");
    std::fs::create_dir_all(&folder).unwrap();
    set_clone(&db, "ana", "space", "prj_1", &folder.to_string_lossy()).unwrap();
    assert_eq!(
        thread_worktree(&db, "ana", "c2").await.unwrap(),
        Some(folder)
    );
}

#[tokio::test]
async fn a_repository_thread_gets_its_own_branch_and_worktree() {
    if git_program().is_none() {
        return;
    }
    let (_dir, root, db) = data_store();
    let clone = root.join("clone");
    repository(&clone, true);
    set_chat_project(&db, "ana", "c1", &project("org/site", "Site")).unwrap();
    set_clone(&db, "ana", "space", "prj_1", &clone.to_string_lossy()).unwrap();

    let path = thread_worktree(&db, "ana", "c1").await.unwrap().unwrap();
    assert_eq!(path, root.join("worktrees/prj_1/c1"));
    assert!(path.join("README.md").is_file());
    assert_eq!(sh(&path, &["branch", "--show-current"]).trim(), "misty/c1");
    assert_eq!(thread_folder(&db, "ana", "c1"), Some(path.clone()));
    assert_eq!(
        thread_worktree(&db, "ana", "c1").await.unwrap(),
        Some(path.clone())
    );

    forget_thread(&db, "ana", "c1").await;
    assert!(!path.exists());
    assert!(chat_project(&db, "ana", "c1").is_none());
    assert!(sh(&clone, &["branch", "--list", "misty/c1"]).contains("misty/c1"));

    set_chat_project(&db, "ana", "c1", &project("org/site", "Site")).unwrap();
    let again = thread_worktree(&db, "ana", "c1").await.unwrap().unwrap();
    assert_eq!(sh(&again, &["branch", "--show-current"]).trim(), "misty/c1");

    set_chat_project(&db, "ana", "gone", &project("org/site", "Site")).unwrap();
    forget_thread(&db, "ana", "gone").await;
    assert!(chat_project(&db, "ana", "gone").is_none());
    forget_thread(&db, "ana", "never").await;
}

#[tokio::test]
async fn a_repository_with_no_commit_cannot_start_a_thread() {
    if git_program().is_none() {
        return;
    }
    let (_dir, root, db) = data_store();
    let clone = root.join("empty");
    repository(&clone, false);
    set_chat_project(&db, "ana", "c1", &project("org/site", "")).unwrap();
    set_clone(&db, "ana", "space", "prj_1", &clone.to_string_lossy()).unwrap();
    let error = thread_worktree(&db, "ana", "c1").await.unwrap_err();
    assert_eq!(error, "org/site has no commit to start from.");
}

#[tokio::test]
async fn only_the_top_of_a_clone_of_the_repository_is_taken() {
    if git_program().is_none() {
        return;
    }
    let (_dir, root, _db) = data_store();
    let plain = root.join("plain");
    std::fs::create_dir_all(&plain).unwrap();
    assert_eq!(
        clone_of(&plain, "org/site").await.unwrap_err(),
        "That folder isn't a Git repository."
    );
    let clone = root.join("clone");
    repository(&clone, true);
    std::fs::create_dir_all(clone.join("src")).unwrap();
    assert_eq!(
        clone_of(&clone.join("src"), "org/site").await.unwrap_err(),
        "Pick the top folder of the clone."
    );
    assert_eq!(
        clone_of(&clone, "org/site").await.unwrap_err(),
        "That folder isn't a clone of org/site."
    );
    sh(
        &clone,
        &["remote", "add", "origin", "git@github.com:org/site.git"],
    );
    clone_of(&clone, "org/site").await.unwrap();
    assert!(!git(&clone, &["rev-parse", "--verify", "nope"], GIT_TIME)
        .await
        .unwrap_err()
        .is_empty());
    assert!(!search_path().is_empty());
}
