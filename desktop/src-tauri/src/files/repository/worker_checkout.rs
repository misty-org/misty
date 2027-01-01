//! Local detached placement for the new-child and new-top-level selectors. Worktree lineage is
//! kept in the scoped coordinator ledger. Both selectors require the same live parent authority
//! and create a fresh sibling on disk. An approved selector resolves only a known local clone and
//! branch, never an arbitrary ref or path.
use super::{clones, git::Git, worktree};
use crate::agents::run_control::worker_target::Selection;
use misty_core::files::fs;
use misty_core::storage::store::Store;
use std::path::{Path, PathBuf};

const REFUSED: &str =
    "Open a linked thread at its original base commit before starting a detached worker.";

fn worker_id(thread: &str) -> Result<(), String> {
    let uuid = thread.strip_prefix("worker_").ok_or(REFUSED)?;
    if uuid::Uuid::parse_str(uuid).is_ok_and(|id| id.to_string() == uuid) {
        Ok(())
    } else {
        Err(REFUSED.into())
    }
}

// Reveal is read-only. It must never recreate a vanished checkout, follow a
// replaced folder, or reject a retained worker solely because it made a commit.
pub(crate) fn existing(db: &Store, account: &str, thread: &str) -> Result<PathBuf, String> {
    worker_id(thread)?;
    let tree = worktree::recorded(db, account, thread)?.ok_or(REFUSED)?;
    let (owner, path) = worktree::owner_of(db, thread)?;
    let dot_git = path.join(".git");
    let backlink = tree.admin.join("gitdir");
    if owner != thread
        || tree.folder != path
        || !fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_dir())
        || !fs::symlink_metadata(&dot_git).is_ok_and(|m| m.file_type().is_file())
        || !fs::symlink_metadata(&tree.admin).is_ok_and(|m| m.file_type().is_dir())
        || !fs::symlink_metadata(&backlink).is_ok_and(|m| m.file_type().is_file())
        || !tree.admin.parent().is_some_and(|dir| {
            worktree::same_place(dir, &tree.clone.join(".git").join("worktrees"))
        })
        || !fs::read_to_string(&dot_git).is_ok_and(|text| {
            text.trim_end() == format!("gitdir: {}", tree.admin.to_string_lossy())
        })
        || !fs::read_to_string(&backlink)
            .is_ok_and(|text| worktree::same_place(Path::new(text.trim_end()), &dot_git))
    {
        return Err("The worker checkout is no longer available in this account.".into());
    }
    Ok(path)
}

pub(crate) fn detached(
    db: &Store,
    git: &Git,
    account: &str,
    parent: &str,
    current: &Path,
    child: &str,
    protected: &[PathBuf],
    target: Option<&Selection>,
) -> Result<PathBuf, String> {
    worker_id(child)?;
    let source = worktree::recorded(db, account, parent)?.ok_or(REFUSED)?;
    if parent.starts_with("worker_")
        || parent == child
        || source.folder != current
        || worktree::comparison_folder(db, account, parent, &source.base)? != current
    {
        return Err(REFUSED.into());
    }
    let checked =
        clones::checked_clone(db, git, account, &source.remote_key, protected)?.ok_or(REFUSED)?;
    if !worktree::same_place(&checked.root, &source.clone)
        || !worktree::has_commit(git, &checked.root, &source.base)
    {
        return Err(REFUSED.into());
    }
    let remote_key = target
        .and_then(|selection| selection.repo.as_deref())
        .unwrap_or(&source.remote_key);
    let checked = if remote_key == source.remote_key {
        checked
    } else {
        clones::checked_clone(db, git, account, remote_key, protected)?.ok_or(REFUSED)?
    };
    // Only the exact local branch is eligible. No remote fetch, ambiguity
    // resolution, tags, revspecs or fallback to the dispatcher's own HEAD.
    let base = if let Some(selection) = target {
        let branch = super::remote::checked_branch(&selection.branch)?;
        let reference = format!("refs/heads/{branch}");
        let commit = git
            .in_dir(&checked.root)
            .args(["show-ref", "--verify", "--hash", "--", &reference])
            .run()
            .map_err(|_| REFUSED)?
            .text();
        super::remote::checked_commit(&commit)?;
        if !worktree::has_commit(git, &checked.root, &commit) {
            return Err(REFUSED.into());
        }
        commit
    } else {
        source.base.clone()
    };
    let (owner, folder) = worktree::owner_of(db, child)?;
    if owner != child || folder == current {
        return Err(REFUSED.into());
    }
    if let Some(previous) = worktree::recorded(db, account, child)? {
        if previous.remote_key != remote_key
            || previous.clone != checked.root
            || previous.base != base
        {
            return Err(REFUSED.into());
        }
    } else {
        // A new worker must start in a new folder. No reuse of another
        // thread's files, even if it contains only Misty-managed entries.
        match fs::symlink_metadata(&folder) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            _ => return Err(REFUSED.into()),
        }
        worktree::create(
            db,
            git,
            account,
            owner,
            checked,
            remote_key.to_owned(),
            base.clone(),
            folder,
        )?;
    }
    worktree::comparison_folder(db, account, child, &base)
}
