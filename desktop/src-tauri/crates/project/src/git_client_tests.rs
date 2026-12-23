use std::path::Path;

use crate::git::Git;
use crate::git_client::*;
use crate::git_ops::{git_branches, git_commits, git_stage, git_switch_branch, CommitQuery};
use crate::git_preview::{preview_history_action, GitPreviewRequest};
use crate::git_recovery::{list_recovery_points, undo_recovery_point};
use crate::test_repo::TestRepo;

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

    undo_recovery_point(dir.path(), &point.id, None).unwrap();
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

    undo_recovery_point(dir.path(), &deleted.recovery_point.unwrap().id, None).unwrap();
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
    undo_recovery_point(dir.path(), &renamed.recovery_point.unwrap().id, None).unwrap();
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
    let merged = git_merge(
        dir.path(),
        "side",
        MergeOptions {
            no_ff: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(merged.outcome.as_deref(), Some("merged"));
    assert!(dir.path().join("side.txt").exists());

    undo_recovery_point(dir.path(), &merged.recovery_point.unwrap().id, None).unwrap();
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
    let conflict = git_merge(dir.path(), "side", MergeOptions::default()).unwrap();
    assert_eq!(conflict.outcome.as_deref(), Some("conflicts"));
    assert_eq!(conflict.conflicted_files, vec!["file.txt"]);

    undo_recovery_point(dir.path(), &conflict.recovery_point.unwrap().id, None).unwrap();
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

    let dropped = git_stash_drop(dir.path(), 0, None).unwrap();
    assert_eq!(git_stash_list(dir.path()).unwrap().len(), 0);
    undo_recovery_point(dir.path(), &dropped.recovery_point.unwrap().id, None).unwrap();
    assert_eq!(git_stash_list(dir.path()).unwrap().len(), 1);

    git_tag_create(dir.path(), "v1.0.0", None, Some("First release")).unwrap();
    assert_eq!(git_tags_list(dir.path()).unwrap().len(), 1);
    let tag_del = git_tag_delete(dir.path(), "v1.0.0").unwrap();
    assert_eq!(git_tags_list(dir.path()).unwrap().len(), 0);
    undo_recovery_point(dir.path(), &tag_del.recovery_point.unwrap().id, None).unwrap();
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
    .unwrap()
    .is_empty());
}

#[test]
fn force_push_replaces_only_what_the_person_saw_and_undo_puts_it_back() {
    let bare = tempfile::tempdir().unwrap();
    let remote = bare.path().to_str().unwrap();
    let mine = TestRepo::new();
    mine.git(&["init", "-q", "--bare", "-b", "main", remote]);
    git_remote_add(mine.path(), "origin", remote).unwrap();
    // A first push publishes the branch.
    git_push(mine.path(), PushOptions::default()).unwrap();
    assert_eq!(
        mine.git(&["rev-parse", "@{upstream}"]),
        mine.git(&["rev-parse", "HEAD"])
    );

    let theirs = TestRepo::at(tempfile::tempdir().unwrap());
    theirs.git(&["clone", "-q", remote, "."]);
    mine.write("file.txt", "amended\n");
    git_commit_amend(mine.path(), Some("amended"), true).unwrap();
    assert!(git_push(mine.path(), PushOptions::default()).is_err());

    let ask = GitPreviewRequest::ForcePush {
        remote: None,
        branch: None,
    };
    let seen = preview_history_action(mine.path(), &ask).unwrap();
    assert_eq!(seen.affected_commits.len(), 1);
    let token = seen.token.unwrap();
    let force = |expected| PushOptions {
        force: true,
        expected,
        ..Default::default()
    };
    assert!(
        git_push(mine.path(), force(None)).is_err(),
        "needs the preview"
    );

    // A teammate pushes and a background fetch brings it here. The old preview must not cover it.
    let teammate = theirs.commit("t.txt", "t\n", "teammate");
    theirs.git(&["push", "-q"]);
    git_fetch(mine.path(), None, false).unwrap();
    let error = git_push(mine.path(), force(Some(&token))).unwrap_err();
    assert!(error.contains("Someone else pushed"), "{error}");
    assert_eq!(
        mine.git(&["ls-remote", remote, "refs/heads/main"])
            .split('\t')
            .next(),
        Some(&*teammate)
    );
    assert!(
        list_recovery_points(mine.path()).unwrap().len() == 1,
        "only the amend"
    );

    mine.hook(
        "pre-push",
        "[ -f .git/allowed ] || { echo 'tests failed' >&2; exit 1; }",
    );
    let token = preview_history_action(mine.path(), &ask)
        .unwrap()
        .token
        .unwrap();
    assert_eq!(token, teammate);
    let refused = git_push(mine.path(), force(Some(&token))).unwrap_err();
    assert!(refused.contains("tests failed"), "{refused}");
    std::fs::write(mine.path().join(".git/allowed"), "").unwrap();
    let pushed = git_push(mine.path(), force(Some(&token))).unwrap();
    let there = || mine.git(&["ls-remote", remote, "refs/heads/main"])[..40].to_owned();
    assert_eq!(there(), mine.git(&["rev-parse", "HEAD"]));

    let id = pushed.recovery_point.unwrap().id;
    undo_recovery_point(mine.path(), &id, None).unwrap();
    assert_eq!(there(), teammate);

    // Undo leaves the remote alone once somebody else has pushed.
    let token = preview_history_action(mine.path(), &ask)
        .unwrap()
        .token
        .unwrap();
    let pushed = git_push(mine.path(), force(Some(&token))).unwrap();
    theirs.git(&["fetch", "-q"]);
    theirs.git(&["reset", "-q", "--hard", "origin/main"]);
    let newest = theirs.commit("t2.txt", "t2\n", "teammate again");
    theirs.git(&["push", "-q"]);
    let id = pushed.recovery_point.unwrap().id;
    let error = undo_recovery_point(mine.path(), &id, None).unwrap_err();
    assert!(error.contains("Someone has pushed"), "{error}");
    assert_eq!(there(), newest);
}

#[test]
fn a_tag_goes_to_the_remote_and_never_replaces_another() {
    let bare = tempfile::tempdir().unwrap();
    let remote = bare.path().to_str().unwrap();
    let repo = TestRepo::new();
    repo.git(&["init", "-q", "--bare", remote]);
    git_tag_create(repo.path(), "v1", None, None).unwrap();
    assert!(git_tag_push(repo.path(), "v1", None)
        .unwrap_err()
        .contains("Add a remote"));
    git_remote_add(repo.path(), "origin", remote).unwrap();
    git_tag_push(repo.path(), "v1", None).unwrap();
    assert!(repo
        .git(&["ls-remote", "--tags", remote])
        .contains("refs/tags/v1"));
    repo.commit("b.txt", "b\n", "b");
    repo.git(&["tag", "-f", "v1"]);
    let error = git_tag_push(repo.path(), "v1", Some("origin")).unwrap_err();
    assert!(error.contains("different tag"), "{error}");
}

#[test]
fn commit_details_name_renamed_and_unusual_files() {
    let repo = TestRepo::new();
    repo.commit("dir/café \"x\".txt", "one\ntwo\nthree\nfour\n", "add");
    repo.git(&["mv", "dir/café \"x\".txt", "dir/plain.txt"]);
    repo.commit("other.txt", "o\n", "rename");
    let detail = git_commit_details(&repo.path().join("dir"), "HEAD", None).unwrap();
    assert_eq!(detail.prefix, "dir/");
    let renamed = detail.files.iter().find(|file| file.status == "R").unwrap();
    assert_eq!(renamed.path, "dir/plain.txt");
    assert_eq!(renamed.previous_path.as_deref(), Some("dir/café \"x\".txt"));
    assert_eq!(
        detail
            .files
            .iter()
            .find(|f| f.path == "other.txt")
            .unwrap()
            .added,
        1
    );

    repo.write("dir/plain.txt", "changed\n");
    let diff = git_file_diff(&repo.path().join("dir"), "dir/plain.txt", false).unwrap();
    assert_eq!(diff.after.as_deref(), Some("changed\n"));
    assert!(diff.before.unwrap().starts_with("one"));
    assert!(diff.patch.contains("+changed"));
}
