//! Orca useFileExplorerMoveDrop and destination-serialized-local-rename
//! (298e0587, MIT, Lovecast Inc.). One checked rename, never copy + delete.
use super::{
    failure, rename_new, review, revision, CheckedDir, OsStr, Path, PathBuf, CHANGED, INVALID,
};

/// Hold the reviewed directory across a batch. Contents (and thus revision)
/// change after every successful move, but replacing the directory is forbidden.
pub(super) struct Destination<'a> {
    dir: CheckedDir,
    identity: review::Identity,
    root: &'a Path,
    relative: &'a str,
    links: &'a [PathBuf],
}

impl<'a> Destination<'a> {
    pub(super) fn verify(
        root: &'a Path,
        destination: &'a str,
        expected: Option<&str>,
        links: &'a [PathBuf],
    ) -> Result<Self, String> {
        let dir = review::directory(root, destination, links)?;
        let meta = ::files::fs::symlink_metadata(dir.path()).map_err(failure)?;
        if !meta.is_dir()
            || destination.is_empty() != expected.is_none()
            || expected.is_some() && revision(dir.path(), &meta).as_deref() != expected
        {
            return Err(CHANGED.into());
        }
        Ok(Self {
            identity: review::identity(dir.path(), &meta)?,
            dir,
            root,
            relative: destination,
            links,
        })
    }

    pub(super) fn refresh(&self) -> Result<Option<String>, String> {
        let fresh = review::directory(self.root, self.relative, self.links)?;
        let meta = ::files::fs::symlink_metadata(fresh.path()).map_err(failure)?;
        if fresh.path() != self.dir.path()
            || !meta.is_dir()
            || review::identity(fresh.path(), &meta)? != self.identity
        {
            return Err(CHANGED.into());
        }
        if self.relative.is_empty() {
            return Ok(None);
        }
        Ok(Some(revision(fresh.path(), &meta).ok_or(CHANGED)?))
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn move_entry(
    root: &Path,
    parent: &CheckedDir,
    name: &OsStr,
    expected: &str,
    relative: &str,
    destination: &str,
    destination_expected: Option<&str>,
    links: &[PathBuf],
    authorized: &dyn Fn() -> bool,
) -> Result<Option<String>, String> {
    let held = Destination::verify(root, destination, destination_expected, links)?;
    let to = &held.dir;
    let path = parent.path().join(name);
    if review::within(to.path(), &path) {
        return Err(INVALID.into());
    }
    let source = review::snapshot(root, parent, name, expected, relative, links)?;
    if parent.path() == to.path() {
        return Ok(None);
    }
    let target = to.path().join(name);
    review::target(&target, links)?;
    source.validate(parent)?;
    if !authorized() || held.refresh()?.as_deref() != destination_expected {
        return Err(CHANGED.into());
    }
    source.check(parent, &parent.metadata(name).map_err(failure)?)?;
    // New siblings may appear between the revision check and publication.
    // rename_new is exclusive even when moving an empty directory.
    rename_new(parent, name, to, name).map_err(failure)?;
    Ok(to.metadata(name).ok().and_then(|m| {
        (review::identity(&target, &m).ok()? == source.key)
            .then(|| revision(&target, &m))
            .flatten()
    }))
}

#[cfg(test)]
mod tests;
