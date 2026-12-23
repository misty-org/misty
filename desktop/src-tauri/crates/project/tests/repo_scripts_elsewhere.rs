//! A repository's own scripts, asked from another device. What was allowed is kept in the home
//! folder, so this is a program of its own with a home of its own.
#![cfg(unix)]

use std::path::Path;
use std::process::Command;

use project::{LocalProjectAccess, ProjectAccess, ProjectRequest, ProjectResponse};

fn ask(root: &Path, request: ProjectRequest) -> Result<ProjectResponse, String> {
    LocalProjectAccess::new(root).execute(request)
}

fn run(root: &Path, script: &str) -> Result<String, String> {
    let script = script.into();
    match ask(root, ProjectRequest::RunRepoScript { script })? {
        ProjectResponse::Text { text } => Ok(text),
        other => panic!("{other:?}"),
    }
}

#[test]
fn runs_only_the_version_that_was_allowed_and_sets_up_only_its_own_worktrees() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    std::env::set_var("HOME", base.join("home"));
    std::env::set_var("MISTY_HOME", base.join("home/.misty"));
    let (root, tree, other) = (base.join("app"), base.join("tree"), base.join("other"));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let git = |args: &[&str]| {
        let done = Command::new("git")
            .args(["-c", "user.name=A", "-c", "user.email=a@example.com"])
            .args(args)
            .current_dir(&root)
            .status()
            .unwrap();
        assert!(done.success(), "{args:?}");
    };
    git(&["init", "-q"]);
    let config = root.join("misty.json");
    std::fs::write(
        &config,
        r#"{"scripts":{"setup":"echo ready > made.txt","dev":"sleep 999"},
            "customScripts":{"hi":"echo hi"},"worktree":{"copyFiles":[".env"]}}"#,
    )
    .unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "first"]);
    std::fs::write(root.join(".env"), "A=1").unwrap();
    git(&["worktree", "add", "-qb", "side", tree.to_str().unwrap()]);

    let ProjectResponse::RepoScripts(Some(shown)) =
        ask(&root, ProjectRequest::RepoScripts).unwrap()
    else {
        panic!("scripts");
    };
    let sha256 = shown.sha256.unwrap();
    assert!(run(&root, "hi").unwrap_err().contains("not trusted"));
    let trust = |sha256: &str| {
        let (file, sha256) = ("misty.json".into(), sha256.into());
        ask(&root, ProjectRequest::TrustRepoScripts { file, sha256 })
    };
    assert!(trust(&"0".repeat(64)).is_err());
    trust(&sha256).unwrap();
    assert_eq!(run(&root, "hi").unwrap(), "hi\n");
    assert!(run(&root, "dev").unwrap_err().contains("terminal"));

    let set_up = |path: &Path| {
        let path = path.to_str().unwrap().into();
        ask(&root, ProjectRequest::SetUpWorktree { path })
    };
    for not_its_own in [&other, &root] {
        assert!(set_up(not_its_own).is_err());
    }
    assert!(!other.join(".env").exists());
    set_up(&tree).unwrap();
    assert_eq!(std::fs::read_to_string(tree.join(".env")).unwrap(), "A=1");
    assert!(tree.join("made.txt").exists());

    // Another version of the file has to be allowed again.
    std::fs::write(&config, r#"{"customScripts":{"hi":"echo other"}}"#).unwrap();
    assert!(run(&root, "hi").unwrap_err().contains("not trusted"));
    assert!(trust(&sha256).is_err());
}
