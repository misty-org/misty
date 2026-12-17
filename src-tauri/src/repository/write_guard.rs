// Every desktop window calls the same forge commands. Reject overlapping writes rather
// than queuing a second action that may refer to the previous HEAD or review state.
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

static WRITING: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Default::default);

pub(crate) struct CheckoutWrite(PathBuf);

impl CheckoutWrite {
    pub(crate) fn acquire(folder: &Path) -> Result<Self, String> {
        let path = folder.canonicalize().map_err(|err| err.to_string())?;
        // A linked worktree has a .git file. Nested directories of the same
        // checkout must share its lock, but independent worktrees can proceed.
        let key = path
            .ancestors()
            .find(|dir| dir.join(".git").exists())
            .unwrap_or(&path)
            .to_owned();
        let mut busy = WRITING.lock().unwrap_or_else(|err| err.into_inner());
        if !busy.insert(key.clone()) {
            return Err("A Git or pull request action is already running in this checkout. Wait for it to finish and review the latest changes.".into());
        }
        Ok(Self(key))
    }
}

impl Drop for CheckoutWrite {
    fn drop(&mut self) {
        WRITING
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .remove(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_checkout_aliases_but_allows_independent_worktrees() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::create_dir(root.join(".git")).unwrap();
        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::create_dir(root.join("other")).unwrap();
        std::fs::write(root.join("other/.git"), "gitdir: ../.git/worktrees/other").unwrap();
        let first = CheckoutWrite::acquire(root).unwrap();
        assert!(CheckoutWrite::acquire(&root.join("src")).is_err());
        assert!(CheckoutWrite::acquire(&root.join("src/..")).is_err());
        let _other = CheckoutWrite::acquire(&root.join("other")).unwrap();
        drop(first);
        assert!(CheckoutWrite::acquire(root).is_ok());
    }

    #[test]
    fn releases_failed_action_and_rejects_missing_folders() {
        let temp = tempfile::tempdir().unwrap();
        let attempt = || -> Result<(), String> {
            let _guard = CheckoutWrite::acquire(temp.path())?;
            Err("offline".into())
        };
        assert_eq!(attempt().unwrap_err(), "offline");
        assert!(CheckoutWrite::acquire(temp.path()).is_ok());
        assert!(CheckoutWrite::acquire(&temp.path().join("missing")).is_err());
    }
}
