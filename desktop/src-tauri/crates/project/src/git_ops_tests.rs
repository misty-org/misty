use std::path::Path;

use super::*;
use crate::git::{CheckoutGuard, Git};
use crate::test_repo::TestRepo;

#[test]
fn commit_pull_and_discard_follow_what_the_person_picked() {
    let remote = tempfile::tempdir().unwrap();
    let repo = TestRepo::new();
    let root = repo.path();
    repo.git(&[
        "init",
        "--bare",
        "-q",
        "-b",
        "main",
        remote.path().to_str().unwrap(),
    ]);
    repo.git(&["remote", "add", "origin", remote.path().to_str().unwrap()]);
    repo.git(&["push", "-q", "-u", "origin", "main"]);

    std::fs::write(root.join("a.txt"), "a\n").unwrap();
    std::fs::write(root.join("b.txt"), "b\n").unwrap();
    assert!(git_commit(root, "nothing staged", Some(CommitSelection::Staged), false).is_err());
    git_stage(root, &["a.txt".into()]).unwrap();
    assert!(git_commit(root, "stale", Some(CommitSelection::All), false).is_err());
    assert!(git_commit(root, "  ", Some(CommitSelection::Staged), false).is_err());
    git_commit(root, "add a", Some(CommitSelection::Staged), false).unwrap();
    assert_eq!(
        repo.git(&["show", "--name-only", "--format=%s"]),
        "add a\n\na.txt"
    );
    assert_eq!(git_status(root).unwrap().entries.len(), 1);

    std::fs::write(root.join("a.txt"), "changed\n").unwrap();
    git_discard(root, "a.txt", false).unwrap();
    assert_eq!(repo.read("a.txt"), "a\n");
    assert!(git_discard(root, "a.txt", true).is_err());
    git_discard(root, "b.txt", true).unwrap();
    assert!(!root.join("b.txt").exists());

    // Someone else's commit arrives, then both sides move.
    let other = tempfile::tempdir().unwrap();
    repo.git(&["push", "-q"]);
    repo.git(&[
        "clone",
        "-q",
        remote.path().to_str().unwrap(),
        other.path().to_str().unwrap(),
    ]);
    let elsewhere = TestRepo::at(other);
    elsewhere.commit("theirs.txt", "1\n", "theirs");
    elsewhere.git(&["push", "-q"]);
    git_pull(root).unwrap();
    assert!(root.join("theirs.txt").exists());
    elsewhere.commit("theirs.txt", "2\n", "theirs again");
    elsewhere.git(&["push", "-q"]);
    repo.commit("mine.txt", "m\n", "mine");
    assert!(git_pull(root).unwrap_err().contains("Merge or rebase"));
}

#[test]
fn a_failing_hook_stops_the_commit_and_says_why() {
    let repo = TestRepo::new();
    let root = repo.path();
    repo.hook("pre-commit", "echo 'lint: 3 problems' >&2; exit 1");
    std::fs::write(root.join("a.txt"), "a\n").unwrap();
    let before = repo.git(&["rev-parse", "HEAD"]);
    let error = git_commit(root, "x", Some(CommitSelection::All), false).unwrap_err();
    assert!(error.contains("lint: 3 problems"), "{error}");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), before);
}

#[test]
fn a_folder_inside_the_repository_uses_repository_paths() {
    let repo = TestRepo::new();
    repo.commit("app/one.txt", "1\n", "one");
    repo.commit("one.txt", "top\n", "top one");
    let app = repo.path().join("app");
    std::fs::write(app.join("one.txt"), "2\n").unwrap();
    std::fs::write(repo.path().join("one.txt"), "top 2\n").unwrap();

    let status = git_status(&app).unwrap();
    assert_eq!(status.prefix, "app/");
    let mut paths: Vec<_> = status.entries.iter().map(|e| e.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(paths, ["app/one.txt", "one.txt"]);

    git_stage(&app, &["app/one.txt".into()]).unwrap();
    assert_eq!(
        repo.git(&["diff", "--cached", "--name-only"]),
        "app/one.txt"
    );
    git_unstage(&app, &["app/one.txt".into()]).unwrap();
    assert_eq!(repo.git(&["diff", "--cached", "--name-only"]), "");
    git_discard(&app, "app/one.txt", false).unwrap();
    assert_eq!(repo.read("app/one.txt"), "1\n");
    assert_eq!(repo.read("one.txt"), "top 2\n");
}

#[test]
fn search_reads_the_whole_history_and_hides_recovery_points() {
    let repo = TestRepo::new();
    let root = repo.path();
    repo.commit("a.txt", "needle\n", "the needle commit");
    let hidden = repo.git(&["rev-parse", "HEAD"]);
    for n in 0..5 {
        repo.commit("a.txt", &format!("{n}\n"), &format!("change {n}"));
    }
    let find = |text: &str| {
        git_commits(
            root,
            &CommitQuery {
                limit: 2,
                all: true,
                search: Some(text),
                ..Default::default()
            },
        )
        .unwrap()
        .into_iter()
        .map(|c| c.subject)
        .collect::<Vec<_>>()
    };
    assert_eq!(find("NEEDLE"), ["the needle commit"]);
    assert_eq!(find(&hidden[..8]), ["the needle commit"]);
    assert_eq!(find("Tester").len(), 2);
    assert_eq!(find("main"), ["change 4"]);
    assert!(find("--output=x").is_empty());

    repo.git(&["checkout", "-q", "--detach"]);
    repo.commit("b.txt", "b\n", "only a recovery point has this");
    let lone = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["checkout", "-q", "main"]);
    repo.git(&["update-ref", "refs/misty-recovery/x/head", &lone]);
    let all = git_commits(
        root,
        &CommitQuery {
            limit: 100,
            all: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(all.iter().all(|c| c.sha != lone));
    assert!(find("only a recovery").is_empty());
}

#[test]
fn a_repositorys_own_programs_never_run() {
    let repo = TestRepo::new();
    let root = repo.path();
    let ran = root.join("ran");
    let run = format!("touch '{}'; cat", ran.display());
    std::fs::write(
        root.join(".gitattributes"),
        "*.txt filter=own diff=own merge=own\n",
    )
    .unwrap();
    repo.commit("a.txt", "one\n", "a");
    for key in [
        "filter.own.clean",
        "filter.own.smudge",
        "diff.own.textconv",
        "diff.own.command",
    ] {
        repo.git(&["config", key, &run]);
    }
    repo.git(&["config", "filter.own.required", "true"]);
    repo.git(&[
        "config",
        "merge.own.driver",
        &format!("touch '{}'", ran.display()),
    ]);
    let _ = std::fs::remove_file(&ran);

    std::fs::write(root.join("a.txt"), "two\n").unwrap();
    git_status(root).unwrap();
    assert!(git_working_diff(root, "all").unwrap().contains("+two"));
    crate::git_advanced::git_file_blame(root, "a.txt").unwrap();
    // Skipping a filter could commit the wrong bytes, so writing refuses instead.
    assert!(git_stage(root, &["a.txt".into()])
        .unwrap_err()
        .contains("own"));
    assert!(!ran.exists());

    for key in [
        "filter.own.clean",
        "filter.own.smudge",
        "filter.own.required",
    ] {
        repo.git(&["config", "--unset", key]);
    }
    for (key, value) in [
        ("filter.lfs.clean", "git-lfs clean -- %f"),
        ("filter.lfs.smudge", "git-lfs smudge --skip -- %f"),
        ("filter.lfs.process", "git-lfs filter-process"),
    ] {
        repo.git(&["config", key, value]);
    }
    let git = Git::find().unwrap();
    assert!(git.repo_programs(root).filters.is_empty());
    git_stage(root, &["a.txt".into()]).unwrap();
}

#[test]
fn one_lock_covers_the_checkout_and_other_programs() {
    let repo = TestRepo::new();
    let root: &Path = repo.path();
    std::fs::create_dir(root.join("src")).unwrap();
    let held = CheckoutGuard::acquire(root).unwrap();
    assert!(CheckoutGuard::acquire(&root.join("src")).is_err());
    assert!(git_stage(root, &[]).is_err());
    drop(held);
    git_stage(root, &[]).unwrap();

    // Another program holds only the lock file.
    let file = std::fs::File::create(root.join(".git/misty-write.lock")).unwrap();
    file.lock().unwrap();
    assert!(CheckoutGuard::acquire(root).is_err());
    file.unlock().unwrap();
    assert!(CheckoutGuard::acquire(root).is_ok());
}

#[test]
fn a_shared_lock_covers_nested_actions_and_no_others() {
    let repo = TestRepo::new();
    std::fs::write(repo.path().join("a.txt"), "a\n").unwrap();
    let guard = CheckoutGuard::acquire(repo.path()).unwrap();
    assert!(git_stage(repo.path(), &["a.txt".into()]).is_err());
    guard.share(|| {
        git_stage(repo.path(), &["a.txt".into()]).unwrap();
        // The nested action must not free the lock for everyone.
        let path = repo.path().to_owned();
        assert!(
            std::thread::spawn(move || CheckoutGuard::acquire(&path).is_err())
                .join()
                .unwrap()
        );
    });
    assert!(CheckoutGuard::acquire(repo.path()).is_err());
    let brief = std::time::Duration::from_millis(120);
    assert!(CheckoutGuard::wait(repo.path(), brief).is_err());
    drop(guard);
    assert!(CheckoutGuard::wait(repo.path(), brief).is_ok());
}

#[test]
fn a_repositorys_own_filter_runs_only_where_the_person_trusts_it() {
    let repo = TestRepo::new();
    repo.git(&["config", "filter.shout.clean", "tr a-z A-Z"]);
    std::fs::write(repo.path().join(".gitattributes"), "*.txt filter=shout\n").unwrap();
    std::fs::write(repo.path().join("b.txt"), "quiet\n").unwrap();
    assert!(git_stage(repo.path(), &["b.txt".into()]).is_err());
    crate::git::with_trusted_programs(|| git_stage(repo.path(), &["b.txt".into()])).unwrap();
    assert_eq!(repo.git(&["show", ":b.txt"]).trim(), "QUIET");
    assert!(git_stage(repo.path(), &["b.txt".into()]).is_err());
}

#[test]
fn a_failed_push_keeps_the_commit_and_says_so_apart() {
    let repo = TestRepo::new();
    repo.git(&["remote", "add", "origin", "./nowhere"]);
    std::fs::write(repo.path().join("a.txt"), "a\n").unwrap();
    let (_, pushed) =
        git_commit_and_push(repo.path(), "Add a", Some(CommitSelection::All), false).unwrap();
    assert!(pushed.is_err());
    assert_eq!(repo.git(&["log", "-1", "--format=%s"]).trim(), "Add a");
    assert!(
        git_commit_and_push(repo.path(), "Empty", Some(CommitSelection::Staged), false).is_err()
    );
}
