//! Advanced Git inspection & workspace tools (Slice 6): blame, file history, bisect, worktrees,
//! submodules, LFS, and lost-commit recovery.

use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::git::{CheckoutGuard, Git};
use crate::git_client::GitMutationResult;
use crate::git_ops::GitCommitSummary;
use crate::git_rebase::{git_dir_path, mutation_ok};
use crate::git_recovery::save_recovery_point;
use crate::path::{check_git_ref_arg, check_git_rel_path, check_git_revision};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitBlameLine {
    pub line: u32,
    pub sha: String,
    pub short_sha: String,
    pub author: String,
    pub author_time: i64,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitBisectStatus {
    pub active: bool,
    pub current_sha: Option<String>,
    pub log_lines: Vec<String>,
    pub message: Option<String>,
}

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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitSubmoduleItem {
    pub path: String,
    pub sha: String,
    pub status: String,
    pub describe: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitLfsStatus {
    pub installed: bool,
    pub version: Option<String>,
    pub tracked_patterns: Vec<String>,
    pub files: Vec<String>,
    pub install_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitLostCommit {
    pub sha: String,
    pub short_sha: String,
    pub subject: String,
    pub author: String,
    pub date_iso: String,
    pub source: String, // "reflog" | "dangling"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reflog_action: Option<String>,
}

/// Returns line-by-line Git blame annotations for a file inside the checkout.
pub fn git_file_blame(root: &Path, relative: &str) -> Result<Vec<GitBlameLine>, String> {
    let rel = check_git_rel_path(relative)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let out = git
        .in_dir(root)
        .args(["blame", "--no-textconv", "--porcelain", "--", rel])
        .run()
        .map_err(|e| e.plain(None))?
        .text();

    let mut lines_out = Vec::new();
    let mut sha = String::new();
    let mut final_line: u32 = 0;
    let mut author = String::new();
    let mut author_time: i64 = 0;
    let mut summary = String::new();
    let mut cache: std::collections::HashMap<String, (String, i64, String)> =
        std::collections::HashMap::new();

    for raw in out.lines() {
        if raw.starts_with('\t') {
            if !sha.is_empty() && final_line > 0 {
                cache.insert(
                    sha.clone(),
                    (author.clone(), author_time, summary.clone()),
                );
                let short_sha = sha.chars().take(7).collect();
                lines_out.push(GitBlameLine {
                    line: final_line,
                    sha: sha.clone(),
                    short_sha,
                    author: author.clone(),
                    author_time,
                    summary: summary.clone(),
                });
            }
            continue;
        }
        let mut parts = raw.split_whitespace();
        if let (Some(first), Some(_orig), Some(final_s)) =
            (parts.next(), parts.next(), parts.next())
        {
            if first.len() == 40 && first.chars().all(|c| c.is_ascii_hexdigit()) {
                if let Ok(num) = final_s.parse::<u32>() {
                    sha = first.to_owned();
                    final_line = num;
                    if let Some((a, t, s)) = cache.get(&sha) {
                        author = a.clone();
                        author_time = *t;
                        summary = s.clone();
                    } else {
                        author.clear();
                        author_time = 0;
                        summary.clear();
                    }
                    continue;
                }
            }
        }
        if let Some(rest) = raw.strip_prefix("author ") {
            author = rest.to_owned();
        } else if let Some(rest) = raw.strip_prefix("author-time ") {
            author_time = rest.parse::<i64>().unwrap_or(0);
        } else if let Some(rest) = raw.strip_prefix("summary ") {
            summary = rest.to_owned();
        }
    }
    Ok(lines_out)
}

/// Returns commit history following renames for one workspace-relative file (`git log --follow`).
pub fn git_file_history(
    root: &Path,
    relative: &str,
    limit: u32,
) -> Result<Vec<GitCommitSummary>, String> {
    let rel = check_git_rel_path(relative)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let max_arg = format!("--max-count={}", limit.clamp(1, 500));
    let out = git
        .in_dir(root)
        .args([
            "log",
            "--follow",
            &max_arg,
            "--format=%H%x1f%h%x1f%s%x1f%an%x1f%aI%x1f%P%x1f%D%x1f%b%x1e",
            "--",
            rel,
        ])
        .run()
        .map_err(|e| e.plain(None))?
        .text();
    let mut commits = Vec::new();
    for rec in out.split('\x1e') {
        let trimmed = rec.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('\x1f').collect();
        if parts.len() < 7 {
            continue;
        }
        commits.push(GitCommitSummary {
            sha: parts[0].to_owned(),
            short_sha: parts[1].to_owned(),
            subject: parts[2].to_owned(),
            author: parts[3].to_owned(),
            date_iso: parts[4].to_owned(),
            parent_ids: parts[5]
                .split_whitespace()
                .map(str::to_owned)
                .collect(),
            decorations: parts[6].to_owned(),
            body: parts.get(7).copied().unwrap_or("").trim().to_owned(),
        });
    }
    Ok(commits)
}

pub fn git_bisect_status(root: &Path) -> Result<GitBisectStatus, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    let gdir = git_dir_path(&git, root)?;
    let active = gdir.join("BISECT_START").exists();
    let current_sha = git
        .in_dir(root)
        .args(["rev-parse", "--short", "HEAD"])
        .run()
        .ok()
        .map(|o| o.text());
    let log_lines = if active {
        git.in_dir(root)
            .args(["bisect", "log"])
            .run()
            .map(|o| o.text().lines().map(str::to_owned).collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    Ok(GitBisectStatus {
        active,
        current_sha,
        log_lines,
        message: None,
    })
}

pub fn git_bisect_start(root: &Path, bad: &str, good: &str) -> Result<GitBisectStatus, String> {
    check_git_revision(bad)?;
    check_git_revision(good)?;
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let _ = save_recovery_point(&git, root, "Start bisect", &[])?;
    let out = git
        .in_dir(root)
        .args(["bisect", "start", bad, good])
        .run()
        .map_err(|e| e.plain(None))?
        .text();
    let mut status = git_bisect_status(root)?;
    status.message = Some(out);
    Ok(status)
}

pub fn git_bisect_mark(root: &Path, verdict: &str) -> Result<GitBisectStatus, String> {
    if !matches!(verdict, "good" | "bad" | "skip") {
        return Err("Bisect mark must be good, bad, or skip.".into());
    }
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let out = git
        .in_dir(root)
        .args(["bisect", verdict])
        .run()
        .map_err(|e| e.plain(None))?
        .text();
    let mut status = git_bisect_status(root)?;
    status.message = Some(out);
    Ok(status)
}

pub fn git_bisect_reset(root: &Path) -> Result<GitBisectStatus, String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let out = git
        .in_dir(root)
        .args(["bisect", "reset"])
        .run()
        .map_err(|e| e.plain(None))?
        .text();
    let mut status = git_bisect_status(root)?;
    status.message = Some(out);
    Ok(status)
}

pub fn git_worktree_list(root: &Path) -> Result<Vec<GitWorktreeItem>, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    let out = git
        .in_dir(root)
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

pub fn git_worktree_add(
    root: &Path,
    path: &str,
    branch: &str,
    create_branch: bool,
) -> Result<(), String> {
    let target_path = path.trim();
    if target_path.is_empty() || target_path.starts_with('-') {
        return Err("Enter a valid folder path for the new worktree.".into());
    }
    let clean_branch = check_git_ref_arg(branch, "branch name")?;
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let mut args: Vec<&str> = vec!["worktree", "add"];
    if create_branch {
        args.extend(["-b", &clean_branch, target_path]);
    } else {
        args.extend([target_path, &clean_branch]);
    }
    git.in_dir(root)
        .args(args)
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(())
}

pub fn git_worktree_remove(
    root: &Path,
    path: &str,
    force: bool,
) -> Result<GitMutationResult, String> {
    let target_path = path.trim();
    if target_path.is_empty() || target_path.starts_with('-') {
        return Err("Invalid worktree path.".into());
    }
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let recovery = save_recovery_point(&git, root, &format!("Remove worktree {target_path}"), &[])?;
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push("--");
    args.push(target_path);
    git.in_dir(root)
        .args(args)
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(mutation_ok(
        &git,
        root,
        format!("Removed worktree {target_path}."),
        Some(recovery),
    ))
}

pub fn git_submodules_list(root: &Path) -> Result<Vec<GitSubmoduleItem>, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    let out = git
        .in_dir(root)
        .args(["submodule", "status", "--recursive"])
        .run()
        .map_err(|e| e.plain(None))?
        .text();
    let mut list = Vec::new();
    for line in out.lines() {
        if line.len() < 2 {
            continue;
        }
        let status = match line.as_bytes()[0] {
            b'-' => "uninitialized",
            b'+' => "modified",
            b'U' => "conflicted",
            _ => "clean",
        }
        .to_owned();
        let rest = line[1..].trim();
        let mut parts = rest.split_whitespace();
        let Some(sha) = parts.next() else { continue };
        let Some(path) = parts.next() else { continue };
        let describe = parts
            .next()
            .map(|s| s.trim_matches(&['(', ')'][..]).to_owned());
        list.push(GitSubmoduleItem {
            path: path.to_owned(),
            sha: sha.to_owned(),
            status,
            describe,
        });
    }
    Ok(list)
}

pub fn git_submodules_update(root: &Path, init: bool) -> Result<String, String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let mut args = vec!["submodule", "update", "--recursive"];
    if init {
        args.push("--init");
    }
    let out = git
        .in_dir(root)
        .args(args)
        .network()
        .run()
        .map_err(|e| e.plain(None))?
        .text();
    Ok(if out.is_empty() {
        "Submodules are up to date.".into()
    } else {
        out
    })
}

pub fn git_lfs_status(root: &Path) -> Result<GitLfsStatus, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    let version = git
        .in_dir(root)
        .args(["lfs", "version"])
        .run()
        .ok()
        .map(|o| o.text())
        .filter(|s| !s.is_empty());
    let Some(version) = version else {
        return Ok(GitLfsStatus {
            installed: false,
            version: None,
            tracked_patterns: Vec::new(),
            files: Vec::new(),
            install_hint: Some(
                "Install Git LFS (macOS: `brew install git-lfs && git lfs install`; Linux: `sudo apt install git-lfs && git lfs install`).".into(),
            ),
        });
    };
    let tracked_raw = git
        .in_dir(root)
        .args(["lfs", "track"])
        .run()
        .map(|o| o.text())
        .unwrap_or_default();
    let tracked_patterns = tracked_raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("Listing tracked patterns"))
        .map(str::to_owned)
        .collect();
    let files_raw = git
        .in_dir(root)
        .args(["lfs", "ls-files", "--name-only"])
        .run()
        .map(|o| o.text())
        .unwrap_or_default();
    let files = files_raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    Ok(GitLfsStatus {
        installed: true,
        version: Some(version),
        tracked_patterns,
        files,
        install_hint: None,
    })
}

pub fn git_lfs_pull(root: &Path) -> Result<String, String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let out = git
        .in_dir(root)
        .args(["lfs", "pull"])
        .network()
        .run()
        .map_err(|e| e.plain(None))?
        .text();
    Ok(if out.is_empty() {
        "Pulled Git LFS objects.".into()
    } else {
        out
    })
}

pub fn git_lfs_track(root: &Path, pattern: &str) -> Result<String, String> {
    let trimmed = pattern.trim();
    if trimmed.is_empty() || trimmed.starts_with('-') {
        return Err("Enter a valid file pattern (for example `*.psd`).".into());
    }
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let out = git
        .in_dir(root)
        .args(["lfs", "track", "--", trimmed])
        .run()
        .map_err(|e| e.plain(None))?
        .text();
    Ok(out)
}

/// Lists recent reflog commits and dangling/unreachable commits so lost work can be recovered.
pub fn git_lost_commits(root: &Path, limit: u32) -> Result<Vec<GitLostCommit>, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    let max = limit.clamp(1, 200);
    let mut seen = HashSet::new();
    let mut results = Vec::new();

    let reflog_out = git
        .in_dir(root)
        .args([
            "log",
            "-g",
            &format!("-n{max}"),
            "--format=%H%x1f%h%x1f%s%x1f%an%x1f%aI%x1f%gs%x1e",
        ])
        .run()
        .map(|o| o.text())
        .unwrap_or_default();
    for rec in reflog_out.split('\x1e') {
        let trimmed = rec.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('\x1f').collect();
        if parts.len() < 6 {
            continue;
        }
        let sha = parts[0].to_owned();
        if !seen.insert(sha.clone()) {
            continue;
        }
        results.push(GitLostCommit {
            sha,
            short_sha: parts[1].to_owned(),
            subject: parts[2].to_owned(),
            author: parts[3].to_owned(),
            date_iso: parts[4].to_owned(),
            source: "reflog".into(),
            reflog_action: Some(parts[5].to_owned()),
        });
    }

    let fsck_out = git
        .in_dir(root)
        .args(["fsck", "--no-reflogs", "--unreachable", "--no-progress"])
        .run()
        .map(|o| o.text())
        .unwrap_or_default();
    for line in fsck_out.lines() {
        let rest = line
            .strip_prefix("unreachable commit ")
            .or_else(|| line.strip_prefix("dangling commit "));
        let Some(sha) = rest.map(str::trim) else {
            continue;
        };
        if sha.len() < 7 || !seen.insert(sha.to_owned()) {
            continue;
        }
        if results.len() >= max as usize {
            break;
        }
        if let Ok(info) = git
            .in_dir(root)
            .args(["log", "-1", "--format=%H%x1f%h%x1f%s%x1f%an%x1f%aI", sha])
            .run()
        {
            let text = info.text();
            let parts: Vec<&str> = text.split('\x1f').collect();
            if parts.len() >= 5 {
                results.push(GitLostCommit {
                    sha: parts[0].to_owned(),
                    short_sha: parts[1].to_owned(),
                    subject: parts[2].to_owned(),
                    author: parts[3].to_owned(),
                    date_iso: parts[4].to_owned(),
                    source: "dangling".into(),
                    reflog_action: None,
                });
            }
        }
    }

    Ok(results)
}

/// Recovers any commit (reflog or dangling) safely by creating a new branch pointing at it.
pub fn git_recover_commit(
    root: &Path,
    sha: &str,
    branch_name: &str,
) -> Result<GitMutationResult, String> {
    check_git_revision(sha)?;
    let clean_branch = check_git_ref_arg(branch_name, "branch name")?;
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let recovery = save_recovery_point(
        &git,
        root,
        &format!("Recover {sha} to {clean_branch}"),
        &[],
    )?;
    git.in_dir(root)
        .args(["branch", "--", &clean_branch, sha])
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(mutation_ok(
        &git,
        root,
        format!("Recovered commit into new branch `{clean_branch}`."),
        Some(recovery),
    ))
}

#[cfg(test)]
#[path = "git_advanced_tests.rs"]
mod tests;
