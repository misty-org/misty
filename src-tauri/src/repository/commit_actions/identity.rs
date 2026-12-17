// Based on Orca's operation-run-identity.ts and commit-actions.ts (MIT, see NOTICE).
// Bind confirmations to one paused single-commit run and its actual resolution bytes.
use super::{commit, Operation, Paused, DIRTY, INVALID, MANUAL};
use git2::{Commit, Repository, Status, StatusOptions};
use std::{
    collections::HashSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const MAX_BYTES: u64 = 32 * 1024 * 1024;

fn paths(repo: &Repository, target: &Commit<'_>) -> Result<HashSet<PathBuf>, String> {
    if target.parent_count() > 1 {
        return Err(MANUAL.into());
    }
    let parent = if target.parent_count() == 1 {
        Some(
            target
                .parent(0)
                .and_then(|c| c.tree())
                .map_err(|_| MANUAL)?,
        )
    } else {
        None
    };
    let tree = target.tree().map_err(|_| MANUAL)?;
    let diff = repo
        .diff_tree_to_tree(parent.as_ref(), Some(&tree), None)
        .map_err(|_| MANUAL)?;
    let mut changed = HashSet::new();
    for delta in diff.deltas() {
        for file in [delta.old_file(), delta.new_file()] {
            if matches!(file.mode(), git2::FileMode::Commit | git2::FileMode::Link) {
                return Err(MANUAL.into());
            }
            let path = file.path().ok_or(MANUAL)?;
            if !path
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
            {
                return Err(MANUAL.into());
            }
            changed.insert(path.to_owned());
        }
    }
    Ok(changed)
}

// A new clone at the same path can have an identical HEAD and branch.
pub(super) fn checkout(repo: &Repository) -> Result<String, String> {
    let mut stamp = blake3::Hasher::new();
    for path in [
        repo.workdir().ok_or(INVALID)?,
        repo.path(),
        repo.commondir(),
    ] {
        let meta = fs::metadata(path).map_err(|_| INVALID)?;
        if !meta.is_dir() {
            return Err(INVALID.into());
        }
        let bytes = path.as_os_str().as_encoded_bytes();
        stamp.update(&bytes.len().to_le_bytes());
        stamp.update(bytes);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            stamp.update(&meta.dev().to_le_bytes());
            stamp.update(&meta.ino().to_le_bytes());
        }
        if let Ok(created) = meta.created() {
            stamp.update(format!("{created:?}").as_bytes());
        }
    }
    Ok(stamp.finalize().to_hex().to_string())
}

pub(super) fn statuses(repo: &Repository) -> Result<git2::Statuses<'_>, String> {
    let mut options = StatusOptions::new();
    options
        .include_untracked(true)
        .include_ignored(false)
        .update_index(false);
    repo.statuses(Some(&mut options))
        .map_err(|_| MANUAL.to_string())
}

pub(super) fn clean_start(repo: &Repository, target: &Commit<'_>) -> Result<(), String> {
    if !statuses(repo)?.is_empty() {
        return Err(DIRTY.into());
    }
    let root = repo.workdir().ok_or(INVALID)?;
    for relative in paths(repo, target)? {
        let full = root.join(&relative);
        if full.try_exists().map_err(|_| MANUAL)?
            && (full.canonicalize().ok().as_ref() != Some(&full)
                || repo.status_should_ignore(&relative).map_err(|_| MANUAL)?)
        {
            return Err(MANUAL.into());
        }
    }
    Ok(())
}

fn record(
    stamp: &mut blake3::Hasher,
    root: &Path,
    path: &Path,
    budget: &mut u64,
) -> Result<(), String> {
    let info = match fs::symlink_metadata(path) {
        Ok(info) => info,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            stamp.update(b"missing");
            return Ok(());
        }
        Err(_) => return Err(MANUAL.into()),
    };
    if !info.is_file()
        || !path.starts_with(root)
        || path.canonicalize().ok().as_deref() != Some(path)
        || info.len() > *budget
    {
        return Err(MANUAL.into());
    }
    *budget -= info.len();
    stamp.update(&info.len().to_le_bytes());
    let mut file = fs::File::open(path)
        .map_err(|_| MANUAL)?
        .take(info.len() + 1);
    let count = std::io::copy(&mut file, stamp).map_err(|_| MANUAL)?;
    if count != info.len() {
        return Err(MANUAL.into());
    }
    Ok(())
}

pub(super) fn read(repo: &Repository, operation: Operation) -> Result<Paused, String> {
    let root = repo.workdir().ok_or(INVALID)?;
    let marker = repo.path().join(operation.marker());
    let info = fs::symlink_metadata(&marker).map_err(|_| MANUAL)?;
    if !info.is_file() || info.len() > 128 {
        return Err(MANUAL.into());
    }
    let sha = fs::read_to_string(&marker)
        .map_err(|_| MANUAL)?
        .trim()
        .to_owned();
    let allowed = paths(repo, &commit(repo, &sha)?)?;
    let mut stamp = blake3::Hasher::new();
    stamp.update(operation.command().as_bytes());
    stamp.update(sha.as_bytes());
    stamp.update(format!("{:?}:{:?}", info.created(), info.modified()).as_bytes());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        stamp.update(&info.ino().to_le_bytes());
    }
    let mut budget = MAX_BYTES;
    for name in ["MERGE_MSG", "index"] {
        record(
            &mut stamp,
            repo.path(),
            &repo.path().join(name),
            &mut budget,
        )?;
    }
    let mut can_continue = !repo.index().map_err(|_| MANUAL)?.has_conflicts();
    for row in statuses(repo)?.iter() {
        let path = Path::new(row.path().ok_or(MANUAL)?);
        if !allowed.contains(path) {
            return Err(MANUAL.into());
        }
        if row.status().intersects(
            Status::CONFLICTED
                | Status::WT_NEW
                | Status::WT_MODIFIED
                | Status::WT_DELETED
                | Status::WT_TYPECHANGE
                | Status::WT_RENAMED,
        ) {
            can_continue = false;
        }
        stamp
            .update(row.path_bytes())
            .update(&row.status().bits().to_le_bytes());
        record(&mut stamp, root, &root.join(path), &mut budget)?;
    }
    Ok(Paused {
        operation,
        sha,
        can_continue,
        revision: stamp.finalize().to_hex().to_string(),
    })
}
