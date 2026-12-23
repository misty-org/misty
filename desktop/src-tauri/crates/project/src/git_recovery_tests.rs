use super::*;
use crate::git_client::*;
use crate::git_preview::{preview_history_action, GitPreviewRequest};
use crate::git_rebase::git_reset;
use crate::test_repo::TestRepo;

fn preview(repo: &TestRepo, id: &str) -> GitActionPreview {
    preview_history_action(repo.path(), &GitPreviewRequest::Undo { id: id.into() }).unwrap()
}

fn point(result: &GitMutationResult) -> String {
    result
        .recovery_point
        .as_ref()
        .expect("recovery point")
        .id
        .clone()
}

fn head(repo: &TestRepo) -> String {
    repo.git(&["rev-parse", "HEAD"])
}

#[test]
fn undo_asks_before_it_leaves_newer_commits_and_can_bring_them_back() {
    let repo = TestRepo::new();
    let first = head(&repo);
    repo.write("file.txt", "amended\n");
    let amended = git_commit_amend(repo.path(), Some("amended"), true).unwrap();
    let later = repo.commit("later.txt", "later\n", "later work");
    repo.write("note.txt", "not committed\n");

    let id = point(&amended);
    let shown = preview(&repo, &id);
    assert_eq!(shown.token.as_deref(), Some(later.as_str()));
    assert_eq!(shown.affected_commits.len(), 1);
    assert!(undo_recovery_point(repo.path(), &id, None).is_err());
    assert_eq!(head(&repo), later);

    let undone = undo_recovery_point(repo.path(), &id, shown.token.as_deref()).unwrap();
    assert_eq!(head(&repo), first);
    assert_eq!(repo.read("note.txt"), "not committed\n");
    assert_eq!(
        repo.read("file.txt"),
        "amended\n",
        "the edit was there before the amend"
    );

    undo_recovery_point(repo.path(), &point(&undone), None).unwrap();
    assert_eq!(head(&repo), later);
    assert_eq!(repo.read("later.txt"), "later\n");
    assert_eq!(repo.read("note.txt"), "not committed\n");
}

#[test]
fn undo_never_overwrites_files_changed_since() {
    let repo = TestRepo::new();
    let first = head(&repo);
    let second = repo.commit("file.txt", "line 1\nline 2\n", "second");
    repo.write("file.txt", "dirty\n");
    repo.write("untracked.txt", "mine\n");
    let reset = git_reset(repo.path(), &first, "hard").unwrap();
    assert_eq!(repo.read("file.txt"), "line 1\n");
    assert_eq!(repo.read("untracked.txt"), "mine\n");

    repo.write("file.txt", "new work\n");
    let id = point(&reset);
    assert!(preview(&repo, &id).blocked.unwrap().contains("file.txt"));
    assert!(undo_recovery_point(repo.path(), &id, None).is_err());
    assert_eq!(repo.read("file.txt"), "new work\n");
    assert_eq!(head(&repo), first);

    // Once that is out of the way, the edits from before the reset come back.
    repo.write("file.txt", "line 1\n");
    undo_recovery_point(repo.path(), &id, None).unwrap();
    assert_eq!(head(&repo), second);
    assert_eq!(repo.read("file.txt"), "dirty\n");
}

#[test]
fn a_hard_reset_never_replaces_an_ignored_file() {
    let repo = TestRepo::new();
    repo.commit("secret.env", "tracked\n", "tracks it");
    let with_file = head(&repo);
    repo.git(&["rm", "-q", "secret.env"]);
    repo.commit(".gitignore", "*.env\n", "ignores it");
    repo.write("secret.env", "only copy\n");
    let error = git_reset(repo.path(), &with_file, "hard").unwrap_err();
    assert!(error.contains("secret.env"), "{error}");
    assert_eq!(repo.read("secret.env"), "only copy\n");
}

#[test]
fn undoing_a_merge_keeps_files_made_since_and_staged_work() {
    let repo = TestRepo::new();
    let before = head(&repo);
    repo.git(&["switch", "-q", "-c", "side"]);
    repo.commit("side.txt", "side\n", "side");
    repo.git(&["switch", "-q", "main"]);
    repo.write("staged.txt", "staged\n");
    repo.git(&["add", "staged.txt"]);
    let merged = git_merge(
        repo.path(),
        "side",
        MergeOptions {
            no_ff: true,
            ..Default::default()
        },
    );
    // Git won't merge over staged work, and says so without leaving anything behind.
    assert!(merged.is_err());
    assert!(list_recovery_points(repo.path()).unwrap().is_empty());
    repo.git(&["reset", "-q"]);

    let merged = git_merge(repo.path(), "side", MergeOptions::default()).unwrap();
    assert_eq!(merged.outcome.as_deref(), Some("fastForward"));
    repo.write("after.txt", "after\n");
    undo_recovery_point(repo.path(), &point(&merged), None).unwrap();
    assert_eq!(head(&repo), before);
    assert!(!repo.path().join("side.txt").exists());
    assert_eq!(repo.read("staged.txt"), "staged\n");
    assert_eq!(repo.read("after.txt"), "after\n");
}

#[test]
fn undoing_a_paused_merge_stops_it_and_keeps_the_resolution() {
    let repo = TestRepo::new();
    repo.git(&["switch", "-q", "-c", "side"]);
    repo.commit("file.txt", "side\n", "side");
    repo.git(&["switch", "-q", "main"]);
    let before = repo.commit("file.txt", "main\n", "main");
    let merge = git_merge(repo.path(), "side", MergeOptions::default()).unwrap();
    assert!(merge.paused);
    assert_eq!(merge.conflicted_files, ["file.txt"]);
    repo.write("file.txt", "half resolved\n");

    let stopped = undo_recovery_point(repo.path(), &point(&merge), None).unwrap();
    assert_eq!(head(&repo), before);
    assert_eq!(repo.read("file.txt"), "main\n");
    assert!(!repo.path().join(".git/MERGE_HEAD").exists());

    undo_recovery_point(repo.path(), &point(&stopped), None).unwrap();
    assert_eq!(repo.read("file.txt"), "half resolved\n");
}

#[test]
fn undoing_a_stash_pop_puts_the_stash_back_without_touching_newer_edits() {
    let repo = TestRepo::new();
    repo.write("file.txt", "stashed\n");
    repo.write("new.txt", "untracked\n");
    git_stash_save(repo.path(), Some("work"), true).unwrap();
    let popped = git_stash_apply(repo.path(), 0, None, true).unwrap();
    assert!(git_stash_list(repo.path()).unwrap().is_empty());
    assert_eq!(repo.read("new.txt"), "untracked\n");
    undo_recovery_point(repo.path(), &point(&popped), None).unwrap();
    assert_eq!(repo.read("file.txt"), "line 1\n");
    assert!(!repo.path().join("new.txt").exists());
    assert_eq!(git_stash_list(repo.path()).unwrap().len(), 1);

    let popped = git_stash_apply(repo.path(), 0, None, true).unwrap();
    repo.write("file.txt", "stashed and more\n");
    undo_recovery_point(repo.path(), &point(&popped), None).unwrap();
    assert_eq!(repo.read("file.txt"), "stashed and more\n");
    assert_eq!(git_stash_list(repo.path()).unwrap().len(), 1);
}

#[test]
fn a_stash_with_conflicts_stays_in_the_list() {
    let repo = TestRepo::new();
    repo.write("file.txt", "stashed\n");
    git_stash_save(repo.path(), None, false).unwrap();
    repo.commit("file.txt", "moved on\n", "moved on");
    let popped = git_stash_apply(repo.path(), 0, None, true).unwrap();
    assert_eq!(popped.conflicted_files, ["file.txt"]);
    assert_eq!(git_stash_list(repo.path()).unwrap().len(), 1);
    undo_recovery_point(repo.path(), &point(&popped), None).unwrap();
    assert_eq!(repo.read("file.txt"), "moved on\n");
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
}

#[test]
fn a_stash_the_person_did_not_pick_is_never_dropped() {
    let repo = TestRepo::new();
    repo.write("file.txt", "one\n");
    git_stash_save(repo.path(), Some("one"), false).unwrap();
    let picked = git_stash_list(repo.path()).unwrap()[0].oid.clone();
    repo.write("file.txt", "two\n");
    git_stash_save(repo.path(), Some("two"), false).unwrap();
    assert!(git_stash_drop(repo.path(), 0, Some(&picked)).is_err());
    assert_eq!(git_stash_list(repo.path()).unwrap().len(), 2);
}

#[test]
fn branch_tag_and_remote_undo_leave_the_checkout_alone() {
    let repo = TestRepo::new();
    let root = repo.path();
    repo.git(&["remote", "add", "origin", "https://example.com/a.git"]);
    repo.git(&["branch", "topic"]);
    repo.git(&["config", "branch.topic.remote", "origin"]);
    repo.git(&["config", "branch.topic.merge", "refs/heads/topic"]);
    repo.git(&["tag", "-a", "v1", "-m", "one"]);
    let tag = repo.git(&["rev-parse", "v1"]);

    let branch = git_branch_delete(root, "topic", true).unwrap();
    let tag_gone = git_tag_delete(root, "v1").unwrap();
    let later = repo.commit("later.txt", "later\n", "later");
    repo.write("file.txt", "unsaved\n");
    undo_recovery_point(root, &point(&branch), None).unwrap();
    undo_recovery_point(root, &point(&tag_gone), None).unwrap();
    assert_eq!(head(&repo), later);
    assert_eq!(repo.read("file.txt"), "unsaved\n");
    assert_eq!(
        repo.git(&["config", "branch.topic.merge"]),
        "refs/heads/topic"
    );
    assert_eq!(repo.git(&["rev-parse", "v1"]), tag);

    let renamed = git_branch_rename(root, "topic", "feature").unwrap();
    repo.git(&["branch", "-f", "feature", &later]);
    undo_recovery_point(root, &point(&renamed), None).unwrap();
    assert_eq!(
        repo.git(&["rev-parse", "topic"]),
        later,
        "its newer commits stay"
    );

    let removed = git_remote_remove(root, "origin").unwrap();
    assert!(git_remotes_list(root).unwrap().is_empty());
    undo_recovery_point(root, &point(&removed), None).unwrap();
    assert_eq!(
        repo.git(&["remote", "get-url", "origin"]),
        "https://example.com/a.git"
    );
    assert_eq!(repo.git(&["config", "branch.topic.remote"]), "origin");
}

#[test]
fn undo_from_another_branch_moves_only_the_branch_it_was_for() {
    let repo = TestRepo::new();
    let first = head(&repo);
    let second = repo.commit("b.txt", "b\n", "second");
    let reset = git_reset(repo.path(), &first, "hard").unwrap();
    repo.git(&["switch", "-q", "-c", "other"]);
    let other = repo.commit("c.txt", "c\n", "other");
    undo_recovery_point(repo.path(), &point(&reset), None).unwrap();
    assert_eq!(repo.git(&["rev-parse", "main"]), second);
    assert_eq!(head(&repo), other);
    assert!(!repo.path().join("b.txt").exists());
}

#[test]
fn a_force_removed_worktree_comes_back_with_its_changes() {
    let repo = TestRepo::new();
    let place = tempfile::tempdir().unwrap();
    let folder = place.path().canonicalize().unwrap().join("tree");
    let path = folder.to_str().unwrap();
    crate::git_advanced::git_worktree_add(repo.path(), path, "topic", true).unwrap();
    std::fs::write(folder.join("file.txt"), "edited there\n").unwrap();
    std::fs::write(folder.join("new.txt"), "new there\n").unwrap();
    assert!(crate::git_advanced::git_worktree_remove(repo.path(), path, false).is_err());
    assert!(folder.exists());
    let removed = crate::git_advanced::git_worktree_remove(repo.path(), path, true).unwrap();
    assert!(!folder.exists());
    undo_recovery_point(repo.path(), &point(&removed), None).unwrap();
    assert_eq!(
        std::fs::read_to_string(folder.join("file.txt")).unwrap(),
        "edited there\n"
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("new.txt")).unwrap(),
        "new there\n"
    );
}

#[test]
fn recovery_points_survive_cleanup_and_stay_out_of_history() {
    let repo = TestRepo::new();
    let first = head(&repo);
    repo.commit("b.txt", "b\n", "second");
    repo.write("b.txt", "dirty\n");
    let reset = git_reset(repo.path(), &first, "hard").unwrap();
    repo.git(&["reflog", "expire", "--expire=now", "--all"]);
    repo.git(&["gc", "-q", "--prune=now"]);
    undo_recovery_point(repo.path(), &point(&reset), None).unwrap();
    assert_eq!(repo.read("b.txt"), "dirty\n");
}

#[test]
fn old_points_are_let_go() {
    let repo = TestRepo::new();
    for _ in 0..(MAX_RECOVERY_POINTS + 2) {
        repo.git(&["tag", "again"]);
        git_tag_delete(repo.path(), "again").unwrap();
    }
    let points = list_recovery_points(repo.path()).unwrap();
    assert_eq!(points.len(), MAX_RECOVERY_POINTS);
    let refs = repo.git(&["for-each-ref", "--format=%(refname)", "refs/misty-recovery"]);
    assert_eq!(refs.lines().count(), MAX_RECOVERY_POINTS);
}
