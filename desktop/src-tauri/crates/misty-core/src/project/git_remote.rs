//! Where a checkout comes from: its remote, its main branch, and making a new copy.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::project::git::{Git, Repo, CLONE};
use crate::project::git_ops::{git_working_diff, DIFF_FLAGS};
use crate::project::git_review::{git_review, GitReview};
use crate::project::path::check_git_ref_arg;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitOrigin {
    pub root: String,
    pub url: String,
    pub default_branch: String,
}

/// The address of `origin`, or nothing without one.
pub fn git_remote_url(root: &Path) -> Option<String> {
    Repo::read(root).ok()?.ask(["remote", "get-url", "origin"])
}

pub fn git_origin(root: &Path) -> Result<GitOrigin, String> {
    let repo = Repo::read(root)?;
    let url = repo
        .run()
        .args(["remote", "get-url", "origin"])
        .run()
        .map_err(|e| e.plain(None))?
        .text();
    let default_branch = repo
        .ask(["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])
        .and_then(|name| name.strip_prefix("origin/").map(str::to_owned))
        .or_else(|| repo.branch())
        .unwrap_or_else(|| "main".into());
    Ok(GitOrigin {
        root: repo.top.to_string_lossy().into_owned(),
        url,
        default_branch,
    })
}

/// A branch's own work against `base`, or the uncommitted changes when it has none yet.
pub fn git_compare(root: &Path, base: Option<&str>) -> Result<GitReview, String> {
    let review = git_review(root, "base", base).or_else(|why| {
        // Branches with no commit in common can still be compared as they are.
        let repo = Repo::read(root)?;
        let label = check_git_ref_arg(base.unwrap_or("main"), "branch name")?;
        repo.run()
            .arg("diff")
            .args(DIFF_FLAGS)
            .args([&format!("{label}..HEAD"), "--"])
            .run()
            .map(|out| GitReview {
                base: label.clone(),
                label,
                patch: out.raw(),
            })
            .map_err(|_| why)
    })?;
    if review.patch.trim().is_empty() {
        if let Ok(patch) = git_working_diff(root, "all") {
            if !patch.trim().is_empty() {
                return Ok(GitReview {
                    label: "working tree".into(),
                    patch,
                    ..review
                });
            }
        }
    }
    Ok(review)
}

fn folder_name(url: &str) -> String {
    let name: String = url
        .trim_end_matches('/')
        .rsplit(['/', ':'])
        .next()
        .unwrap_or_default()
        .trim_end_matches(".git")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    if matches!(name.as_str(), "" | "." | "..") {
        "repository".into()
    } else {
        name
    }
}

/// Copies a repository into a new folder inside `parent`.
pub fn git_clone(parent: &Path, url: &str, name: Option<&str>) -> Result<PathBuf, String> {
    let url = url.trim();
    if url.is_empty() || url.starts_with('-') {
        return Err("Invalid repository URL.".into());
    }
    let name = name
        .map(str::trim)
        .filter(|name| !matches!(*name, "" | "." | "..") && !name.contains(['/', '\\']))
        .map_or_else(|| folder_name(url), str::to_owned);
    let target = parent.join(name);
    if target.exists() {
        return Err(format!("Destination already exists: {}", target.display()));
    }
    Git::find()
        .map_err(|e| e.plain(None))?
        .in_dir(parent)
        .with_repo_programs()
        .person_remote()
        .with_hooks()
        .timeout(CLONE)
        .args(["clone", "--", url])
        .arg(&target)
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::test_repo::TestRepo;

    #[test]
    fn copies_a_repository_and_tells_where_it_came_from() {
        let source = TestRepo::new();
        let parent = tempfile::tempdir().unwrap();
        let url = source.path().to_str().unwrap();
        let copy = git_clone(parent.path(), url, Some("copy")).unwrap();
        assert!(copy.join("file.txt").exists());
        assert!(git_clone(parent.path(), url, Some("copy")).is_err());
        assert!(git_clone(parent.path(), "--upload-pack=x", None).is_err());
        let origin = git_origin(&copy).unwrap();
        assert_eq!(
            (origin.url.as_str(), origin.default_branch.as_str()),
            (url, "main")
        );
        assert_eq!(git_remote_url(&copy).as_deref(), Some(url));
        assert_eq!(git_remote_url(source.path()), None);
        assert_eq!(folder_name("git@host:team/app.git"), "app");
        assert_eq!(folder_name("https://host/.."), "repository");
    }

    #[test]
    fn compares_a_branch_and_falls_back_to_what_is_not_committed() {
        let repo = TestRepo::new();
        std::fs::write(repo.path().join("file.txt"), "edited\n").unwrap();
        assert_eq!(
            git_compare(repo.path(), Some("main")).unwrap().label,
            "working tree"
        );
        repo.git(&["checkout", "-q", "--orphan", "alone"]);
        repo.git(&["add", "-A"]);
        repo.git(&["commit", "-q", "-m", "alone"]);
        let review = git_compare(repo.path(), Some("main")).unwrap();
        assert_eq!(review.label, "main");
        assert!(review.patch.contains("+edited"));
        assert!(git_compare(repo.path(), Some("nowhere")).is_err());
    }
}
