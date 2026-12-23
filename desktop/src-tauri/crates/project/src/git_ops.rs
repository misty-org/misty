use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::git::{CheckoutGuard, Git};
use crate::path::{check_git_ref_arg, check_git_rel_path, check_git_revision};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitSummary {
    pub sha: String,
    pub short_sha: String,
    pub subject: String,
    pub author: String,
    pub date_iso: String,
    pub parent_ids: Vec<String>,
    pub decorations: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatusEntry {
    pub path: String,
    pub status: String,
    pub staged: bool,
    pub unstaged: bool,
    pub untracked: bool,
    pub conflicted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatusSnapshot {
    pub branch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub head_oid: Option<String>,
    pub entries: Vec<GitStatusEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitBranchInfo {
    pub name: String,
    pub local_name: String,
    pub remote: bool,
    pub current: bool,
    pub oid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub committed_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitBranchesSnapshot {
    pub current: Option<String>,
    pub upstream: Option<String>,
    pub head: String,
    pub branches: Vec<GitBranchInfo>,
}

pub fn git_status(root: &Path) -> Result<GitStatusSnapshot, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    let out = git
        .in_dir(root)
        .args([
            "status",
            "--porcelain=v2",
            "--branch",
            "--untracked-files=all",
            "-z",
        ])
        .run()
        .map_err(|e| e.plain(None))?;
    let raw = out.raw();
    let mut branch = String::new();
    let mut upstream = None;
    let mut ahead = 0u32;
    let mut behind = 0u32;
    let mut head_oid = None;
    let mut entries = Vec::new();
    let mut tokens = raw.split('\0');
    while let Some(rec) = tokens.next() {
        if rec.is_empty() {
            continue;
        }
        if let Some(rest) = rec.strip_prefix("# branch.oid ") {
            if rest != "(initial)" {
                head_oid = Some(rest.to_owned());
            }
        } else if let Some(rest) = rec.strip_prefix("# branch.head ") {
            branch = rest.to_owned();
        } else if let Some(rest) = rec.strip_prefix("# branch.upstream ") {
            upstream = Some(rest.to_owned());
        } else if let Some(rest) = rec.strip_prefix("# branch.ab ") {
            for part in rest.split_whitespace() {
                if let Some(n) = part.strip_prefix('+') {
                    ahead = n.parse().unwrap_or(0);
                } else if let Some(n) = part.strip_prefix('-') {
                    behind = n.parse().unwrap_or(0);
                }
            }
        } else if let Some(rest) = rec.strip_prefix("1 ") {
            let parts: Vec<&str> = rest.splitn(8, ' ').collect();
            if parts.len() == 8 {
                let xy = parts[0];
                let path = parts[7].to_owned();
                let x = xy.chars().next().unwrap_or('.');
                let y = xy.chars().nth(1).unwrap_or('.');
                entries.push(GitStatusEntry {
                    path,
                    status: xy.to_owned(),
                    staged: x != '.',
                    unstaged: y != '.',
                    untracked: false,
                    conflicted: false,
                });
            }
        } else if let Some(rest) = rec.strip_prefix("2 ") {
            let parts: Vec<&str> = rest.splitn(9, ' ').collect();
            let _orig = tokens.next();
            if parts.len() == 9 {
                let xy = parts[0];
                let path = parts[8].to_owned();
                let x = xy.chars().next().unwrap_or('.');
                let y = xy.chars().nth(1).unwrap_or('.');
                entries.push(GitStatusEntry {
                    path,
                    status: xy.to_owned(),
                    staged: x != '.',
                    unstaged: y != '.',
                    untracked: false,
                    conflicted: false,
                });
            }
        } else if let Some(rest) = rec.strip_prefix("u ") {
            let parts: Vec<&str> = rest.splitn(10, ' ').collect();
            if parts.len() == 10 {
                entries.push(GitStatusEntry {
                    path: parts[9].to_owned(),
                    status: parts[0].to_owned(),
                    staged: false,
                    unstaged: false,
                    untracked: false,
                    conflicted: true,
                });
            }
        } else if let Some(path) = rec.strip_prefix("? ") {
            entries.push(GitStatusEntry {
                path: path.to_owned(),
                status: "??".to_owned(),
                staged: false,
                unstaged: false,
                untracked: true,
                conflicted: false,
            });
        }
    }
    Ok(GitStatusSnapshot {
        branch,
        upstream,
        ahead,
        behind,
        head_oid,
        entries,
    })
}

pub fn git_commits(
    root: &Path,
    limit: u32,
    offset: u32,
    all: bool,
    anchor: Option<&str>,
) -> Result<Vec<GitCommitSummary>, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    let cap = limit.clamp(1, 500).to_string();
    let skip = format!("--skip={offset}");
    let mut run = git.in_dir(root).args([
        "log",
        "--no-color",
        "--no-show-signature",
        "-n",
        &cap,
        &skip,
        "--topo-order",
        "--decorate=full",
        "-z",
        "--pretty=format:%H%x00%h%x00%s%x00%an%x00%aI%x00%P%x00%D%x00%b",
    ]);
    if all {
        run = run.args(["--all", "--tags"]);
    } else if let Some(rev) = anchor {
        let checked = check_git_revision(rev)?;
        run = run.arg(checked);
    } else {
        if git2::Repository::discover(root).is_ok_and(|repo| {
            repo.head()
                .is_err_and(|e| e.code() == git2::ErrorCode::UnbornBranch)
        }) {
            return Ok(Vec::new());
        }
        run = run.arg("HEAD");
    }
    let out = match run.arg("--").run() {
        Ok(o) => o,
        Err(err) if err.stderr().contains("does not have any commits yet") => {
            return Ok(Vec::new());
        }
        Err(err) => return Err(err.plain(None)),
    };
    let raw = out.raw();
    let fields: Vec<&str> = raw.split('\0').collect();
    let mut commits = Vec::new();
    for parts in fields.chunks_exact(8) {
        if parts[0].is_empty() {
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
            body: parts[7].trim_end().to_owned(),
        });
    }
    Ok(commits)
}

pub fn git_branches(root: &Path) -> Result<GitBranchesSnapshot, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    let head = git
        .in_dir(root)
        .args(["rev-parse", "HEAD"])
        .run()
        .map(|o| o.text())
        .unwrap_or_default();
    let current = git
        .in_dir(root)
        .args(["symbolic-ref", "--short", "HEAD"])
        .run()
        .ok()
        .map(|o| o.text())
        .filter(|s| !s.is_empty());
    let upstream = git
        .in_dir(root)
        .args(["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"])
        .run()
        .ok()
        .map(|o| o.text())
        .filter(|s| !s.is_empty());
    let out = git
        .in_dir(root)
        .args([
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname)%09%(refname:short)%09%(objectname)%09%(upstream:short)%09%(committerdate:unix)%09%(HEAD)",
            "refs/heads",
            "refs/remotes",
        ])
        .run()
        .map_err(|e| e.plain(None))?;
    let mut branches = Vec::new();
    for line in out.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 6 {
            continue;
        }
        let full = parts[0];
        let short = parts[1];
        if full.ends_with("/HEAD") {
            continue;
        }
        let remote = full.starts_with("refs/remotes/");
        let local_name = if remote {
            short
                .split_once('/')
                .map(|(_, rest)| rest)
                .unwrap_or(short)
                .to_owned()
        } else {
            short.to_owned()
        };
        branches.push(GitBranchInfo {
            name: short.to_owned(),
            local_name,
            remote,
            current: parts[5] == "*",
            oid: parts[2].to_owned(),
            upstream: (!parts[3].is_empty()).then(|| parts[3].to_owned()),
            committed_at: parts[4].parse().ok(),
        });
    }
    Ok(GitBranchesSnapshot {
        current,
        upstream,
        head,
        branches,
    })
}

pub fn git_stage(root: &Path, paths: &[String]) -> Result<(), String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    for path in paths {
        check_git_rel_path(path)?;
    }
    let mut run = git.in_dir(root).args(["--literal-pathspecs", "add", "-A", "--"]);
    run = run.args(paths);
    run.run().map_err(|e| e.plain(None))?;
    Ok(())
}

pub fn git_unstage(root: &Path, paths: &[String]) -> Result<(), String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    for path in paths {
        check_git_rel_path(path)?;
    }
    let has_head = git
        .in_dir(root)
        .args(["rev-parse", "--verify", "HEAD"])
        .run()
        .is_ok();
    let mut run = if has_head {
        git.in_dir(root)
            .args(["--literal-pathspecs", "reset", "-q", "HEAD", "--"])
    } else {
        git.in_dir(root)
            .args(["--literal-pathspecs", "rm", "--cached", "-q", "--"])
    };
    run = run.args(paths);
    run.run().map_err(|e| e.plain(None))?;
    Ok(())
}

pub fn git_commit_diff(root: &Path, sha: &str, parent_number: Option<u32>) -> Result<String, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    let clean = check_git_revision(sha)?;
    let out = if let Some(num) = parent_number {
        if num == 0 {
            return Err("Choose a parent of the selected commit.".into());
        }
        git.in_dir(root)
            .args([
                "diff",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                "--unified=3",
                &format!("{clean}^{num}"),
                &clean,
                "--",
            ])
            .run()
            .map_err(|e| e.plain(None))?
    } else {
        git.in_dir(root)
            .args([
                "show",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                "--unified=3",
                "--format=",
                "--patch",
                &clean,
                "--",
            ])
            .run()
            .map_err(|e| e.plain(None))?
    };
    Ok(out.raw())
}

pub fn git_working_diff(root: &Path, scope: &str) -> Result<String, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    let mut args = vec![
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "--unified=3",
    ];
    match scope {
        "staged" => args.push("--cached"),
        "unstaged" => {}
        _ => args.push("HEAD"),
    }
    args.push("--");
    let out = git
        .in_dir(root)
        .args(args)
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(out.raw())
}

pub fn git_switch_branch(root: &Path, name: &str, create: bool) -> Result<(), String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let branch = check_git_ref_arg(name, "branch name")?;
    let mut run = git.in_dir(root).arg("switch");
    if create {
        run = run.arg("-c");
    }
    run.arg(&branch).run().map_err(|e| e.plain(None))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init_repo(dir: &Path) {
        let git = Git::find().unwrap();
        git.in_dir(dir).args(["init", "-b", "main"]).run().unwrap();
        git.in_dir(dir)
            .args(["config", "user.name", "Test User"])
            .run()
            .unwrap();
        git.in_dir(dir)
            .args(["config", "user.email", "test@example.com"])
            .run()
            .unwrap();
        std::fs::write(dir.join("README.md"), "# Hello\n").unwrap();
        git.in_dir(dir).args(["add", "."]).run().unwrap();
        git.in_dir(dir)
            .args(["commit", "-m", "Initial commit"])
            .run()
            .unwrap();
    }

    #[test]
    fn reads_status_branches_and_all_commits() {
        let dir = tempfile::tempdir().unwrap();
        init_repo(dir.path());
        git_switch_branch(dir.path(), "feature/one", true).unwrap();
        std::fs::write(dir.path().join("a.txt"), "hello\n").unwrap();
        git_stage(dir.path(), &["a.txt".into()]).unwrap();
        let status = git_status(dir.path()).unwrap();
        assert_eq!(status.branch, "feature/one");
        assert_eq!(status.entries.len(), 1);
        assert!(status.entries[0].staged);
        let git = Git::find().unwrap();
        git.in_dir(dir.path())
            .args(["commit", "-m", "Add a"])
            .run()
            .unwrap();
        git_switch_branch(dir.path(), "main", false).unwrap();
        let all_commits = git_commits(dir.path(), 50, 0, true, None).unwrap();
        assert_eq!(all_commits.len(), 2);
        let branches = git_branches(dir.path()).unwrap();
        assert_eq!(branches.current.as_deref(), Some("main"));
        assert_eq!(branches.branches.len(), 2);
    }
}
