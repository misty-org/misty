//! Advanced Git inspection & workspace tools (Slice 6): blame, file history, bisect, worktrees,
//! submodules, LFS, and lost-commit recovery.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::git::{CheckoutGuard, Repo, LONG};
use crate::git_client::GitMutationResult;
use crate::git_ops::GitCommitSummary;
use crate::git_recovery::{self as recovery, Undo};
use crate::git_snapshot;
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
    #[serde(default)]
    pub current_subject: Option<String>,
    pub log_lines: Vec<String>,
    /// What to do next, or the commit that was found.
    pub message: Option<String>,
    /// The first bad commit, once the search is over.
    #[serde(default)]
    pub culprit: Option<String>,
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
    let repo = Repo::read(root)?;
    let out = repo
        .run()
        .args(["blame", "--no-textconv", "--porcelain", "--"])
        .arg(format!("{}{rel}", repo.prefix))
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
            if matches!(first.len(), 40 | 64) && first.chars().all(|c| c.is_ascii_hexdigit()) {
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

/// Returns commit history following renames for one file of the opened folder.
pub fn git_file_history(
    root: &Path,
    relative: &str,
    limit: u32,
) -> Result<Vec<GitCommitSummary>, String> {
    let rel = check_git_rel_path(relative)?;
    let repo = Repo::read(root)?;
    if repo.head().is_none() {
        return Ok(Vec::new());
    }
    let path = format!("{}{rel}", repo.prefix);
    crate::git_ops::log_file(&repo, &path, limit)
}

pub fn git_bisect_status(root: &Path) -> Result<GitBisectStatus, String> {
    bisect_status(&Repo::read(root)?)
}

fn bisect_status(repo: &Repo) -> Result<GitBisectStatus, String> {
    let active = repo.has("BISECT_START");
    let log_lines: Vec<String> = if active {
        repo.run()
            .args(["bisect", "log"])
            .run()
            .map(|o| o.lines())
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    // Git writes "# first bad commit: [sha] subject" once it knows.
    let found = log_lines
        .iter()
        .rev()
        .find_map(|line| line.strip_prefix("# first bad commit: ["))
        .and_then(|rest| rest.split_once(']'))
        .map(|(sha, subject)| (sha.to_owned(), subject.trim().to_owned()));
    let message = match &found {
        Some((sha, subject)) => Some(format!(
            "Found it. {} {subject} is the first bad commit.",
            &sha[..sha.len().min(7)]
        )),
        None if active => Some(match steps_to_go(repo) {
            Some(0) | None => "Test this commit, then mark it good or bad.".into(),
            Some(steps) => format!(
                "Test this commit, then mark it good or bad. About {steps} more step{} after this one.",
                if steps == 1 { "" } else { "s" }
            ),
        }),
        None => None,
    };
    Ok(GitBisectStatus {
        active,
        current_sha: repo.ask(["rev-parse", "--short", "HEAD"]),
        current_subject: repo.ask(["log", "-1", "--format=%s", "HEAD"]),
        log_lines,
        message,
        culprit: found.map(|(sha, _)| sha),
    })
}

fn steps_to_go(repo: &Repo) -> Option<u32> {
    let refs = repo
        .run()
        .args(["for-each-ref", "--format=%(refname)", "refs/bisect"])
        .run()
        .ok()?
        .lines();
    let mut run = repo.run().args(["rev-list", "--bisect-vars"]);
    for name in &refs {
        if name == "refs/bisect/bad" {
            run = run.arg(name);
        } else if name.starts_with("refs/bisect/good-") {
            run = run.arg(format!("^{name}"));
        }
    }
    let vars = run.run().ok()?.lines();
    vars.iter()
        .find_map(|line| line.strip_prefix("bisect_steps="))?
        .parse()
        .ok()
}

fn bisect(root: &Path, args: &[&str]) -> Result<GitBisectStatus, String> {
    let repo = Repo::write_files(root)?;
    if args[0] == "start" {
        repo.ensure_idle()?;
        if repo.has("BISECT_START") {
            return Err("End the bisect in progress first.".into());
        }
    }
    let run = repo.run().timeout(LONG).arg("bisect").args(args).run();
    if let Err(error) = run {
        if args[0] == "start" {
            // A start Git refused still leaves its own notes behind.
            let _ = repo.run().args(["bisect", "reset"]).run();
        }
        // Git also stops with an error when only skipped commits are left.
        let said = error.stdout();
        if said.contains("only 'skip'ped commits left") {
            let mut status = bisect_status(&repo)?;
            status.message =
                Some("Only skipped commits are left, so the first bad one is among them.".into());
            return Ok(status);
        }
        return Err(error.plain(None));
    }
    bisect_status(&repo)
}

pub fn git_bisect_start(root: &Path, bad: &str, good: &str) -> Result<GitBisectStatus, String> {
    let (bad, good) = (check_git_revision(bad)?, check_git_revision(good)?);
    bisect(root, &["start", &bad, &good])
}

pub fn git_bisect_mark(root: &Path, verdict: &str) -> Result<GitBisectStatus, String> {
    if !matches!(verdict, "good" | "bad" | "skip") {
        return Err("Mark the commit good, bad or skip.".into());
    }
    bisect(root, &[verdict])
}

pub fn git_bisect_reset(root: &Path) -> Result<GitBisectStatus, String> {
    bisect(root, &["reset"])
}

pub fn git_worktree_list(root: &Path) -> Result<Vec<GitWorktreeItem>, String> {
    list_worktrees(&Repo::read(root)?)
}

fn list_worktrees(repo: &Repo) -> Result<Vec<GitWorktreeItem>, String> {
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

pub fn git_worktree_remove(
    root: &Path,
    path: &str,
    force: bool,
) -> Result<GitMutationResult, String> {
    let folder = worktree_path(root, path)?;
    let repo = Repo::write(root)?;
    let same = |one: &Path, two: &Path| one.canonicalize().ok() == two.canonicalize().ok();
    if same(&folder, &repo.top) {
        return Err("You have this worktree open. Remove it from another one.".into());
    }
    let listed = list_worktrees(&repo)?;
    let item = listed
        .iter()
        .find(|item| !item.main && (Path::new(&item.path) == folder || same(Path::new(&item.path), &folder)))
        .ok_or("That folder isn't one of this repository's worktrees.")?;
    let action = format!("Remove worktree {}", item.path);
    let remove = || {
        let mut run = repo.run().timeout(LONG).args(["worktree", "remove"]);
        if force {
            run = run.arg("--force");
        }
        run.arg("--")
            .arg(&item.path)
            .run()
            .map(|_| ())
            .map_err(|e| e.plain(None))
    };
    let mut point = None;
    if folder.is_dir() {
        // Nothing else may write there while its last state is copied.
        let _guard = CheckoutGuard::acquire(&folder)?;
        let inside = Repo::read(&folder)?;
        let before = git_snapshot::take(&inside)?;
        let saved = recovery::save(
            &repo,
            &action,
            Undo::RemovedWorktree {
                path: item.path.clone(),
                branch: item.branch.clone(),
                before,
            },
        )?;
        recovery::forget_all(&inside, || remove()).inspect_err(|_| {
            recovery::forget(&repo, &saved.id);
        })?;
        point = Some(saved);
    } else {
        remove()?;
    }
    Ok(GitMutationResult {
        sha: repo.head(),
        recovery_point: point,
        outcome: Some(format!("Removed worktree {}.", item.path)),
        ..Default::default()
    })
}

pub fn git_submodules_list(root: &Path) -> Result<Vec<GitSubmoduleItem>, String> {
    let repo = Repo::read(root)?;
    let out = repo
        .run()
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
    let repo = Repo::write_files(root)?;
    let mut args = vec!["submodule", "update", "--recursive"];
    if init {
        args.push("--init");
    }
    let out = repo
        .run()
        .args(args)
        .network()
        .timeout(LONG)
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
    let repo = Repo::read(root)?;
    let version = repo
        .run()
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
    let tracked_raw = repo
        .run()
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
    let files_raw = repo
        .run()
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
    let repo = Repo::write_files(root)?;
    let out = repo
        .run()
        .args(["lfs", "pull"])
        .network()
        .timeout(LONG)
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
    let repo = Repo::write_files(root)?;
    let out = repo
        .run()
        .args(["lfs", "track", "--", trimmed])
        .run()
        .map_err(|e| e.plain(None))?
        .text();
    Ok(out)
}

/// Lists commits that only the reflog or nothing at all points at, so lost work can come back.
/// This reads every object, so ask only when the person opens the list.
pub fn git_lost_commits(root: &Path, limit: u32) -> Result<Vec<GitLostCommit>, String> {
    let repo = Repo::read(root)?;
    let max = limit.clamp(1, 200);
    let mut seen = HashSet::new();
    let mut results = Vec::new();

    let reflog_out = repo
        .run()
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

    let fsck_out = repo
        .run()
        .timeout(LONG)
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
        if let Ok(info) = repo
            .run()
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

/// Recovers any commit by making a new branch that points at it.
pub fn git_recover_commit(
    root: &Path,
    sha: &str,
    branch_name: &str,
) -> Result<GitMutationResult, String> {
    let sha = check_git_revision(sha)?;
    let branch = check_git_ref_arg(branch_name, "branch name")?;
    let repo = Repo::write(root)?;
    repo.run()
        .args(["branch", "--no-track", "--", &branch, &sha])
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(GitMutationResult {
        sha: Some(sha),
        outcome: Some(format!("The commit is on the new branch {branch}.")),
        ..Default::default()
    })
}

#[cfg(test)]
#[path = "git_advanced_tests.rs"]
mod tests;
