use std::sync::Mutex as StdMutex;

use tauri::{test::MockRuntime, Listener};

use super::*;

const ACCOUNT: &str = "acct-worktrees";

struct Fixture {
    app: tauri::App<MockRuntime>,
    _data: tempfile::TempDir,
    repo: PathBuf,
}

fn commit_file(repo: &git2::Repository, root: &Path, name: &str) {
    std::fs::write(root.join(name), name).unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new(name)).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let sig = git2::Signature::now("test", "t@e.st").unwrap();
    let parent = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
    let parents: Vec<&git2::Commit> = parent.iter().collect();
    repo.commit(Some("HEAD"), &sig, &sig, name, &tree, &parents)
        .unwrap();
}

impl Fixture {
    fn new() -> Self {
        let data = tempfile::tempdir().unwrap();
        let app = tauri::test::mock_builder()
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        app.manage(MistyRuntime::new_with_data_root(Some(
            data.path().to_path_buf(),
        )));
        for label in ["window-1", "window-2"] {
            tauri::WebviewWindowBuilder::new(&app, label, tauri::WebviewUrl::default())
                .build()
                .unwrap();
        }
        let repo = data.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let repo = repo.canonicalize().unwrap();
        let mut options = git2::RepositoryInitOptions::new();
        options.initial_head("trunk");
        let opened = git2::Repository::init_opts(&repo, &options).unwrap();
        commit_file(&opened, &repo, "init.txt");
        let store = app.state::<MistyRuntime>().environment.store();
        crate::engines::store::add_project(&store, ACCOUNT, &repo.to_string_lossy()).unwrap();
        Self {
            app,
            _data: data,
            repo,
        }
    }

    fn app(&self) -> tauri::AppHandle<MockRuntime> {
        self.app.handle().clone()
    }

    fn webview(&self, label: &str) -> tauri::Webview<MockRuntime> {
        self.app.get_webview(label).unwrap()
    }

    fn folder(&self) -> String {
        self.repo.to_string_lossy().into_owned()
    }

    fn linked(&self, path: &Path) -> bool {
        let store = self.app.state::<MistyRuntime>().environment.store();
        crate::engines::store::is_linked(&store, ACCOUNT, path).unwrap()
    }
}

fn args(branch: &str) -> WorktreeCreateArgs {
    WorktreeCreateArgs {
        space: String::new(),
        branch: branch.to_string(),
        base_ref: Some("trunk".to_string()),
        pr_number: None,
        existing_branch: false,
    }
}

fn git_available() -> bool {
    crate::engines::resolve::find_program("git").is_some()
}

#[tokio::test]
async fn a_worktree_is_made_listed_checked_and_removed() {
    if !git_available() {
        return;
    }
    let fixture = Fixture::new();
    let stages: Arc<StdMutex<Vec<String>>> = Arc::default();
    let heard = stages.clone();
    fixture.app.listen_any(PROGRESS_EVENT, move |event| {
        let value: serde_json::Value = serde_json::from_str(event.payload()).unwrap();
        heard
            .lock()
            .unwrap()
            .push(value["stage"].as_str().unwrap_or_default().to_owned());
    });

    let listed = project_worktree_list(
        fixture.app(),
        fixture.webview("window-1"),
        ACCOUNT.into(),
        fixture.folder(),
    )
    .await
    .unwrap();
    assert_eq!(listed.worktrees.len(), 1);
    assert!(listed.worktrees[0].is_main);
    assert_eq!(listed.current.as_deref(), Some("trunk"));

    assert_eq!(
        project_worktree_create(
            fixture.app(),
            fixture.webview("window-1"),
            ACCOUNT.into(),
            fixture.folder(),
            "  ".into(),
            args("feature-a"),
        )
        .await
        .err()
        .as_deref(),
        Some("A creation needs an id.")
    );

    project_worktree_create(
        fixture.app(),
        fixture.webview("window-1"),
        ACCOUNT.into(),
        fixture.folder(),
        "make-1".into(),
        args("feature-a"),
    )
    .await
    .unwrap();
    let made = worktree_path(&fixture.repo, "feature-a").unwrap();
    assert!(made.join("init.txt").exists());
    let made = made.canonicalize().unwrap();
    assert!(fixture.linked(&made));
    assert!(stages.lock().unwrap().iter().any(|stage| stage == "done"));

    let listed = project_worktree_list(
        fixture.app(),
        fixture.webview("window-1"),
        ACCOUNT.into(),
        made.to_string_lossy().into_owned(),
    )
    .await
    .unwrap();
    assert_eq!(listed.worktrees.len(), 2);
    assert_eq!(listed.repository, fixture.folder());

    assert!(project_worktree_branch_merged(
        fixture.app(),
        fixture.webview("window-1"),
        ACCOUNT.into(),
        fixture.folder(),
        "feature-a".into(),
        "trunk".into(),
    )
    .await
    .unwrap());

    assert_eq!(
        project_worktree_remove(
            fixture.app(),
            fixture.webview("window-1"),
            ACCOUNT.into(),
            fixture.folder(),
            String::new(),
            fixture.folder(),
            false,
        )
        .await
        .err()
        .as_deref(),
        Some("That's the repository itself, not a worktree.")
    );
    assert_eq!(
        project_worktree_remove(
            fixture.app(),
            fixture.webview("window-1"),
            ACCOUNT.into(),
            fixture.folder(),
            String::new(),
            "/somewhere/else".into(),
            false,
        )
        .await
        .err()
        .as_deref(),
        Some("That isn't a worktree of this repository.")
    );
    let removed = project_worktree_remove(
        fixture.app(),
        fixture.webview("window-1"),
        ACCOUNT.into(),
        fixture.folder(),
        String::new(),
        made.to_string_lossy().into_owned(),
        true,
    )
    .await
    .unwrap();
    assert!(removed.branch_deleted);
    assert!(!made.exists());
    assert!(!fixture.linked(&made));
}

#[tokio::test]
async fn a_failed_creation_says_why_and_a_cancel_needs_its_own_window() {
    if !git_available() {
        return;
    }
    let fixture = Fixture::new();
    let mut missing = args("feature-b");
    missing.base_ref = Some("no-such-base".into());
    assert!(project_worktree_create(
        fixture.app(),
        fixture.webview("window-1"),
        ACCOUNT.into(),
        fixture.folder(),
        "make-2".into(),
        missing,
    )
    .await
    .is_err());
    assert!(
        !project_worktree_create_cancel(fixture.webview("window-1"), "make-2".into())
            .await
            .unwrap()
    );

    let cancel = CreationCancel::new();
    creations().insert("held-3".into(), ("window-1".into(), Arc::clone(&cancel)));
    assert!(
        !project_worktree_create_cancel(fixture.webview("window-2"), "held-3".into())
            .await
            .unwrap()
    );
    assert!(!cancel.is_cancelled());
    assert!(
        project_worktree_create_cancel(fixture.webview("window-1"), "held-3".into())
            .await
            .unwrap()
    );
    assert!(cancel.is_cancelled());
    creations().remove("held-3");
}

#[tokio::test]
async fn a_pull_request_preview_needs_a_number_and_a_github_origin() {
    if !git_available() {
        return;
    }
    let fixture = Fixture::new();
    assert_eq!(
        project_worktree_resolve_pr(
            fixture.app(),
            fixture.webview("window-1"),
            ACCOUNT.into(),
            fixture.folder(),
            "not a number".into(),
            "pr-1".into(),
        )
        .await
        .err()
        .as_deref(),
        Some("invalid_pr_input")
    );
    assert_eq!(
        project_worktree_resolve_pr(
            fixture.app(),
            fixture.webview("window-1"),
            ACCOUNT.into(),
            fixture.folder(),
            "12".into(),
            "pr-12".into(),
        )
        .await
        .err()
        .as_deref(),
        Some("no_origin")
    );
    git2::Repository::open(&fixture.repo)
        .unwrap()
        .remote("origin", "https://gitlab.example/owner/name.git")
        .unwrap();
    assert_eq!(
        project_worktree_resolve_pr(
            fixture.app(),
            fixture.webview("window-1"),
            ACCOUNT.into(),
            fixture.folder(),
            "12".into(),
            "pr-12".into(),
        )
        .await
        .err()
        .as_deref(),
        Some("not_github")
    );
}
