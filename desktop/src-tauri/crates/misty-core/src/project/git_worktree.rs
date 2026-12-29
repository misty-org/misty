//! Separate working folders of one repository.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::project::git::{Repo, LONG};
use crate::project::path::check_git_ref_arg;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitWorktreeItem {
    pub path: String,
    pub head: String,
    pub branch: Option<String>,
    pub bare: bool,
    pub detached: bool,
    pub main: bool,
}

pub fn git_worktree_list(root: &Path) -> Result<Vec<GitWorktreeItem>, String> {
    let repo = Repo::read(root)?;
    let out = repo
        .run()
        .args(["worktree", "list", "--porcelain"])
        .run()
        .map_err(|e| e.plain(None))?
        .text();
    let mut items = Vec::new();
    let mut current: Option<GitWorktreeItem> = None;
    for line in out.lines().chain(std::iter::once("")) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if let Some(item) = current.take() {
                items.push(item);
            }
            continue;
        }
        if let Some(path) = trimmed.strip_prefix("worktree ") {
            if let Some(item) = current.take() {
                items.push(item);
            }
            current = Some(GitWorktreeItem {
                path: path.to_owned(),
                head: String::new(),
                branch: None,
                bare: false,
                detached: false,
                main: items.is_empty(),
            });
        } else if let Some(ref mut item) = current {
            if let Some(head) = trimmed.strip_prefix("HEAD ") {
                item.head = head.to_owned();
            } else if let Some(branch) = trimmed.strip_prefix("branch ") {
                item.branch = Some(
                    branch
                        .strip_prefix("refs/heads/")
                        .unwrap_or(branch)
                        .to_owned(),
                );
            } else if trimmed == "bare" {
                item.bare = true;
            } else if trimmed == "detached" {
                item.detached = true;
            }
        }
    }
    Ok(items)
}

/// A worktree's folder. A relative one starts at the opened folder.
pub(crate) fn worktree_path(root: &Path, path: &str) -> Result<PathBuf, String> {
    let path = path.trim();
    if path.is_empty() || path.starts_with('-') || path.contains('\0') {
        return Err("Enter a folder for the worktree.".into());
    }
    Ok(root.join(path))
}

pub fn git_worktree_add(
    root: &Path,
    path: &str,
    branch: &str,
    create_branch: bool,
) -> Result<(), String> {
    let folder = worktree_path(root, path)?;
    let branch = check_git_ref_arg(branch, "branch name")?;
    // This writes files, but only in the new folder.
    let repo = Repo::write_files(root)?;
    let run = repo.run().timeout(LONG).args(["worktree", "add"]);
    let run = if create_branch {
        run.args(["-b", &branch, "--"]).arg(&folder)
    } else {
        run.arg("--").arg(&folder).arg(&branch)
    };
    run.run().map_err(|e| e.plain(None))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::test_repo::TestRepo;

    #[test]
    fn a_new_worktree_is_listed_with_its_branch() {
        let repo = TestRepo::new();
        let place = tempfile::tempdir().unwrap();
        let folder = place.path().join("side");
        let folder = folder.to_str().unwrap();
        git_worktree_add(repo.path(), folder, "side", true).unwrap();
        let listed = git_worktree_list(repo.path()).unwrap();
        let seen: Vec<_> = listed
            .iter()
            .map(|item| (item.main, item.branch.as_deref()))
            .collect();
        assert_eq!(seen, [(true, Some("main")), (false, Some("side"))]);
        assert!(git_worktree_add(repo.path(), "--force", "other", true).is_err());
    }
}
