use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

const MAX_SCAN_DEPTH: usize = 2;

const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    ".next",
    "dist",
    "build",
    ".turbo",
    ".cache",
    "vendor",
    ".venv",
    "__pycache__",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredRepo {
    pub relative_path: String,
    pub absolute_path: String,
    pub name: String,
    pub current_branch: Option<String>,
    pub remote_url: Option<String>,
}

/// Scan `root` up to depth `<= 2` for Git repositories (directories containing `.git`).
pub fn discover_repos(root: &Path) -> Result<Vec<DiscoveredRepo>, String> {
    if !root.is_dir() {
        return Err("That folder does not exist.".into());
    }
    let canonical_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut found: Vec<DiscoveredRepo> = Vec::new();
    scan_dir(&canonical_root, &canonical_root, 0, &mut found);
    found.sort_by(
        |a, b| match (a.relative_path.as_str(), b.relative_path.as_str()) {
            (".", ".") => std::cmp::Ordering::Equal,
            (".", _) => std::cmp::Ordering::Less,
            (_, ".") => std::cmp::Ordering::Greater,
            (x, y) => x.cmp(y),
        },
    );
    Ok(found)
}

fn scan_dir(root: &Path, current: &Path, depth: usize, out: &mut Vec<DiscoveredRepo>) {
    if current.join(".git").exists() {
        out.push(inspect_repo(root, current));
    }
    if depth >= MAX_SCAN_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(current) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') || SKIP_DIRS.contains(&name_str.as_ref()) {
            continue;
        }
        scan_dir(root, &entry.path(), depth + 1, out);
    }
}

fn inspect_repo(root: &Path, repo_dir: &Path) -> DiscoveredRepo {
    let relative_path = repo_dir
        .strip_prefix(root)
        .ok()
        .map(|rel| {
            let s = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            if s.is_empty() {
                ".".to_owned()
            } else {
                s
            }
        })
        .unwrap_or_else(|| ".".to_owned());

    let name = repo_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "root".to_owned());

    let current_branch = git_output(repo_dir, &["rev-parse", "--abbrev-ref", "HEAD"])
        .and_then(|branch| {
            if branch == "HEAD" {
                git_output(repo_dir, &["rev-parse", "--short", "HEAD"])
            } else {
                Some(branch)
            }
        })
        .or_else(|| read_head_branch_fallback(repo_dir));

    let remote_url = git_output(repo_dir, &["remote", "get-url", "origin"]);

    DiscoveredRepo {
        relative_path,
        absolute_path: repo_dir.to_string_lossy().into_owned(),
        name,
        current_branch,
        remote_url,
    }
}

fn git_output(cwd: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// Fallback for freshly initialized repos with no commits yet: parse `.git/HEAD`.
fn read_head_branch_fallback(repo_dir: &Path) -> Option<String> {
    let head_path: PathBuf = repo_dir.join(".git").join("HEAD");
    let content = fs::read_to_string(head_path).ok()?;
    let trimmed = content.trim();
    trimmed
        .strip_prefix("ref: refs/heads/")
        .map(str::to_owned)
        .filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn init_git_repo(dir: &Path, branch: &str, remote: Option<&str>) {
        fs::create_dir_all(dir).expect("create repo dir");
        let status = Command::new("git")
            .args(["init", "-b", branch])
            .current_dir(dir)
            .status()
            .expect("run git init");
        assert!(status.success());
        if let Some(url) = remote {
            let status = Command::new("git")
                .args(["remote", "add", "origin", url])
                .current_dir(dir)
                .status()
                .expect("run git remote add");
            assert!(status.success());
        }
    }

    #[test]
    fn discovers_nested_repos_up_to_depth_two_and_skips_ignored_dirs() {
        let base = std::env::temp_dir().join(format!(
            "misty-discover-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&base).unwrap();

        // Depth 0 (root)
        init_git_repo(
            &base,
            crate::config::known_names::DEFAULT_GIT_BRANCH,
            Some("https://github.com/misty/root.git"),
        );
        // Depth 1
        init_git_repo(
            &base.join("api"),
            "develop",
            Some("https://github.com/misty/api.git"),
        );
        // Depth 2
        init_git_repo(&base.join("packages").join("web"), "feature/ui", None);
        // Depth 3 (should NOT be discovered)
        init_git_repo(
            &base.join("a").join("b").join("too-deep"),
            crate::config::known_names::DEFAULT_GIT_BRANCH,
            None,
        );
        // Ignored dir (should NOT be discovered)
        init_git_repo(
            &base.join("node_modules").join("dep"),
            crate::config::known_names::DEFAULT_GIT_BRANCH,
            None,
        );

        let repos = discover_repos(&base).expect("discover repos");
        let rels: Vec<&str> = repos.iter().map(|r| r.relative_path.as_str()).collect();
        assert_eq!(rels, vec![".", "api", "packages/web"]);

        assert_eq!(
            repos[0].current_branch.as_deref(),
            Some(crate::config::known_names::DEFAULT_GIT_BRANCH)
        );
        assert_eq!(
            repos[0].remote_url.as_deref(),
            Some("https://github.com/misty/root.git")
        );

        assert_eq!(repos[1].name, "api");
        assert_eq!(repos[1].current_branch.as_deref(), Some("develop"));
        assert_eq!(
            repos[1].remote_url.as_deref(),
            Some("https://github.com/misty/api.git")
        );

        assert_eq!(repos[2].name, "web");
        assert_eq!(repos[2].current_branch.as_deref(), Some("feature/ui"));
        assert_eq!(repos[2].remote_url, None);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn errors_when_root_does_not_exist() {
        let missing = std::env::temp_dir().join("misty-definitely-missing-folder-12345");
        assert!(discover_repos(&missing).is_err());
    }
}
