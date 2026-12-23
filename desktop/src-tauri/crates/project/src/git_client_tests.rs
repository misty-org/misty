use std::path::Path;

use crate::git::Git;
use crate::git_client::*;
use crate::git_ops::{git_branches, git_commits, git_stage, git_switch_branch, CommitQuery};
use crate::git_recovery::{
    list_recovery_points, preview_history_action, undo_recovery_point, GitPreviewRequest,
};

fn init_repo(dir: &Path) {
    let git = Git::find().unwrap();
    git.in_dir(dir).args(["init", "-b", "main"]).run().unwrap();
    git.in_dir(dir)
        .args(["config", "user.name", "Test User"])
        .run()
        .unwrap();
    git.in_dir(dir)
        .args(["config", "user.email", "test@example.com"])
        .run()
        .unwrap();
    std::fs::write(dir.join("file.txt"), "line 1\n").unwrap();
    git.in_dir(dir).args(["add", "."]).run().unwrap();
    git.in_dir(dir)
        .args(["commit", "-m", "Initial commit"])
        .run()
        .unwrap();
}

#[test]
fn amend_saves_recovery_point_and_undo_restores_exact_commit() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let git = Git::find().unwrap();
    let before_sha = git
        .in_dir(dir.path())
        .args(["rev-parse", "HEAD"])
        .run()
        .unwrap()
        .text();

    std::fs::write(dir.path().join("file.txt"), "line 1\nline 2\n").unwrap();
    let preview =
        preview_history_action(dir.path(), &GitPreviewRequest::Amend { stage_all: true }).unwrap();
    assert!(preview.creates_recovery_point);

    let amended = git_commit_amend(dir.path(), Some("Amended commit"), true).unwrap();
    let after_sha = amended.sha.unwrap();
    assert_ne!(before_sha, after_sha);
    let point = amended.recovery_point.unwrap();

    undo_recovery_point(dir.path(), &point.id).unwrap();
    let restored_sha = git
        .in_dir(dir.path())
        .args(["rev-parse", "HEAD"])
        .run()
        .unwrap()
        .text();
    assert_eq!(restored_sha, before_sha);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("file.txt")).unwrap(),
        "line 1\nline 2\n"
    );
}

#[test]
fn branch_delete_and_rename_undo_via_recovery_point() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let git = Git::find().unwrap();
    git_branch_create(dir.path(), "feature/work", None, true).unwrap();
    std::fs::write(dir.path().join("feat.txt"), "feat\n").unwrap();
    git_stage(dir.path(), &["feat.txt".into()]).unwrap();
    git.in_dir(dir.path())
        .args(["commit", "-m", "Unmerged work"])
        .run()
        .unwrap();
    let feat_sha = git
        .in_dir(dir.path())
        .args(["rev-parse", "HEAD"])
        .run()
        .unwrap()
        .text();

    git_switch_branch(dir.path(), "main", false).unwrap();
    let preview = preview_history_action(
        dir.path(),
        &GitPreviewRequest::DeleteBranch {
            name: "feature/work".into(),
            force: true,
        },
    )
    .unwrap();
    assert!(!preview.warnings.is_empty());

    let deleted = git_branch_delete(dir.path(), "feature/work", true).unwrap();
    assert!(!git_branches(dir.path())
        .unwrap()
        .branches
        .iter()
        .any(|b| b.name == "feature/work"));

    undo_recovery_point(dir.path(), &deleted.recovery_point.unwrap().id).unwrap();
    let restored = git_branches(dir.path()).unwrap();
    let feat_branch = restored
        .branches
        .iter()
        .find(|b| b.name == "feature/work")
        .unwrap();
    assert_eq!(feat_branch.oid, feat_sha);

    let renamed = git_branch_rename(dir.path(), "feature/work", "feature/renamed").unwrap();
    assert!(git_branches(dir.path())
        .unwrap()
        .branches
        .iter()
        .any(|b| b.name == "feature/renamed"));
    undo_recovery_point(dir.path(), &renamed.recovery_point.unwrap().id).unwrap();
    assert!(git_branches(dir.path())
        .unwrap()
        .branches
        .iter()
        .any(|b| b.name == "feature/work"));
}

#[test]
fn merge_conflict_and_clean_merge_undo_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    let git = Git::find().unwrap();
    git_branch_create(dir.path(), "side", None, true).unwrap();
    std::fs::write(dir.path().join("side.txt"), "from side\n").unwrap();
    git_stage(dir.path(), &["side.txt".into()]).unwrap();
    git.in_dir(dir.path())
        .args(["commit", "-m", "Side work"])
        .run()
        .unwrap();

    git_switch_branch(dir.path(), "main", false).unwrap();
    let main_before = git
        .in_dir(dir.path())
        .args(["rev-parse", "HEAD"])
        .run()
        .unwrap()
        .text();
    let merged = git_merge(dir.path(), "side", true, false).unwrap();
    assert_eq!(merged.outcome.as_deref(), Some("merged"));
    assert!(dir.path().join("side.txt").exists());

    undo_recovery_point(dir.path(), &merged.recovery_point.unwrap().id).unwrap();
    let main_after = git
        .in_dir(dir.path())
        .args(["rev-parse", "HEAD"])
        .run()
        .unwrap()
        .text();
    assert_eq!(main_after, main_before);
    assert!(!dir.path().join("side.txt").exists());

    std::fs::write(dir.path().join("file.txt"), "main change\n").unwrap();
    git_stage(dir.path(), &["file.txt".into()]).unwrap();
    git.in_dir(dir.path())
        .args(["commit", "-m", "Main change"])
        .run()
        .unwrap();
    let main_before_conflict = git
        .in_dir(dir.path())
        .args(["rev-parse", "HEAD"])
        .run()
        .unwrap()
        .text();

    git_switch_branch(dir.path(), "side", false).unwrap();
    std::fs::write(dir.path().join("file.txt"), "side change\n").unwrap();
    git_stage(dir.path(), &["file.txt".into()]).unwrap();
    git.in_dir(dir.path())
        .args(["commit", "-m", "Side change"])
        .run()
        .unwrap();

    git_switch_branch(dir.path(), "main", false).unwrap();
    let conflict = git_merge(dir.path(), "side", false, false).unwrap();
    assert_eq!(conflict.outcome.as_deref(), Some("conflicts"));
    assert_eq!(conflict.conflicted_files, vec!["file.txt"]);

    undo_recovery_point(dir.path(), &conflict.recovery_point.unwrap().id).unwrap();
    assert_eq!(
        git.in_dir(dir.path())
            .args(["rev-parse", "HEAD"])
            .run()
            .unwrap()
            .text(),
        main_before_conflict
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("file.txt")).unwrap(),
        "main change\n"
    );
}

#[test]
fn stash_save_drop_and_undo_plus_tags_and_remotes() {
    let dir = tempfile::tempdir().unwrap();
    init_repo(dir.path());
    std::fs::write(dir.path().join("file.txt"), "stashed edit\n").unwrap();
    git_stash_save(dir.path(), Some("WIP edit"), false).unwrap();
    assert_eq!(git_stash_list(dir.path()).unwrap().len(), 1);

    let dropped = git_stash_drop(dir.path(), 0).unwrap();
    assert_eq!(git_stash_list(dir.path()).unwrap().len(), 0);
    undo_recovery_point(dir.path(), &dropped.recovery_point.unwrap().id).unwrap();
    assert_eq!(git_stash_list(dir.path()).unwrap().len(), 1);

    git_tag_create(dir.path(), "v1.0.0", None, Some("First release")).unwrap();
    assert_eq!(git_tags_list(dir.path()).unwrap().len(), 1);
    let tag_del = git_tag_delete(dir.path(), "v1.0.0").unwrap();
    assert_eq!(git_tags_list(dir.path()).unwrap().len(), 0);
    undo_recovery_point(dir.path(), &tag_del.recovery_point.unwrap().id).unwrap();
    assert_eq!(git_tags_list(dir.path()).unwrap().len(), 1);

    git_remote_add(dir.path(), "upstream", "https://example.com/repo.git").unwrap();
    assert_eq!(git_remotes_list(dir.path()).unwrap().len(), 1);
    git_remote_rename(dir.path(), "upstream", "origin").unwrap();
    assert_eq!(git_remotes_list(dir.path()).unwrap()[0].name, "origin");
    git_remote_remove(dir.path(), "origin").unwrap();
    assert!(git_remotes_list(dir.path()).unwrap().is_empty());

    assert!(!list_recovery_points(dir.path()).unwrap().is_empty());
    assert!(!git_commits(
        dir.path(),
        &CommitQuery {
            limit: 20,
            all: true,
            ..Default::default()
        }
    )
    .unwrap().is_empty());
}

#[test]
fn force_push_uses_force_with_lease_and_refuses_when_someone_else_pushed() {
    let bare = tempfile::tempdir().unwrap();
    let clone_a = tempfile::tempdir().unwrap();
    let clone_b = tempfile::tempdir().unwrap();
    let git = Git::find().unwrap();
    git.in_dir(bare.path()).args(["init", "--bare"]).run().unwrap();

    init_repo(clone_a.path());
    git_remote_add(clone_a.path(), "origin", bare.path().to_str().unwrap()).unwrap();
    git_push_safe(clone_a.path(), Some("origin"), Some("main"), false, true).unwrap();

    git.in_dir(clone_b.path()).args(["init", "-b", "main"]).run().unwrap();
    git.in_dir(clone_b.path())
        .args(["config", "user.name", "Other"])
        .run()
        .unwrap();
    git.in_dir(clone_b.path())
        .args(["config", "user.email", "o@example.com"])
        .run()
        .unwrap();
    git_remote_add(clone_b.path(), "origin", bare.path().to_str().unwrap()).unwrap();
    git_fetch(clone_b.path(), Some("origin"), false).unwrap();
    git.in_dir(clone_b.path())
        .args(["reset", "--hard", "origin/main"])
        .run()
        .unwrap();
    std::fs::write(clone_b.path().join("other.txt"), "teammate\n").unwrap();
    git_stage(clone_b.path(), &["other.txt".into()]).unwrap();
    git.in_dir(clone_b.path())
        .args(["commit", "-m", "Teammate commit"])
        .run()
        .unwrap();
    git_push_safe(clone_b.path(), Some("origin"), Some("main"), false, false).unwrap();

    std::fs::write(clone_a.path().join("file.txt"), "local amend\n").unwrap();
    git_commit_amend(clone_a.path(), Some("Local amend"), true).unwrap();

    let refused = git_push_safe(clone_a.path(), Some("origin"), Some("main"), true, false);
    assert!(refused.is_err());

    git_fetch(clone_a.path(), Some("origin"), false).unwrap();
    git_push_safe(clone_a.path(), Some("origin"), Some("main"), true, false).unwrap();
}
