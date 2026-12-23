use super::*;
use crate::git_preview::{preview_history_action, GitPreviewRequest};
use crate::git_recovery::undo_recovery_point;
use crate::test_repo::TestRepo;

/// `main` with one commit, and `topic` with one commit per name on top.
fn topic(names: &[&str]) -> TestRepo {
    let repo = TestRepo::new();
    repo.git(&["switch", "-q", "-c", "topic"]);
    for name in names {
        repo.commit(&format!("{name}.txt"), &format!("{name}\n"), name);
    }
    repo
}

fn subjects(repo: &TestRepo, range: &str) -> Vec<String> {
    repo.git(&["log", "--reverse", "--format=%s", range])
        .lines()
        .map(str::to_owned)
        .collect()
}

fn point(result: &GitMutationResult) -> String {
    result
        .recovery_point
        .as_ref()
        .expect("recovery point")
        .id
        .clone()
}

#[test]
fn rewords_edits_and_folds_commits() {
    let repo = topic(&["a", "b", "c", "d"]);
    repo.git(&["commit", "-q", "--amend", "-m", "d", "-m", "why d"]);
    let mut steps = git_rebase_plan(repo.path(), "main", None).unwrap();
    assert_eq!(steps[3].message, "d\n\nwhy d");
    steps[0].action = RebaseAction::Reword;
    steps[0].new_message = Some("new a\n\n# a heading\nbody with 'quotes'".into());
    steps[1].action = RebaseAction::Squash;
    steps[2].action = RebaseAction::Reword;
    steps[2].new_message = Some("new c".into());
    steps[3].action = RebaseAction::Fixup;
    git_rebase_start(repo.path(), "main", None, steps).unwrap();
    assert_eq!(subjects(&repo, "main..HEAD"), ["new a", "new c"]);
    let body = repo.git(&["log", "-1", "--format=%b", "HEAD^"]);
    assert!(body.contains("# a heading\nbody with 'quotes'"), "{body}");
    assert!(body.contains('b'), "{body}");
    assert_eq!(repo.read("d.txt"), "d\n");
}

#[test]
fn something_other_than_a_conflict_stops_with_the_reason_and_keeps_the_queue() {
    let repo = topic(&["a", "b", "c"]);
    let before = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["rm", "-q", "--cached", "b.txt"]);
    repo.git(&["commit", "-q", "-m", "stop tracking b"]);
    // b.txt is untracked now, so replaying the commit that adds it can't write the file.
    let tip = repo.git(&["rev-parse", "HEAD"]);
    let mut steps = git_rebase_plan(repo.path(), "main", None).unwrap();
    steps[0].action = RebaseAction::Drop;
    let result = git_rebase_start(repo.path(), "main", None, steps);
    match result {
        Err(error) => assert!(error.contains("b.txt"), "{error}"),
        Ok(result) => {
            let status = git_rebase_status(repo.path()).unwrap();
            assert!(status.active);
            assert!(status.conflicted_files.is_empty());
            let reason = status.paused_reason.unwrap();
            assert!(reason.contains("b.txt"), "{reason}");
            assert!(status.remaining >= 2, "{}", status.remaining);
            undo_recovery_point(repo.path(), &point(&result), None).unwrap();
        }
    }
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), tip);
    assert_eq!(repo.read("b.txt"), "b\n");
    assert_ne!(before, tip);
}

#[test]
fn a_failing_hook_pauses_and_continue_finishes_every_commit() {
    let repo = topic(&["a", "b", "c"]);
    repo.hook(
        "commit-msg",
        "if grep -q '^new b' \"$1\" && [ ! -f .git/ok ]; then echo 'needs a ticket' >&2; exit 1; fi",
    );
    let mut steps = git_rebase_plan(repo.path(), "main", None).unwrap();
    steps[1].action = RebaseAction::Reword;
    steps[1].new_message = Some("new b".into());
    let paused = git_rebase_start(repo.path(), "main", None, steps).unwrap();
    assert!(paused.paused);
    assert!(paused.conflicted_files.is_empty());
    let status = git_rebase_status(repo.path()).unwrap();
    assert!(status.paused_reason.unwrap().contains("needs a ticket"));
    assert_eq!(status.original_branch.as_deref(), Some("topic"));
    std::fs::write(repo.path().join(".git/ok"), "").unwrap();
    let done = git_rebase_continue(repo.path()).unwrap();
    assert!(!done.paused);
    let names = subjects(&repo, "main..HEAD");
    assert_eq!(names.len(), 3, "{names:?}");
    for name in ["a", "b", "c"] {
        assert_eq!(repo.read(&format!("{name}.txt")), format!("{name}\n"));
    }
}

#[test]
fn conflicts_pause_and_undo_clears_the_rebase() {
    let repo = topic(&["a"]);
    let tip = repo.commit("file.txt", "topic\n", "topic edit");
    repo.git(&["switch", "-q", "main"]);
    repo.commit("file.txt", "main\n", "main edit");
    repo.git(&["switch", "-q", "topic"]);
    let paused = git_rebase_start(repo.path(), "main", None, Vec::new()).unwrap();
    assert_eq!(paused.conflicted_files, ["file.txt"]);
    assert!(git_rebase_continue(repo.path())
        .unwrap_err()
        .contains("file.txt"));
    repo.write("file.txt", "half resolved\n");

    let stopped = undo_recovery_point(repo.path(), &point(&paused), None).unwrap();
    assert!(!git_rebase_status(repo.path()).unwrap().active);
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), tip);
    assert_eq!(repo.git(&["branch", "--show-current"]), "topic");
    assert_eq!(repo.read("file.txt"), "topic\n");

    // What was half resolved is kept too.
    undo_recovery_point(repo.path(), &point(&stopped), None).unwrap();
    let branch = repo.git(&[
        "branch",
        "--list",
        "--format=%(refname:short)",
        "recovered/*",
    ]);
    assert_eq!(
        repo.git(&["show", &format!("{branch}:file.txt")]),
        "half resolved"
    );
}

#[test]
fn resolving_a_conflict_finishes_and_undo_goes_back_to_the_start() {
    let repo = topic(&["a"]);
    let tip = repo.commit("file.txt", "topic\n", "topic edit");
    repo.git(&["switch", "-q", "main"]);
    repo.commit("file.txt", "main\n", "main edit");
    repo.git(&["switch", "-q", "topic"]);
    git_rebase_start(repo.path(), "main", None, Vec::new()).unwrap();
    repo.write("file.txt", "both\n");
    repo.git(&["add", "file.txt"]);
    let done = git_rebase_continue(repo.path()).unwrap();
    assert_eq!(repo.read("file.txt"), "both\n");
    undo_recovery_point(repo.path(), &point(&done), None).unwrap();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), tip);
    assert_eq!(repo.read("file.txt"), "topic\n");
}

#[test]
fn empty_and_already_applied_commits_never_stop_a_rebase() {
    let repo = topic(&["a"]);
    repo.git(&["commit", "-q", "--allow-empty", "-m", "marker"]);
    let picked = repo.commit("b.txt", "b\n", "b");
    repo.git(&["switch", "-q", "main"]);
    repo.commit("m.txt", "m\n", "m");
    repo.git(&["cherry-pick", &picked]);
    repo.git(&["switch", "-q", "topic"]);
    let done = git_rebase_start(repo.path(), "main", None, Vec::new()).unwrap();
    assert!(!done.paused, "{:?}", done.outcome);
    assert_eq!(subjects(&repo, "main..HEAD"), ["a", "marker"]);
    assert!(done.outcome.unwrap().contains("already there"));
}

#[test]
fn rebasing_one_branch_onto_another_uses_the_two_that_were_picked() {
    let repo = topic(&["a"]);
    repo.git(&["switch", "-q", "main"]);
    repo.git(&["switch", "-q", "-c", "base"]);
    let base = repo.commit("base.txt", "base\n", "base");
    repo.git(&["switch", "-q", "-c", "elsewhere", "main"]);
    let here = repo.commit("e.txt", "e\n", "e");

    let request = GitPreviewRequest::Rebase {
        onto: "base".into(),
        branch: Some("topic".into()),
    };
    let shown = preview_history_action(repo.path(), &request).unwrap();
    assert_eq!(shown.title, "Rebase topic onto base");
    assert_eq!(shown.affected_commits.len(), 1);
    let done = git_rebase_start(repo.path(), "base", Some("topic"), Vec::new()).unwrap();
    assert_eq!(repo.git(&["rev-parse", "topic^"]), base);
    assert_eq!(repo.git(&["rev-parse", "base"]), base);
    assert_eq!(repo.git(&["rev-parse", "elsewhere"]), here);
    undo_recovery_point(repo.path(), &point(&done), None).unwrap();
    assert_eq!(repo.git(&["branch", "--show-current"]), "elsewhere");
    assert_eq!(
        repo.git(&["rev-parse", "topic^"]),
        repo.git(&["rev-parse", "main"])
    );
}

#[test]
fn a_commit_that_arrived_since_the_list_was_read_is_never_dropped() {
    let repo = topic(&["a", "b"]);
    let steps = git_rebase_plan(repo.path(), "main", None).unwrap();
    let tip = repo.commit("late.txt", "late\n", "late");
    assert!(git_rebase_start(repo.path(), "main", None, steps).is_err());
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), tip);
}

#[test]
fn uncommitted_changes_stop_a_rebase_before_it_starts() {
    let repo = topic(&["a"]);
    let tip = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["switch", "-q", "main"]);
    repo.commit("m.txt", "m\n", "m");
    repo.git(&["switch", "-q", "topic"]);
    repo.write("a.txt", "edited\n");
    let error = git_rebase_start(repo.path(), "main", None, Vec::new()).unwrap_err();
    assert!(error.contains("Commit or stash"), "{error}");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), tip);
    assert_eq!(repo.read("a.txt"), "edited\n");
    assert!(crate::git_recovery::list_recovery_points(repo.path())
        .unwrap()
        .is_empty());
}
