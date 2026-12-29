use super::*;
use crate::project::test_repo::TestRepo;

#[test]
fn cherry_pick_and_revert_copy_and_take_back_one_commit() {
    let repo = TestRepo::new();
    repo.git(&["switch", "-q", "-c", "side"]);
    let side = repo.commit("side.txt", "side\n", "side");
    repo.git(&["switch", "-q", "main"]);
    let head = || repo.git(&["rev-parse", "HEAD"]);
    let before = head();
    git_cherry_pick(repo.path(), &side).unwrap();
    assert_eq!(repo.read("side.txt"), "side\n");
    let picked = head();
    assert_ne!(picked, before);
    // The same changes again commit nothing and leave nothing waiting.
    git_cherry_pick(repo.path(), &side).unwrap();
    assert_eq!(head(), picked);
    assert!(!repo.path().join(".git/CHERRY_PICK_HEAD").exists());
    git_revert(repo.path(), &picked).unwrap();
    assert!(!repo.path().join("side.txt").exists());
    assert_eq!(repo.git(&["rev-parse", "HEAD~1"]), picked);
    assert!(git_cherry_pick(repo.path(), &"0".repeat(40)).is_err());
}

#[test]
fn conflicts_wait_to_be_continued_or_stopped() {
    let repo = TestRepo::new();
    repo.git(&["switch", "-q", "-c", "side"]);
    let side = repo.commit("file.txt", "side\n", "side");
    repo.git(&["switch", "-q", "main"]);
    let before = repo.commit("file.txt", "main\n", "main");
    git_cherry_pick(repo.path(), &side).unwrap();
    assert!(repo.path().join(".git/CHERRY_PICK_HEAD").exists());
    assert!(git_continue(repo.path()).is_err());
    assert!(git_stop(repo.path(), "revert").is_err());
    git_stop(repo.path(), "cherry-pick").unwrap();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
    assert_eq!(repo.read("file.txt"), "main\n");

    git_cherry_pick(repo.path(), &side).unwrap();
    repo.write("file.txt", "both\n");
    repo.git(&["add", "file.txt"]);
    git_continue(repo.path()).unwrap();
    assert_eq!(repo.read("file.txt"), "both\n");
    assert_eq!(repo.git(&["rev-parse", "HEAD~1"]), before);
    assert!(git_stop(repo.path(), "cherry-pick").is_err());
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
