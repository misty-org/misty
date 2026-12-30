use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::project::git::{Repo, LONG};
use crate::project::path::{check_git_ref_arg, check_git_rel_path, check_git_revision};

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
    /// Where the opened folder sits inside the repository. Every path starts at the repository.
    #[serde(default)]
    pub prefix: String,
    #[serde(default = "yes")]
    pub has_remotes: bool,
    /// The merge, rebase, cherry-pick or revert Git is in the middle of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unfinished: Option<String>,
    pub entries: Vec<GitStatusEntry>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitBranchInfo {
    pub name: String,
    pub local_name: String,
    pub remote: bool,
    pub current: bool,
    /// Checked out in another worktree.
    #[serde(default)]
    pub occupied: bool,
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
    /// The upstream's full name, when it is a branch on a remote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_ref: Option<String>,
    pub head: String,
    pub branches: Vec<GitBranchInfo>,
}

pub fn git_status(root: &Path) -> Result<GitStatusSnapshot, String> {
    let repo = Repo::read(root)?;
    let out = repo
        .run()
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
        // A remote that can't be read is not evidence that there is none.
        has_remotes: repo
            .run()
            .arg("remote")
            .run()
            .map_or(true, |out| !out.lines().is_empty()),
        unfinished: repo.unfinished().map(str::to_owned),
        prefix: repo.prefix,
        entries,
    })
}

/// Which commits to read, newest first.
#[derive(Debug, Clone, Default)]
pub struct CommitQuery<'a> {
    pub limit: u32,
    pub offset: u32,
    pub anchor: Option<&'a str>,
}

const COMMIT_FORMAT: &str = "--pretty=format:%H%x00%h%x00%s%x00%an%x00%aI%x00%P%x00%D%x00%b";
/// Copies older versions of Misty kept. They are not part of the person's history.
const HIDDEN: &str = "refs/misty-recovery/*";

fn parse_commits(raw: &str) -> Vec<GitCommitSummary> {
    let fields: Vec<&str> = raw.split('\0').collect();
    fields
        .chunks_exact(8)
        .filter(|parts| !parts[0].is_empty())
        .map(|parts| GitCommitSummary {
            sha: parts[0].to_owned(),
            short_sha: parts[1].to_owned(),
            subject: parts[2].to_owned(),
            author: parts[3].to_owned(),
            date_iso: parts[4].to_owned(),
            parent_ids: parts[5].split_whitespace().map(str::to_owned).collect(),
            decorations: parts[6].to_owned(),
            body: parts[7].trim_end().chars().take(16384).collect(),
        })
        .collect()
}

pub fn git_commits(root: &Path, query: &CommitQuery<'_>) -> Result<Vec<GitCommitSummary>, String> {
    let repo = Repo::read(root)?;
    let from = match query.anchor {
        Some(rev) => check_git_revision(rev)?,
        None if repo.head().is_none() => return Ok(Vec::new()),
        None => "HEAD".into(),
    };
    repo.run()
        .args([
            "log",
            "--no-color",
            "--no-show-signature",
            "--topo-order",
            "--decorate=full",
            "-z",
            COMMIT_FORMAT,
        ])
        .arg(format!("--decorate-refs-exclude={HIDDEN}"))
        .arg(format!("--max-count={}", query.limit.clamp(1, 500)))
        .arg(format!("--skip={}", query.offset))
        .args([from.as_str(), "--"])
        .run()
        .map(|out| parse_commits(&out.raw()))
        .map_err(|e| e.plain(None))
}

pub fn git_branches(root: &Path) -> Result<GitBranchesSnapshot, String> {
    let repo = Repo::read(root)?;
    let remotes = repo
        .run()
        .arg("remote")
        .run()
        .map_err(|e| e.plain(None))?
        .lines();
    let out = repo
        .run()
        .args([
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname)%00%(objectname)%00%(upstream:short)%00%(committerdate:unix)%00%(HEAD)%00%(if)%(worktreepath)%(then)1%(end)%00%(symref)%00%(upstream)",
            "refs/heads/",
            "refs/remotes/",
        ])
        .run()
        .map_err(|e| e.plain(None))?;
    let mut branches = Vec::new();
    let mut upstream_ref = None;
    for line in out.lines() {
        let parts: Vec<&str> = line.split('\0').collect();
        // A symbolic ref is only another name for a branch that is already listed.
        if parts.len() < 8 || !parts[6].is_empty() || line.contains('\u{fffd}') {
            continue;
        }
        let (name, local_name, remote) = if let Some(name) = parts[0].strip_prefix("refs/heads/") {
            (name, name, false)
        } else if let Some(name) = parts[0].strip_prefix("refs/remotes/") {
            // A remote's own name may contain a slash.
            let local = remotes
                .iter()
                .filter_map(|remote| name.strip_prefix(remote.as_str())?.strip_prefix('/'))
                .min_by_key(|rest| rest.len());
            let Some(local) = local else { continue };
            (name, local, true)
        } else {
            continue;
        };
        let current = parts[4] == "*";
        if current && parts[7].starts_with("refs/remotes/") {
            upstream_ref = Some(parts[7].to_owned());
        }
        branches.push(GitBranchInfo {
            name: name.to_owned(),
            local_name: local_name.to_owned(),
            remote,
            current,
            occupied: !remote && !current && parts[5] == "1",
            oid: parts[1].to_owned(),
            upstream: (!parts[2].is_empty()).then(|| parts[2].to_owned()),
            committed_at: parts[3].parse().ok(),
        });
    }
    let current = repo.branch();
    Ok(GitBranchesSnapshot {
        upstream: branches
            .iter()
            .find(|branch| branch.current)
            .and_then(|branch| branch.upstream.clone()),
        upstream_ref,
        current,
        head: repo.head().unwrap_or_default(),
        branches,
    })
}

fn edit_index(root: &Path, paths: &[String], stage: bool) -> Result<(), String> {
    let repo = Repo::write_files(root)?;
    for path in paths {
        check_git_rel_path(path)?;
    }
    let run = repo.run().timeout(LONG).arg("--literal-pathspecs");
    let run = if stage {
        run.args(["add", "-A", "--"])
    } else if repo.head().is_some() {
        run.args(["reset", "-q", "HEAD", "--"])
    } else {
        // A branch without commits has no HEAD to reset to.
        let run = run.args(["rm", "--cached", "-r", "-q", "--"]);
        if paths.is_empty() {
            run.arg(".")
        } else {
            run
        }
    };
    run.args(paths).run().map_err(|e| e.plain(None))?;
    Ok(())
}

/// Stages repository paths, or everything when none are named.
pub fn git_stage(root: &Path, paths: &[String]) -> Result<(), String> {
    edit_index(root, paths, true)
}

pub fn git_unstage(root: &Path, paths: &[String]) -> Result<(), String> {
    edit_index(root, paths, false)
}

/// What a commit takes in. The person picked one, so a changed staging area is an error rather
/// than a reason to take in something else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CommitSelection {
    /// Only what is staged.
    Staged,
    /// Every change, when nothing is staged.
    All,
}

/// Who Misty's commits are by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitAuthor {
    pub name: String,
    pub email: String,
}

// Kept in the repository's own settings, so every worktree of it and every part of Misty reads the
// same choice, and Git in Terminal goes on with the person's usual name.
const AUTHOR_NAME: &str = "misty.authorName";
const AUTHOR_EMAIL: &str = "misty.authorEmail";

impl CommitAuthor {
    fn checked(&self) -> Result<Self, String> {
        let fine = |text: &str| {
            !text.is_empty()
                && text.chars().count() <= 120
                && !text.contains(['<', '>'])
                && !text.chars().any(char::is_control)
        };
        let (name, email) = (self.name.trim(), self.email.trim());
        if !fine(name) {
            return Err("Enter a name for the commits, without < or >.".into());
        }
        if !fine(email) || !email.contains('@') || email.contains(char::is_whitespace) {
            return Err("Enter an email address for the commits.".into());
        }
        Ok(Self {
            name: name.into(),
            email: email.into(),
        })
    }
}

fn author_in(repo: &Repo) -> Option<CommitAuthor> {
    let setting = |name: &str| repo.ask(["config", "--local", "--get", name]);
    CommitAuthor {
        name: setting(AUTHOR_NAME)?,
        email: setting(AUTHOR_EMAIL)?,
    }
    .checked()
    .ok()
}

/// The author the person chose for Misty's commits in this repository, and the one Git has.
pub fn git_commit_author(
    root: &Path,
) -> Result<(Option<CommitAuthor>, Option<CommitAuthor>), String> {
    let repo = Repo::read(root)?;
    let own = repo
        .ask(["config", "--get", "user.name"])
        .zip(repo.ask(["config", "--get", "user.email"]))
        .map(|(name, email)| CommitAuthor { name, email });
    Ok((author_in(&repo), own))
}

/// Chooses who Misty's commits are by. `None` goes back to the name Git has.
pub fn git_set_commit_author(root: &Path, author: Option<&CommitAuthor>) -> Result<(), String> {
    let author = author.map(CommitAuthor::checked).transpose()?;
    let repo = Repo::write(root)?;
    let values = [
        (AUTHOR_NAME, author.as_ref().map(|author| &author.name)),
        (AUTHOR_EMAIL, author.as_ref().map(|author| &author.email)),
    ];
    for (setting, value) in values {
        let run = repo.run().args(["config", "--local"]);
        let done = match value {
            Some(value) => run.args(["--replace-all", setting, value]).run(),
            None => run.args(["--unset-all", setting]).run(),
        };
        if let Err(error) = done {
            // Taking away a setting that isn't there is what was wanted.
            if value.is_some() || !error.exited_with(5) {
                return Err(error.plain(None));
            }
        }
    }
    Ok(())
}

/// Commits, with the person's own hooks and signing.
pub fn git_commit(
    root: &Path,
    message: &str,
    selection: Option<CommitSelection>,
    signed: bool,
) -> Result<String, String> {
    commit_in(&Repo::write_files(root)?, message, selection, signed)
}

/// Commits, then pushes without letting another action in between. A push that fails leaves the
/// commit in place, so its reason comes back beside what the commit said.
pub fn git_commit_and_push(
    root: &Path,
    message: &str,
    selection: Option<CommitSelection>,
    signed: bool,
) -> Result<(String, Result<(), String>), String> {
    let repo = Repo::write_files(root)?;
    let said = commit_in(&repo, message, selection, signed)?;
    let pushed = crate::project::git_client::push_in(&repo, false);
    Ok((said, pushed))
}

pub(crate) fn commit_in(
    repo: &Repo,
    message: &str,
    selection: Option<CommitSelection>,
    signed: bool,
) -> Result<String, String> {
    let message = message.trim();
    if message.is_empty() {
        return Err("Write a commit message first.".into());
    }
    let staged = !repo
        .run()
        .args(["diff", "--cached", "--name-only", "-z"])
        .run()
        .map_err(|e| e.plain(None))?
        .stdout
        .is_empty();
    match (selection, staged) {
        (Some(CommitSelection::Staged), false) | (Some(CommitSelection::All), true) => {
            return Err("The staging area changed. Refresh changes before committing.".into());
        }
        (None | Some(CommitSelection::All), false) => {
            repo.run()
                .timeout(LONG)
                .args(["add", "-A"])
                .run()
                .map_err(|e| e.plain(None))?;
        }
        (None | Some(CommitSelection::Staged), true) => {}
    }
    let mut run = repo.run().with_hooks().arg("commit");
    if signed {
        run = run.arg("-S");
    }
    if let Some(CommitAuthor { name, email }) = author_in(repo) {
        run = run.arg(format!("--author={name} <{email}>"));
    }
    // A failing hook says why in its own words, so pass them on.
    run.args(["-m", message])
        .run()
        .map(|out| out.raw())
        .map_err(|e| e.detail())
}

/// Brings in the upstream's commits when the branch has none of its own to combine with them.
pub fn git_pull(root: &Path) -> Result<String, String> {
    let repo = Repo::write_files(root)?;
    repo.run()
        .person_remote()
        .with_hooks()
        .args(["pull", "--ff-only"])
        .run()
        .map(|out| out.raw())
        .map_err(|e| {
            let said = e.stderr().to_ascii_lowercase();
            if said.contains("not possible to fast-forward") || said.contains("diverging branches")
            {
                "This branch and its remote both have new commits. Merge or rebase to combine them."
                    .into()
            } else {
                e.plain(None)
            }
        })
}

/// Throws away the unstaged changes in one repository file, or deletes one untracked file.
pub fn git_discard(root: &Path, path: &str, untracked: bool) -> Result<String, String> {
    check_git_rel_path(path)?;
    let repo = Repo::write_files(root)?;
    let literal = || repo.run().arg("--literal-pathspecs");
    let run = if untracked {
        let listed = literal()
            .args([
                "ls-files",
                "--others",
                "--exclude-standard",
                "-z",
                "--",
                path,
            ])
            .run()
            .map_err(|e| e.plain(None))?
            .raw();
        if listed != format!("{path}\0") {
            return Err(
                "That path is no longer a single untracked file. Refresh the changes.".into(),
            );
        }
        // Let Git check the index and ignore rules again as it removes the file.
        literal().args(["clean", "-f", "--", path])
    } else {
        literal().with_hooks().args(["checkout", "--", path])
    };
    run.run().map(|out| out.raw()).map_err(|e| e.plain(None))
}

/// Standard diff output, whatever the repository's own diff settings say.
pub(crate) const DIFF_FLAGS: [&str; 6] = [
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
    "--src-prefix=a/",
    "--dst-prefix=b/",
    "--unified=3",
];

pub fn git_commit_diff(
    root: &Path,
    sha: &str,
    parent_number: Option<u32>,
) -> Result<String, String> {
    let repo = Repo::read(root)?;
    let clean = check_git_revision(sha)?;
    let run = match parent_number {
        Some(0) => return Err("Choose a parent of the selected commit.".into()),
        // A two-way patch also shows merges that combined output would leave empty.
        Some(number) => repo
            .run()
            .arg("diff")
            .args(DIFF_FLAGS)
            .args([format!("{clean}^{number}"), clean]),
        None => repo
            .run()
            .arg("show")
            .args(DIFF_FLAGS)
            .args(["--format=", "--patch", &clean]),
    };
    run.arg("--")
        .run()
        .map(|out| out.raw())
        .map_err(|e| e.plain(None))
}

/// The tree to compare with: the last commit, or an empty one before the first commit.
pub(crate) fn base_tree(repo: &Repo) -> Result<String, String> {
    if repo.head().is_some() {
        return Ok("HEAD".into());
    }
    repo.run()
        .args(["hash-object", "-t", "tree", "--stdin"])
        .input(Vec::new())
        .run()
        .map(|out| out.text())
        .map_err(|e| e.plain(None))
}

pub fn git_switch_branch(root: &Path, name: &str, create: bool) -> Result<(), String> {
    let repo = Repo::write_files(root)?;
    let branch = check_git_ref_arg(name, "branch name")?;
    let mut run = repo.run().with_hooks().args([
        "switch",
        "--no-guess",
        "--no-overwrite-ignore",
        "--no-recurse-submodules",
    ]);
    if create {
        run = run.arg("-c");
    }
    run.arg(&branch).run().map_err(|e| e.plain(None))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::git::Git;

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
        let all_commits = git_commits(
            dir.path(),
            &CommitQuery {
                limit: 50,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(all_commits.len(), 1);
        let branches = git_branches(dir.path()).unwrap();
        assert_eq!(branches.current.as_deref(), Some("main"));
        assert_eq!(branches.branches.len(), 2);
    }
}

#[cfg(test)]
#[path = "git_ops_tests.rs"]
mod more_tests;
