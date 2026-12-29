use super::*;
use std::{fs, path::PathBuf};

fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    let git = crate::project::git::Git::find().map_err(|_| "no git")?;
    git.in_dir(root)
        .args(args)
        .run()
        .map(|_| ())
        .map_err(|e| e.plain(None))
}

fn open(root: &Path) -> Result<Repository, String> {
    open_scoped(root, &|_| Ok(()))
}

struct Fixture {
    _temp: tempfile::TempDir,
    root: PathBuf,
    initial: String,
    feature: String,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        for argv in [
            vec!["init", "--quiet", "-b", "trunk"],
            vec!["config", "user.name", "Misty fixture"],
            vec!["config", "user.email", "fixture@example.invalid"],
            vec!["config", "commit.gpgSign", "false"],
        ] {
            run(&root, &argv).unwrap();
        }
        let mut fixture = Self {
            _temp: temp,
            root,
            initial: String::new(),
            feature: String::new(),
        };
        fixture.initial = fixture.save("original");
        run(&fixture.root, &["switch", "-c", "feature"]).unwrap();
        fixture.feature = fixture.save("change");
        run(&fixture.root, &["switch", "trunk"]).unwrap();
        fixture
    }
    fn state(&self) -> CommitState {
        state(&open(&self.root).unwrap()).unwrap()
    }
    fn save(&self, data: &str) -> String {
        fs::write(self.root.join("file"), data).unwrap();
        run(&self.root, &["add", "file"]).unwrap();
        run(&self.root, &["commit", "-m", data]).unwrap();
        self.state().head
    }
    fn apply(&self, change: Change) -> Result<Outcome, String> {
        execute(&self.root, self.state(), change, |_| Ok(()))
    }
    fn pick(&self) -> Change {
        Change::CherryPick {
            sha: self.feature.clone(),
        }
    }
    fn conflict(&self) {
        self.save("trunk change");
        assert_eq!(self.apply(self.pick()), Ok(Outcome::Conflict));
        assert!(!self.state().paused.unwrap().can_continue);
    }
}

#[test]
fn creates_a_side_branch_without_switching_and_applies_and_reverts() {
    let f = Fixture::new();
    let branch = || Change::Branch {
        sha: f.feature.clone(),
        name: "version-a".into(),
    };
    assert_eq!(f.apply(branch()), Ok(Outcome::BranchCreated));
    assert!(f.apply(branch()).is_err());
    assert_eq!(f.state().branch.as_deref(), Some("trunk"));
    assert_eq!(f.state().head, f.initial);
    assert_eq!(
        open(&f.root)
            .unwrap()
            .refname_to_id("refs/heads/version-a")
            .unwrap()
            .to_string(),
        f.feature
    );
    assert_eq!(f.apply(f.pick()), Ok(Outcome::Applied));
    let picked = f.state().head;
    assert_eq!(fs::read_to_string(f.root.join("file")).unwrap(), "change");
    assert_eq!(f.apply(f.pick()), Ok(Outcome::Empty));
    assert!(f.state().paused.is_none());
    assert_eq!(
        f.apply(Change::Revert { sha: picked }),
        Ok(Outcome::Applied)
    );
    assert_eq!(fs::read_to_string(f.root.join("file")).unwrap(), "original");
}

#[test]
fn conflict_requires_review_and_staging_before_continue() {
    let f = Fixture::new();
    f.conflict();
    assert!(f.apply(Change::Continue {}).is_err());
    fs::write(f.root.join("file"), "resolved").unwrap();
    run(&f.root, &["add", "file"]).unwrap();
    assert!(f.state().paused.unwrap().can_continue);
    assert_eq!(f.apply(Change::Continue {}), Ok(Outcome::Applied));
    assert!(f.state().paused.is_none());
    assert_eq!(fs::read_to_string(f.root.join("file")).unwrap(), "resolved");
}

#[test]
fn abort_is_pinned_to_the_specific_run_and_resolution() {
    let f = Fixture::new();
    f.conflict();
    let first = f.state();
    fs::write(f.root.join("file"), "newer draft").unwrap();
    assert_eq!(
        execute(&f.root, first, Change::Abort {}, |_| Ok(())),
        Err(STALE.into())
    );
    let old = f.state();
    assert_eq!(f.apply(Change::Abort {}), Ok(Outcome::Aborted));
    assert_eq!(
        fs::read_to_string(f.root.join("file")).unwrap(),
        "trunk change"
    );
    assert_eq!(f.apply(f.pick()), Ok(Outcome::Conflict));
    fs::write(f.root.join("file"), "newer draft").unwrap();
    assert_eq!(
        execute(&f.root, old, Change::Abort {}, |_| Ok(())),
        Err(STALE.into())
    );
    fs::write(f.root.join("other"), "other").unwrap();
    run(&f.root, &["add", "other"]).unwrap();
    assert!(state(&open(&f.root).unwrap()).is_err());
    assert_eq!(fs::read_to_string(f.root.join("other")).unwrap(), "other");
}

#[test]
fn refuses_stale_scope_sha_flags_filters_dirty_files_and_locks() {
    let f = Fixture::new();
    for sha in ["--strategy=ours", "HEAD", "feature", "abcdef"] {
        assert!(f.apply(Change::Revert { sha: sha.into() }).is_err());
    }
    assert!(f
        .apply(Change::Branch {
            sha: f.initial.clone(),
            name: "--evil".into()
        })
        .is_err());
    assert!(
        serde_json::from_str::<Change>(r#"{"action":"revert","sha":"a","force":true}"#).is_err()
    );
    assert!(serde_json::from_str::<Change>(r#"{"action":"abort","argv":["--force"]}"#).is_err());
    let mut stale = f.state();
    stale.head = f.feature.clone();
    assert_eq!(
        execute(&f.root, stale, f.pick(), |_| Ok(())),
        Err(STALE.into())
    );
    let calls = std::cell::Cell::new(0);
    assert_eq!(
        execute(&f.root, f.state(), f.pick(), |_| {
            calls.set(calls.get() + 1);
            if calls.get() <= 3 {
                Ok(())
            } else {
                Err("revoked".into())
            }
        }),
        Err("revoked".into())
    );
    let lock = CheckoutGuard::acquire(&f.root).unwrap();
    assert!(f.apply(f.pick()).is_err());
    drop(lock);
    fs::write(f.root.join("file"), "dirty").unwrap();
    assert_eq!(f.apply(f.pick()), Err(DIRTY.into()));
    fs::write(f.root.join("file"), "original").unwrap();
    run(&f.root, &["config", "filter.custom.clean", "false"]).unwrap();
    assert!(f.apply(f.pick()).is_err());
    assert_eq!(f.state().head, f.initial);
}

#[test]
fn an_empty_revert_without_a_marker_does_not_rewrite_head() {
    let f = Fixture::new();
    assert_eq!(
        f.apply(Change::Revert {
            sha: f.feature.clone()
        }),
        Ok(Outcome::Empty)
    );
    assert_eq!(f.state().head, f.initial);
    assert!(f.state().paused.is_none());
}

#[test]
fn an_in_progress_revert_can_continue_with_a_reviewed_resolution() {
    let f = Fixture::new();
    assert_eq!(f.apply(f.pick()), Ok(Outcome::Applied));
    let picked = f.state().head;
    f.save("changed again");
    assert_eq!(
        f.apply(Change::Revert { sha: picked }),
        Ok(Outcome::Conflict)
    );
    assert_eq!(f.state().paused.unwrap().operation, Operation::Revert);
    fs::write(f.root.join("file"), "resolved revert").unwrap();
    run(&f.root, &["add", "file"]).unwrap();
    assert_eq!(f.apply(Change::Continue {}), Ok(Outcome::Applied));
    assert!(f.state().paused.is_none());
    assert_eq!(
        fs::read_to_string(f.root.join("file")).unwrap(),
        "resolved revert"
    );
}

#[test]
fn rejects_replaced_checkout_with_matching_branch_and_history() {
    let f = Fixture::new();
    let expected = f.state();
    // Replace just the admin directory on the same volume, preserving its files.
    let old = f.root.join("old-admin");
    let admin = f.root.join(".git");
    fs::rename(&admin, &old).unwrap();
    fs::create_dir(&admin).unwrap();
    for entry in fs::read_dir(&old).unwrap() {
        let entry = entry.unwrap();
        fs::rename(entry.path(), admin.join(entry.file_name())).unwrap();
    }
    fs::remove_dir(old).unwrap();
    assert_eq!(expected.head, f.state().head);
    assert_ne!(expected.checkout_id, f.state().checkout_id);
    assert_eq!(
        execute(&f.root, expected, f.pick(), |_| Ok(())),
        Err(STALE.into())
    );
    assert_eq!(f.state().head, f.initial);
    run(&f.root, &["config", "commit.gpgsign", "invalid"]).unwrap();
    assert!(f.apply(f.pick()).is_err());
}
