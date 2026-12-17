// Adapted from T3 Code githubStackRebase.test.ts (MIT © 2026 T3 Tools Inc.).
// The origin, author and disposable rebase checkouts are all separate.
use super::super::{Layer, Stack};
use super::{prepare, publish};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};
use tempfile::{tempdir, TempDir};

const BOTTOM: &str = "feat/answer";
const TOP: &str = "feat/docs";

fn git(dir: &Path, args: &[&str]) -> String {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", dir)
        .env("XDG_CONFIG_HOME", dir)
        .env("GIT_CONFIG_GLOBAL", dir.join("no-global-config"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ALLOW_PROTOCOL", "file")
        .env("GIT_AUTHOR_NAME", "Review fixture")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_NAME", "Review fixture")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
        .args(["-c", "core.autocrlf=false", "-c", "commit.gpgSign=false"])
        .args(args);
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "fixture git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn commit(dir: &Path, file: &str, value: &str, label: &str) {
    fs::write(dir.join(file), value).unwrap();
    git(dir, &["add", "--", file]);
    git(dir, &["commit", "-qm", label]);
}

#[derive(Clone, Copy)]
enum Base {
    Advanced,
    ConflictsWithTop,
    SquashedBottom,
}

struct Fixture {
    root: TempDir,
    origin: PathBuf,
    author: PathBuf,
    stack: Stack,
}

impl Fixture {
    fn new(base: Base) -> Self {
        let root = tempdir().unwrap();
        let author = root.path().join("author");
        let origin = root.path().join("origin.git");
        let remote = origin.to_str().unwrap();
        git(
            root.path(),
            &["init", "--bare", "--template=", "-b", "trunk", remote],
        );
        git(
            root.path(),
            &["init", "--template=", "-b", "trunk", "author"],
        );
        git(&author, &["remote", "add", "origin", remote]);
        commit(&author, "docs", "initial\n", "Initial");
        git(&author, &["switch", "-c", BOTTOM]);
        if matches!(base, Base::SquashedBottom) {
            commit(&author, "answer", "40\n", "First attempt");
        }
        commit(&author, "answer", "42\n", "Set answer");
        git(&author, &["switch", "-c", TOP]);
        commit(&author, "docs", "answer: 42\n", "Document answer");
        git(&author, &["switch", "trunk"]);
        let merged = matches!(base, Base::SquashedBottom);
        match base {
            Base::Advanced => commit(&author, "trunk", "new\n", "Advance base"),
            Base::ConflictsWithTop => commit(&author, "docs", "changed\n", "Other documentation"),
            Base::SquashedBottom => {
                git(&author, &["merge", "--squash", BOTTOM]);
                git(&author, &["commit", "-qm", "Squashed answer"]);
            }
        }
        if merged {
            // GitHub can delete the merged branch. Its commits are reachable via TOP.
            git(&author, &["push", "origin", "trunk", TOP]);
        } else {
            git(&author, &["push", "origin", "trunk", BOTTOM, TOP]);
        }
        let layer = |number: u64, branch: &str, state: &str| Layer {
            number,
            title: branch.to_string(),
            head_branch: branch.to_string(),
            head_sha: git(&author, &["rev-parse", branch]),
            state: state.to_string(),
            is_draft: false,
        };
        let stack = Stack {
            number: 10,
            viewer: "reviewer".into(),
            base: "trunk".into(),
            layers: vec![
                layer(1, BOTTOM, if merged { "merged" } else { "open" }),
                layer(2, TOP, "open"),
            ],
        };
        Self {
            root,
            origin,
            author,
            stack,
        }
    }

    fn head(&self, revision: &str) -> String {
        git(&self.origin, &["rev-parse", "--verify", revision])
    }

    async fn plan(&self, dir: &Path) -> Result<Vec<String>, String> {
        prepare(dir, self.origin.to_str().unwrap(), &self.stack).await
    }

    fn scratch(&self) -> TempDir {
        tempfile::tempdir_in(self.root.path()).unwrap()
    }

    fn push_unreviewed_top(&self) -> String {
        git(&self.author, &["switch", TOP]);
        commit(
            &self.author,
            "concurrent",
            "pending\n",
            "Another author's work",
        );
        git(&self.author, &["push", "origin", TOP]);
        self.head(TOP)
    }
}

#[tokio::test]
async fn rebases_each_layer_once_and_repeating_an_updated_review_is_a_noop() {
    let mut repo = Fixture::new(Base::Advanced);
    let dir = repo.scratch();
    let main = repo.head("trunk");
    let args = repo.plan(dir.path()).await.unwrap();
    assert!(args.iter().any(|a| a == "--atomic"));
    for layer in &repo.stack.layers {
        assert_eq!(repo.head(&layer.head_branch), layer.head_sha);
        assert!(args.contains(&format!(
            "--force-with-lease=refs/heads/{}:{}",
            layer.head_branch, layer.head_sha
        )));
    }
    publish(dir.path(), &args).await.unwrap();
    assert_eq!(repo.head("trunk"), main);
    assert_eq!(repo.head("feat/answer^"), main);
    assert_eq!(repo.head("feat/docs^"), repo.head(BOTTOM));
    assert_eq!(
        git(&repo.origin, &["log", "--format=%s", "trunk..feat/docs"]),
        "Document answer\nSet answer"
    );
    assert_eq!(git(&repo.origin, &["show", "feat/docs:answer"]), "42");
    assert_eq!(git(&repo.origin, &["show", "feat/docs:docs"]), "answer: 42");
    assert_eq!(git(&repo.author, &["branch", "--show-current"]), "trunk");
    for layer in &mut repo.stack.layers {
        assert_eq!(
            git(&repo.author, &["rev-parse", &layer.head_branch]),
            layer.head_sha
        );
        layer.head_sha = git(&repo.origin, &["rev-parse", &layer.head_branch]);
    }
    let fresh = repo.scratch();
    assert!(repo.plan(fresh.path()).await.unwrap().is_empty());
}

#[tokio::test]
async fn later_conflict_leaves_even_the_clean_lower_layer_unpublished() {
    let repo = Fixture::new(Base::ConflictsWithTop);
    let dir = repo.scratch();
    let message = repo.plan(dir.path()).await.unwrap_err();
    assert!(message.contains("#2"), "{message}");
    assert!(git(dir.path(), &["status", "--porcelain"]).is_empty());
    assert!(!dir.path().join(".git/rebase-merge").exists());
    assert!(!dir.path().join(".git/rebase-apply").exists());
    assert_eq!(repo.head(BOTTOM), repo.stack.layers[0].head_sha);
    assert_eq!(repo.head(TOP), repo.stack.layers[1].head_sha);
}

#[tokio::test]
async fn refuses_an_already_stale_review_before_preparing_any_push() {
    let repo = Fixture::new(Base::Advanced);
    let newer = repo.push_unreviewed_top();
    let dir = repo.scratch();
    assert_eq!(
        repo.plan(dir.path()).await.unwrap_err(),
        super::super::CHANGED
    );
    assert_eq!(repo.head(TOP), newer);
    assert_eq!(repo.head(BOTTOM), repo.stack.layers[0].head_sha);
}

#[tokio::test]
async fn changed_top_lease_rejects_the_entire_atomic_publish_even_after_fetch() {
    let repo = Fixture::new(Base::Advanced);
    let dir = repo.scratch();
    let args = repo.plan(dir.path()).await.unwrap();
    let newer = repo.push_unreviewed_top();
    // A tracking-ref lease alone would now authorize overwriting the new commit.
    git(dir.path(), &["fetch", "--no-tags", "origin"]);
    assert_eq!(git(dir.path(), &["rev-parse", "origin/feat/docs"]), newer);
    assert!(publish(dir.path(), &args).await.is_err());
    assert_eq!(repo.head(TOP), newer);
    assert_eq!(repo.head(BOTTOM), repo.stack.layers[0].head_sha);
}

#[tokio::test]
async fn drops_a_squash_merged_parent_without_recreating_its_deleted_branch() {
    let mut repo = Fixture::new(Base::SquashedBottom);
    let main = repo.head("trunk");
    let dir = repo.scratch();
    let args = repo.plan(dir.path()).await.unwrap();
    assert!(!args.is_empty());
    publish(dir.path(), &args).await.unwrap();
    assert_eq!(repo.head("trunk"), main);
    assert_eq!(repo.head("feat/docs^"), main);
    assert_eq!(
        git(&repo.origin, &["log", "--format=%s", "trunk..feat/docs"]),
        "Document answer"
    );
    assert!(git(&repo.origin, &["branch", "--list", BOTTOM]).is_empty());
    assert_eq!(git(&repo.origin, &["show", "feat/docs:answer"]), "42");
    let latest = repo.head(TOP);
    repo.stack.layers[1].head_sha = latest;
    // A fresh fetch no longer contains the deleted, squashed branch.
    let fresh = repo.scratch();
    assert!(repo.plan(fresh.path()).await.unwrap().is_empty());
}
