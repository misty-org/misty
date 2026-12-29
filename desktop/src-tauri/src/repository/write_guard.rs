// The lock every Git and pull request action takes. The project crate owns it, so workspaces and
// misty-agents hold the same one.
pub(crate) use misty_core::project::git::CheckoutGuard as CheckoutWrite;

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
