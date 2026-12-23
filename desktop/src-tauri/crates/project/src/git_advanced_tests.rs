use std::path::Path;
use std::process::Command;

use super::*;
use crate::git_rebase::{git_rebase_plan, git_rebase_start, git_reset, RebaseAction};
use crate::git_recovery::undo_recovery_point;

fn git_cmd(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Tester")
        .env("GIT_AUTHOR_EMAIL", "tester@example.com")
        .env("GIT_COMMITTER_NAME", "Tester")
        .env("GIT_COMMITTER_EMAIL", "tester@example.com")
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn init_repo(dir: &Path) {
    git_cmd(dir, &["init", "-b", "main"]);
    git_cmd(dir, &["config", "user.name", "Tester"]);
    git_cmd(dir, &["config", "user.email", "tester@example.com"]);
    std::fs::write(dir.join("app.txt"), "line1\nline2\n").unwrap();
    git_cmd(dir, &["add", "."]);
    git_cmd(dir, &["commit", "-m", "initial commit"]);
}

#[test]
fn interactive_rebase_reorders_squashes_drops_and_undoes_cleanly() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    init_repo(root);
    let base_sha = git_cmd(root, &["rev-parse", "HEAD"]);

    std::fs::write(root.join("a.txt"), "a\n").unwrap();
    git_cmd(root, &["add", "."]);
    git_cmd(root, &["commit", "-m", "commit A"]);

    std::fs::write(root.join("b.txt"), "b\n").unwrap();
    git_cmd(root, &["add", "."]);
    git_cmd(root, &["commit", "-m", "commit B"]);

    std::fs::write(root.join("c.txt"), "c\n").unwrap();
    git_cmd(root, &["add", "."]);
    git_cmd(root, &["commit", "-m", "commit C"]);

    let before_head = git_cmd(root, &["rev-parse", "HEAD"]);
    let mut plan = git_rebase_plan(root, &base_sha, None).expect("plan");
    assert_eq!(plan.len(), 3);
    // Reorder C first (reworded), fold A into C (squash), drop B!
    plan[2].action = RebaseAction::Reword;
    plan[2].new_message = Some("commit C reworded".into());
    plan[0].action = RebaseAction::Squash;
    plan[1].action = RebaseAction::Drop;
    let custom = vec![plan[2].clone(), plan[0].clone(), plan[1].clone()];

    let res = git_rebase_start(root, &base_sha, None, custom).expect("rebase");
    let rec = res.recovery_point.expect("recovery point saved");

    // b.txt was dropped, a.txt & c.txt kept, and history collapsed to 1 commit on top of base!
    assert!(!root.join("b.txt").exists());
    assert!(root.join("a.txt").exists());
    assert!(root.join("c.txt").exists());
    let log = git_cmd(root, &["log", "--format=%s", &format!("{base_sha}..HEAD")]);
    assert!(log.contains("commit C reworded"));

    // Undo recovery point restores the exact 3-commit history AND b.txt!
    undo_recovery_point(root, &rec.id, None).expect("undo rebase");
    assert_eq!(git_cmd(root, &["rev-parse", "HEAD"]), before_head);
    assert!(root.join("b.txt").exists());
}

#[test]
fn reset_hard_saves_recovery_point_and_undo_restores_commit_and_dirty_file() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    init_repo(root);
    let first = git_cmd(root, &["rev-parse", "HEAD"]);

    std::fs::write(root.join("app.txt"), "line1\nline2\nline3\n").unwrap();
    git_cmd(root, &["add", "."]);
    git_cmd(root, &["commit", "-m", "second commit"]);
    let second = git_cmd(root, &["rev-parse", "HEAD"]);

    // Make dirty uncommitted change before hard reset
    std::fs::write(root.join("app.txt"), "line1\nline2\nline3\nunsaved\n").unwrap();

    let res = git_reset(root, &first, "hard").expect("hard reset");
    let rec = res.recovery_point.expect("recovery point");
    assert_eq!(git_cmd(root, &["rev-parse", "HEAD"]), first);

    undo_recovery_point(root, &rec.id, None).expect("undo reset");
    assert_eq!(git_cmd(root, &["rev-parse", "HEAD"]), second);
    assert!(std::fs::read_to_string(root.join("app.txt"))
        .unwrap()
        .contains("unsaved"));
}

#[test]
fn blame_file_history_worktrees_bisect_and_lost_commit_recovery() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    init_repo(root);
    let c1 = git_cmd(root, &["rev-parse", "HEAD"]);

    std::fs::write(root.join("app.txt"), "line1\nline2-edited\n").unwrap();
    git_cmd(root, &["add", "."]);
    git_cmd(root, &["commit", "-m", "edit line 2"]);
    let c2 = git_cmd(root, &["rev-parse", "HEAD"]);

    // Blame
    let blame = git_file_blame(root, "app.txt").expect("blame");
    assert_eq!(blame.len(), 2);
    assert_eq!(blame[0].sha, c1);
    assert_eq!(blame[1].sha, c2);

    // File history
    let hist = git_file_history(root, "app.txt", 10).expect("history");
    assert_eq!(hist.len(), 2);
    assert_eq!(hist[0].sha, c2);

    // Bisect start + reset
    let bis = git_bisect_start(root, &c2, &c1).expect("bisect start");
    assert!(bis.active);
    let bis_done = git_bisect_reset(root).expect("bisect reset");
    assert!(!bis_done.active);

    // Worktrees add, list, remove
    let wt_dir = tempfile::tempdir().unwrap();
    let wt_path = wt_dir.path().join("wt-feature");
    git_worktree_add(root, wt_path.to_str().unwrap(), "feat-wt", true).expect("wt add");
    let wts = git_worktree_list(root).expect("wt list");
    assert_eq!(wts.len(), 2);
    git_worktree_remove(root, wt_path.to_str().unwrap(), true).expect("wt remove");

    // Lost commits recovery: reset back to c1 so c2 is only in reflog, then recover c2 into a branch!
    git_reset(root, &c1, "hard").expect("reset to c1");
    let lost = git_lost_commits(root, 20).expect("lost commits");
    assert!(lost.iter().any(|item| item.sha == c2));
    git_recover_commit(root, &c2, "recovered-c2").expect("recover");
    assert_eq!(git_cmd(root, &["rev-parse", "recovered-c2"]), c2);
}

#[test]
fn bisect_names_the_first_bad_commit() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    init_repo(root);
    let good = git_cmd(root, &["rev-parse", "HEAD"]);
    let mut shas = Vec::new();
    for number in 0..6 {
        std::fs::write(root.join("app.txt"), format!("{number}\n")).unwrap();
        git_cmd(root, &["commit", "-qam", &format!("change {number}")]);
        shas.push(git_cmd(root, &["rev-parse", "HEAD"]));
    }
    let mut status = git_bisect_start(root, "HEAD", &good).unwrap();
    assert!(git_bisect_start(root, "HEAD", &good).is_err());
    for _ in 0..6 {
        if status.culprit.is_some() {
            break;
        }
        assert!(status
            .message
            .as_ref()
            .unwrap()
            .contains("Test this commit"));
        let number: u32 = std::fs::read_to_string(root.join("app.txt"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        status = git_bisect_mark(root, if number >= 3 { "bad" } else { "good" }).unwrap();
    }
    assert_eq!(status.culprit.as_ref(), Some(&shas[3]));
    assert!(status.message.unwrap().contains("change 3"));
    // The answer is still there after the page opens again.
    assert_eq!(
        git_bisect_status(root).unwrap().culprit.as_ref(),
        Some(&shas[3])
    );
    let ended = git_bisect_reset(root).unwrap();
    assert!(!ended.active && ended.culprit.is_none());
    assert_eq!(git_cmd(root, &["branch", "--show-current"]), "main");
}
