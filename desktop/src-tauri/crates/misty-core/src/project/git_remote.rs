//! Where a checkout comes from: its remote, its main branch, and making a new copy.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::project::git::{Git, Repo, CLONE};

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
}
