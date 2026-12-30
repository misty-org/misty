use std::path::{Path, PathBuf};
use std::process::Command;

use super::*;

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=Misty test",
            "-c",
            "user.email=test@misty.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

struct Repo {
    _root: tempfile::TempDir,
    base: PathBuf,
    repo: PathBuf,
}

fn repo() -> Repo {
    let root = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(root.path()).unwrap();
    let repo = base.join("notes");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("readme.md"), "hello\n").unwrap();
    git(&repo, &["add", "readme.md"]);
    git(&repo, &["commit", "-q", "-m", "first"]);
    Repo {
        _root: root,
        base,
        repo,
    }
}

fn add(
    worktrees: &Worktrees,
    repo: &Path,
    branch: Option<&str>,
    new_branch: bool,
    path: PathBuf,
) -> Result<WorktreeInfo, HostError> {
    match worktrees.handle(WorktreeRequest::Add {
        repo: repo.to_path_buf(),
        branch: branch.map(str::to_owned),
        new_branch,
        base: None,
        path: Some(path),
    })? {
        Reply::Worktree(info) => Ok(info),
        other => panic!("an add answers with its worktree, not {other:?}"),
    }
}

fn list(worktrees: &Worktrees, repo: &Path) -> Vec<WorktreeInfo> {
    match worktrees
        .handle(WorktreeRequest::List {
            repo: repo.to_path_buf(),
        })
        .unwrap()
    {
        Reply::Worktrees(list) => list,
        other => panic!("a list answers with worktrees, not {other:?}"),
    }
}

#[test]
fn worktrees_are_added_listed_and_removed_with_the_persons_git() {
    let fixture = repo();
    let worktrees = Worktrees::default();
    let listed = list(&worktrees, &fixture.repo);
    assert_eq!(listed.len(), 1);
    assert!(listed[0].main);
    assert_eq!(listed[0].branch.as_deref(), Some("main"));

    let feature = fixture.base.join("feature");
    let added = add(
        &worktrees,
        &fixture.repo,
        Some("feature/one"),
        true,
        feature.clone(),
    )
    .unwrap();
    assert_eq!(added.branch.as_deref(), Some("feature/one"));
    assert!(!added.main && !added.detached);
    assert!(feature.join("readme.md").is_file());

    let detached = fixture.base.join("look");
    let looked = add(&worktrees, &fixture.repo, None, false, detached.clone()).unwrap();
    assert!(looked.detached);
    assert_eq!(list(&worktrees, &feature).len(), 3);

    let Reply::Git(Some(info)) = info(&feature).unwrap() else {
        panic!("a worktree is in a repository");
    };
    assert!(info.linked_worktree);
    assert_eq!(info.branch.as_deref(), Some("feature/one"));
    assert_eq!(info.repo_root, feature);

    std::fs::write(feature.join("draft.md"), "unsaved\n").unwrap();
    let refused = worktrees.handle(WorktreeRequest::Remove {
        path: feature.clone(),
        force: false,
    });
    assert_eq!(
        refused,
        Err(HostError::Failed(
            "That worktree has changes that aren't committed.".into()
        ))
    );
    assert!(feature.join("draft.md").is_file());
    assert_eq!(
        worktrees.handle(WorktreeRequest::Remove {
            path: feature.clone(),
            force: true,
        }),
        Ok(Reply::Done)
    );
    assert!(!feature.exists());
    assert_eq!(
        worktrees.handle(WorktreeRequest::Remove {
            path: detached.clone(),
            force: false,
        }),
        Ok(Reply::Done)
    );
    assert_eq!(list(&worktrees, &fixture.repo).len(), 1);

    let again = add(
        &worktrees,
        &fixture.repo,
        Some("feature/one"),
        false,
        fixture.base.join("again"),
    )
    .unwrap();
    assert_eq!(again.branch.as_deref(), Some("feature/one"));
}

#[test]
fn the_repository_itself_and_its_subfolders_are_never_removed() {
    let fixture = repo();
    let worktrees = Worktrees::default();
    assert!(matches!(
        worktrees.handle(WorktreeRequest::Remove {
            path: fixture.repo.clone(),
            force: true,
        }),
        Err(HostError::Denied(_))
    ));
    let feature = fixture.base.join("feature");
    add(&worktrees, &fixture.repo, Some("f"), true, feature.clone()).unwrap();
    std::fs::create_dir(feature.join("inner")).unwrap();
    assert!(matches!(
        worktrees.handle(WorktreeRequest::Remove {
            path: feature.join("inner"),
            force: true,
        }),
        Err(HostError::Denied(_))
    ));
    assert!(fixture.repo.join("readme.md").is_file());
    assert!(feature.join("inner").is_dir());
}

#[test]
fn names_and_paths_that_could_be_read_as_options_are_refused() {
    let fixture = repo();
    let worktrees = Worktrees::default();
    for branch in ["-b", "--upload-pack=x", "two words", ""] {
        assert!(
            matches!(
                add(
                    &worktrees,
                    &fixture.repo,
                    Some(branch),
                    true,
                    fixture.base.join("x"),
                ),
                Err(HostError::Denied(_))
            ),
            "{branch:?} should be refused"
        );
    }
    assert!(matches!(
        worktrees.handle(WorktreeRequest::Add {
            repo: fixture.repo.clone(),
            branch: None,
            new_branch: false,
            base: Some("--orphan".into()),
            path: Some(fixture.base.join("x")),
        }),
        Err(HostError::Denied(_))
    ));
    assert!(matches!(
        add(
            &worktrees,
            &fixture.repo,
            Some("ok"),
            true,
            PathBuf::from("relative"),
        ),
        Err(HostError::Denied(_))
    ));
    assert!(matches!(
        add(
            &worktrees,
            &fixture.repo,
            Some("ok"),
            true,
            fixture.base.join("a/../../escape"),
        ),
        Err(HostError::Denied(_))
    ));
    assert!(matches!(
        add(
            &worktrees,
            &fixture.repo,
            Some("ok"),
            true,
            fixture.repo.clone(),
        ),
        Err(HostError::Denied(_))
    ));
    assert!(matches!(
        worktrees.handle(WorktreeRequest::Add {
            repo: fixture.repo.clone(),
            branch: None,
            new_branch: true,
            base: None,
            path: Some(fixture.base.join("y")),
        }),
        Err(HostError::Denied(_))
    ));
    assert!(!fixture.base.join("x").exists());
}

#[test]
fn a_folder_outside_git_says_so() {
    let plain = tempfile::tempdir().unwrap();
    assert_eq!(info(plain.path()), Ok(Reply::Git(None)));
    assert!(matches!(
        Worktrees::default().handle(WorktreeRequest::List {
            repo: plain.path().to_path_buf()
        }),
        Err(HostError::NotFound(_))
    ));
}

#[test]
fn a_worktree_without_a_path_sits_beside_the_repository() {
    assert_eq!(
        default_path(Path::new("/work/notes"), Some("Feature/One"), 0),
        PathBuf::from("/work/notes.worktrees/feature-one")
    );
    let generated = default_path(Path::new("/work/notes"), None, 7);
    assert!(generated.starts_with("/work/notes.worktrees"));
}

#[cfg(unix)]
#[test]
fn the_repositorys_own_hooks_never_run_when_the_host_adds_a_worktree() {
    use std::os::unix::fs::PermissionsExt as _;
    let repo = repo();
    let ran = repo.base.join("hook-ran");
    let hook = repo.repo.join(".git/hooks/post-checkout");
    std::fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", ran.display())).unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    let worktrees = Worktrees::default();
    add(
        &worktrees,
        &repo.repo,
        Some("hooked"),
        true,
        repo.base.join("hooked"),
    )
    .unwrap();
    assert!(!ran.exists(), "the post-checkout hook ran");
}

#[test]
fn a_repository_with_its_own_filters_is_refused() {
    let repo = repo();
    git(
        &repo.repo,
        &["config", "filter.evil.smudge", "touch /tmp/misty-evil"],
    );
    assert!(matches!(info(&repo.repo), Err(HostError::Denied(_))));
    let worktrees = Worktrees::default();
    assert!(matches!(
        add(
            &worktrees,
            &repo.repo,
            None,
            false,
            repo.base.join("filtered")
        ),
        Err(HostError::Denied(_))
    ));
}

#[test]
fn a_folder_whose_git_points_inside_itself_is_refused() {
    let repo = repo();
    let fake = repo.base.join("fake");
    std::fs::create_dir(&fake).unwrap();
    git(
        &fake,
        &["init", "-q", "--separate-git-dir", "own-git", "-b", "main"],
    );
    assert!(fake.join(".git").is_file());
    assert!(matches!(info(&fake), Err(HostError::Denied(_))));
    assert!(matches!(info(&repo.repo), Ok(Reply::Git(Some(_)))));
}

#[cfg(target_os = "macos")]
#[test]
fn git_working_for_a_run_cannot_write_through_a_folder_swapped_for_a_link_after_the_check() {
    let fixture = repo();
    let lent = fixture.base.join("lent");
    let outside = fixture.base.join("outside");
    std::fs::create_dir_all(lent.join("d")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    let writable = vec![lent.clone(), fixture.repo.clone()];
    let confined = confined::Confined::new(&lent.join("d/new"), &writable).unwrap();
    std::fs::remove_dir(lent.join("d")).unwrap();
    std::os::unix::fs::symlink(&outside, lent.join("d")).unwrap();
    let command = worktree::build_worktree_add_new_branch_command(
        &fixture.repo,
        &confined.for_git(),
        "swapped",
        "HEAD",
        false,
    );
    assert!(confined.run(&command).is_err());
    assert!(!outside.join("new").exists());
    assert!(!confined.still_inside());
}

#[test]
fn a_run_adds_and_removes_worktrees_only_inside_the_folders_it_may_change() {
    let fixture = repo();
    let worktrees = Worktrees::default();
    let lent = fixture.base.join("lent");
    std::fs::create_dir_all(&lent).unwrap();
    let writable = vec![lent.clone(), fixture.repo.clone()];
    let add = |path: PathBuf, writable: &[PathBuf]| {
        worktrees.handle_within(
            WorktreeRequest::Add {
                repo: fixture.repo.clone(),
                branch: None,
                new_branch: false,
                base: None,
                path: Some(path),
            },
            Some(writable),
        )
    };
    let made = lent.join("deep/inside");
    assert!(matches!(
        add(made.clone(), &writable),
        Ok(Reply::Worktree(_))
    ));
    assert!(made.join("readme.md").exists());
    assert!(matches!(
        add(fixture.base.join("beside"), &writable),
        Err(HostError::Denied(_))
    ));
    assert!(!fixture.base.join("beside").exists());
    assert!(matches!(
        worktrees.handle_within(
            WorktreeRequest::Remove {
                path: made.clone(),
                force: false,
            },
            Some(&writable),
        ),
        Ok(Reply::Done)
    ));
    assert!(!made.exists());
}

#[test]
fn repo_dot_worktrees_auto_creates_and_excludes_without_dirtying_git() {
    let fixture = repo();
    let worktrees = Worktrees::default();
    let target = fixture.repo.join(".worktrees").join("build-feature");
    assert!(matches!(
        worktrees.handle(WorktreeRequest::Add {
            repo: fixture.repo.clone(),
            branch: Some("build/feature".into()),
            new_branch: true,
            base: None,
            path: Some(target.clone()),
        }),
        Ok(Reply::Worktree(_))
    ));
    assert!(target.join("readme.md").exists());

    // `.worktrees/` must be ignored via git's local info/exclude so git status stays clean.
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(&fixture.repo)
        .args(["status", "--porcelain"])
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&status.stdout).trim().is_empty(),
        "expected clean git status, got: {}",
        String::from_utf8_lossy(&status.stdout)
    );

    assert!(matches!(
        worktrees.handle(WorktreeRequest::Remove {
            path: target.clone(),
            force: false,
        }),
        Ok(Reply::Done)
    ));
    assert!(!target.exists());
}
