use super::*;

struct Project {
    root: tempfile::TempDir,
}

impl Project {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("repo")).unwrap();
        let project = Self { root };
        project.git(&["init", "-q"]);
        std::fs::write(project.repo().join("a.txt"), "a").unwrap();
        project.git(&["add", "."]);
        project.git(&["commit", "-qm", "first"]);
        let tree = project.tree().to_string_lossy().into_owned();
        project.git(&["worktree", "add", "-qb", "side", &tree]);
        project
    }

    fn real(&self) -> PathBuf {
        self.root.path().canonicalize().unwrap()
    }

    fn repo(&self) -> PathBuf {
        self.real().join("repo")
    }

    fn tree(&self) -> PathBuf {
        self.real().join("tree")
    }

    fn git(&self, args: &[&str]) {
        let mut all = vec!["-c", "user.name=A", "-c", "user.email=a@example.com"];
        all.extend(args);
        git(&self.repo(), &all).unwrap();
    }
}

#[test]
fn the_domains_without_a_window_are_served_here() {
    for tool in ["app.misty.worktree", "app.misty.device", "app.misty.forge"] {
        assert!(served(tool).is_some(), "{tool}");
    }
    for tool in [
        "app.misty.docs",
        "app.misty.memory",
        "worktree",
        "files.list",
    ] {
        assert!(served(tool).is_none(), "{tool}");
    }
}

#[test]
fn a_worktree_with_unsaved_work_goes_only_after_a_yes_to_losing_it() {
    let project = Project::new();
    let (repo, tree) = (project.repo(), project.tree());
    std::fs::write(tree.join("new.txt"), "unsaved").unwrap();
    let asked = removal(&tree);
    assert!(asked.question.contains(&*tree.to_string_lossy()));
    assert!(asked.question.contains("has unsaved work"));
    assert_eq!(asked.unsaved.as_deref(), Some(&*tree));

    for agreed in [json!({}), json!({ UNSAVED_IN: "/another" })] {
        assert!(remove(&repo, &tree, &agreed, false).is_err());
        assert!(tree.join("new.txt").exists());
    }
    let agreed = json!({ UNSAVED_IN: tree.to_string_lossy() });
    // Bots can NEVER force-remove worktrees, even with UNSAVED_IN or force: true.
    assert!(remove(&repo, &tree, &agreed, true).is_err());
    assert!(remove(&repo, &tree, &json!({ "force": true }), true).is_err());
    assert!(tree.join("new.txt").exists());

    remove(&repo, &tree, &agreed, false).unwrap();
    assert!(!tree.exists());
}

#[test]
fn a_clean_worktree_goes_without_force() {
    let project = Project::new();
    let asked = removal(&project.tree());
    assert!(asked.unsaved.is_none() && asked.question.contains("no unsaved work"));
    remove(&project.repo(), &project.tree(), &json!({}), false).unwrap();
    assert!(!project.tree().exists());
}

#[test]
fn bots_cannot_merge_prs_or_push_protected_branches() {
    let project = Project::new();
    assert!(run(
        &project.repo(),
        None,
        "forge",
        "pr_merge",
        &json!({ "number": 42 }),
        true,
    )
    .is_err());
    let primary = misty_agents::tools::DEFAULT_PROTECTED_BRANCHES[0];
    let primary_upper = primary.to_ascii_uppercase();
    for branch in [primary, primary_upper.as_str(), "master", "Master"] {
        let err = run(
            &project.repo(),
            None,
            "forge",
            "branch_push",
            &json!({ "branch": branch }),
            true,
        )
        .unwrap_err();
        assert!(err.contains("protected branch"), "{branch}: {err}");
    }
}

#[test]
fn every_named_path_is_one_the_person_answers_for() {
    let folder = Path::new("/work");
    let of =
        |domain: &str, action: &str, args: Value| wanted(folder, domain, action, &args).unwrap();
    let far = json!({ "path": "/far/x", "branch": "b" });
    assert_eq!(
        of("worktree", "status", far.clone()),
        Some(("/far/x".into(), Access::Read))
    );
    for action in ["create", "settle", "remove"] {
        assert_eq!(
            of("worktree", action, far.clone()),
            Some(("/far/x".into(), Access::Write)),
            "{action}"
        );
    }
    assert_eq!(
        of("worktree", "create", json!({ "branch": "a/b" })),
        Some(("/work/.worktrees/a-b".into(), Access::Write))
    );
    assert!(wanted(
        folder,
        "device",
        "screenshot",
        &json!({ "path": "../x.png" })
    )
    .is_err());
    let dash = json!({ "branch": "b", "base": "--force" });
    assert!(wanted(folder, "worktree", "create", &dash).is_err());
}

#[test]
fn an_agent_cannot_say_the_yes_itself() {
    let input = json!({ "action": "remove", "path": "/x", UNSAVED_IN: "/x" });
    let prepared =
        crate::agents::run_control::tool_policy::prepared_input("app.misty.worktree", &input);
    assert!(prepared.get(UNSAVED_IN).is_none());
    assert_eq!(prepared["path"], "/x");
}
