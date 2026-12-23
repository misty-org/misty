use super::*;
use crate::git_client::{git_merge, MergeOptions};
use crate::git_recovery::undo_recovery_point;
use crate::test_repo::TestRepo;

fn point(result: &GitMutationResult) -> String {
    result
        .recovery_point
        .as_ref()
        .expect("recovery point")
        .id
        .clone()
}

#[test]
fn cherry_pick_and_revert_copy_and_take_back_one_commit() {
    let repo = TestRepo::new();
    repo.git(&["switch", "-q", "-c", "side"]);
    let side = repo.commit("side.txt", "side\n", "side");
    repo.git(&["switch", "-q", "main"]);
    let before = repo.git(&["rev-parse", "HEAD"]);
    let picked = git_cherry_pick(repo.path(), &side).unwrap();
    assert_eq!(repo.read("side.txt"), "side\n");
    let again = git_cherry_pick(repo.path(), &side).unwrap();
    assert!(again.outcome.unwrap().contains("already here"));
    let sha = picked.sha.clone().unwrap();
    let reverted = git_revert(repo.path(), &sha).unwrap();
    assert!(!repo.path().join("side.txt").exists());
    undo_recovery_point(repo.path(), &point(&reverted), None).unwrap();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), sha);
    undo_recovery_point(repo.path(), &point(&picked), None).unwrap();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
}

#[test]
fn conflicts_wait_to_be_continued_or_stopped() {
    let repo = TestRepo::new();
    repo.git(&["switch", "-q", "-c", "side"]);
    let side = repo.commit("file.txt", "side\n", "side");
    repo.git(&["switch", "-q", "main"]);
    let before = repo.commit("file.txt", "main\n", "main");
    let paused = git_cherry_pick(repo.path(), &side).unwrap();
    assert!(paused.paused);
    assert!(git_continue(repo.path()).is_err());
    git_stop(repo.path(), None).unwrap();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
    assert_eq!(repo.read("file.txt"), "main\n");

    git_cherry_pick(repo.path(), &side).unwrap();
    repo.write("file.txt", "both\n");
    repo.git(&["add", "file.txt"]);
    let done = git_continue(repo.path()).unwrap();
    assert_eq!(repo.read("file.txt"), "both\n");
    undo_recovery_point(repo.path(), &point(&done), None).unwrap();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
    assert!(git_stop(repo.path(), None).is_err());
}

#[test]
fn a_hook_that_refuses_a_pick_leaves_nothing_half_done() {
    let repo = TestRepo::new();
    repo.git(&["switch", "-q", "-c", "side"]);
    let side = repo.commit("side.txt", "side\n", "side");
    repo.git(&["switch", "-q", "main"]);
    repo.hook("prepare-commit-msg", "echo 'no ticket' >&2; exit 1");
    let error = git_cherry_pick(repo.path(), &side).unwrap_err();
    assert!(error.contains("no ticket"), "{error}");
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
    assert!(!repo.path().join(".git/CHERRY_PICK_HEAD").exists());
}

#[test]
fn a_merge_continues_from_here_or_from_a_commit() {
    let repo = TestRepo::new();
    repo.git(&["switch", "-q", "-c", "side"]);
    repo.commit("file.txt", "side\n", "side");
    repo.git(&["switch", "-q", "main"]);
    let before = repo.commit("file.txt", "main\n", "main");
    for finish in ["continue", "commit"] {
        git_merge(repo.path(), "side", MergeOptions::default()).unwrap();
        repo.write("file.txt", "both\n");
        repo.git(&["add", "file.txt"]);
        if finish == "continue" {
            git_continue(repo.path()).unwrap();
        } else {
            crate::git_ops::git_commit(repo.path(), "merged by hand", None, false).unwrap();
        }
        assert_eq!(
            repo.git(&["rev-list", "--parents", "-1", "HEAD"])
                .split(' ')
                .count(),
            3
        );
        let newest = crate::git_recovery::list_recovery_points(repo.path()).unwrap()[0].clone();
        undo_recovery_point(repo.path(), &newest.id, None).unwrap();
        assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
        assert_eq!(repo.read("file.txt"), "main\n");
    }
}

#[test]
fn merging_into_another_branch_and_squashing() {
    let repo = TestRepo::new();
    repo.git(&["switch", "-q", "-c", "side"]);
    repo.commit("side.txt", "side\n", "side");
    repo.git(&["switch", "-q", "-c", "elsewhere", "main"]);
    let into_main = MergeOptions {
        into: Some("main"),
        no_ff: true,
        ..Default::default()
    };
    let merged = git_merge(repo.path(), "side", into_main).unwrap();
    assert_eq!(
        repo.git(&["log", "-1", "--format=%s", "main"]),
        "Merge side into main"
    );
    undo_recovery_point(repo.path(), &point(&merged), None).unwrap();
    assert_eq!(repo.git(&["branch", "--show-current"]), "elsewhere");
    assert_eq!(
        repo.git(&["rev-parse", "main"]),
        repo.git(&["rev-parse", "elsewhere"])
    );

    let squash = MergeOptions {
        squash: true,
        ..Default::default()
    };
    let squashed = git_merge(repo.path(), "side", squash).unwrap();
    assert_eq!(repo.git(&["status", "--porcelain"]), "A  side.txt");
    undo_recovery_point(repo.path(), &point(&squashed), None).unwrap();
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
}
