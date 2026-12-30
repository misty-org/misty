//! What Misty does to a chat's own branch for its pull request: catch up with it, keep and push a fix, and rebase. A push
//! here only ever adds commits, except for a rebase the person asks for, which replaces exactly the commit they saw.

use std::path::Path;

use serde::Serialize;

use super::test_changes;
use super::watch::Repository;
use crate::project::disk;
use crate::project::git::{name_files, Repo, LONG};
use crate::project::git_address::{checked_branch, checked_commit};
use crate::project::git_ops::{commit_in, CommitSelection};

/// The branches and commits of the pull request as they were read.
#[derive(Clone, Debug)]
pub struct Work {
    /// `github.com/owner/name`, which the checkout's own `origin` has to be.
    pub repository: String,
    pub head: String,
    pub base: String,
    pub default_branch: String,
    /// The pull request's newest commit when it was read.
    pub seen: String,
}

impl Work {
    fn check(&self) -> Result<(), String> {
        checked_branch(&self.head)?;
        checked_branch(&self.base)?;
        checked_commit(&self.seen)?;
        if self.default_branch.is_empty() {
            return Err("This repository's main branch couldn't be read.".into());
        }
        if self.head == self.default_branch || self.head == self.base || is_main(&self.head) {
            return Err(format!("Misty never pushes to {} by itself.", self.head));
        }
        Ok(())
    }

    fn remote_head(&self) -> String {
        format!("refs/remotes/origin/{}", self.head)
    }

    fn remote_base(&self) -> String {
        format!("refs/remotes/origin/{}", self.base)
    }
}

/// Names people use for a main branch, for a repository whose settings say something else.
fn is_main(branch: &str) -> bool {
    matches!(branch, "main" | "master" | "trunk")
}

/// Refuses when `origin` doesn't push to the repository the pull request is in. An agent works in this folder and could
/// have changed it.
fn check_origin(repo: &Repo, repository: &str) -> Result<(), String> {
    let pushes = repo
        .run()
        .args(["remote", "get-url", "--push", "--all", "origin"])
        .run()
        .map_err(|error| error.plain(None))?
        .lines();
    let same = |url: &String| {
        crate::project::git_address::remote_key(url)
            .and_then(|key| Repository::from_key(&key).ok())
            .is_some_and(|found| found.same_as(repository))
    };
    if pushes.len() == 1 && pushes.iter().all(same) {
        Ok(())
    } else {
        Err("This folder's origin doesn't push to the repository of the pull request.".into())
    }
}

fn on_its_branch(repo: &Repo, head: &str) -> Result<(), String> {
    match repo.branch() {
        Some(branch) if branch == head => Ok(()),
        Some(branch) => Err(format!(
            "This chat works on {branch}, and the pull request comes from {head}."
        )),
        None => Err(format!(
            "This chat isn't on the pull request's branch, {head}."
        )),
    }
}

fn is_clean(repo: &Repo) -> Result<bool, String> {
    repo.run()
        .args(["status", "--porcelain", "-z"])
        .run()
        .map(|out| out.stdout.is_empty())
        .map_err(|error| error.plain(None))
}

fn contains(repo: &Repo, newer: &str, older: &str) -> bool {
    repo.run()
        .args(["merge-base", "--is-ancestor", older, newer])
        .ok()
}

fn fetch(repo: &Repo, branches: &[&str]) -> Result<(), String> {
    let refs = branches
        .iter()
        .map(|branch| format!("+refs/heads/{branch}:refs/remotes/origin/{branch}"));
    repo.run()
        .person_remote()
        .args(["fetch", "--no-tags", "--no-recurse-submodules", "origin"])
        .args(refs)
        .run()
        .map(|_| ())
        .map_err(|error| error.plain(Some("origin")))
}

/// Makes the chat's folder the same as the pull request before a fix, or says what is in the way.
pub fn catch_up(folder: &Path, work: &Work) -> Result<(), String> {
    work.check()?;
    let repo = Repo::write_files(folder)?;
    check_origin(&repo, &work.repository)?;
    on_its_branch(&repo, &work.head)?;
    repo.ensure_idle()?;
    if !is_clean(&repo)? {
        return Err("Commit or undo the changes in this chat's folder first.".into());
    }
    fetch(&repo, &[&work.head, &work.base])?;
    if repo.oid(&work.remote_head()).as_deref() != Some(work.seen.as_str()) {
        return Err("The pull request has a newer commit. Misty reads it again first.".into());
    }
    let here = repo.head().ok_or("This branch has no commit yet.")?;
    if here == work.seen {
        Ok(())
    } else if contains(&repo, &work.seen, &here) {
        repo.run()
            .timeout(LONG)
            .args(["merge", "--ff-only", "--no-edit", &work.seen])
            .run()
            .map(|_| ())
            .map_err(|error| error.plain(None))
    } else if contains(&repo, &here, &work.seen) {
        Err("This chat has commits that aren't on the pull request yet. Push them first.".into())
    } else {
        Err("This chat's branch and the pull request both have new commits. Bring them together first.".into())
    }
}

#[derive(Debug)]
pub enum Kept {
    /// The new newest commit, and the files the pass changed.
    Pushed { head: String, files: Vec<String> },
    /// The agent changed nothing.
    Nothing,
    /// The change stays in the chat's folder, and a person has to look at it.
    Held(String),
}

/// Commits what a pass left, checks that it weakened no test, and pushes it as an addition to the commit that was seen.
pub fn keep_fix(folder: &Path, work: &Work, message: &str) -> Result<Kept, String> {
    work.check()?;
    let repo = Repo::write_files(folder)?;
    check_origin(&repo, &work.repository)?;
    if let Err(why) = on_its_branch(&repo, &work.head) {
        return Ok(Kept::Held(why));
    }
    let merging = match repo.unfinished() {
        None => false,
        Some("merge") => true,
        Some(what) => return Ok(Kept::Held(format!("The agent left a {what} unfinished."))),
    };
    let open: Vec<String> = repo
        .conflicts()
        .into_iter()
        .filter(|path| has_markers(&repo, path))
        .collect();
    if !open.is_empty() {
        let files = name_files(open.iter().map(String::as_str));
        return Ok(Kept::Held(format!("There are still conflicts in {files}.")));
    }
    // Some agents may not write to the repository itself. What they changed is committed for them: the folder was clean
    // when the pass began.
    if merging || !is_clean(&repo)? {
        let staged = repo
            .run()
            .timeout(LONG)
            .args(["add", "-A"])
            .run()
            .map_err(|error| error.plain(None));
        let nothing = || repo.run().args(["diff", "--cached", "--quiet"]).ok();
        if let Err(why) = staged.and_then(|_| {
            if merging && nothing() {
                // A merge whose result is the same as before still has to be written down.
                return repo
                    .run()
                    .with_hooks()
                    .args(["commit", "--no-edit"])
                    .run()
                    .map(|out| out.raw())
                    .map_err(|error| error.detail());
            }
            commit_in(&repo, message, Some(CommitSelection::Staged), false)
        }) {
            return Ok(Kept::Held(format!("The fix couldn't be committed: {why}")));
        }
    }
    let head = repo.head().ok_or("This branch has no commit yet.")?;
    if head == work.seen {
        return Ok(Kept::Nothing);
    }
    if !contains(&repo, &head, &work.seen) {
        return Ok(Kept::Held(
            "The agent changed commits that are already on the pull request.".into(),
        ));
    }
    let weaker = test_changes::weakened(&repo, &work.seen, &head, &work.remote_base())?;
    if let Some(first) = weaker.first() {
        let more = match weaker.len() {
            1 => String::new(),
            count => format!(" There are {} more like it.", count - 1),
        };
        return Ok(Kept::Held(format!(
            "{first}{more} Look at it, and push it yourself when it is right."
        )));
    }
    let files = repo
        .run()
        .args([
            "diff",
            "--name-only",
            "-z",
            "--no-ext-diff",
            &work.seen,
            &head,
            "--",
        ])
        .run()
        .map(|out| crate::project::git::nul_list(&out.raw()))
        .map_err(|error| error.plain(None))?;
    let now = repo
        .run()
        .person_remote()
        .args(["ls-remote", "origin", &format!("refs/heads/{}", work.head)])
        .run()
        .map_err(|error| error.plain(Some("origin")))?
        .text();
    if now.split_whitespace().next() != Some(work.seen.as_str()) {
        return Ok(Kept::Held(
            "Someone else pushed to the pull request in the meantime. Bring the two together first.".into(),
        ));
    }
    // No plus sign and no force: the remote refuses anything that doesn't add to what it has.
    repo.run()
        .person_remote()
        .with_hooks()
        .args([
            "push",
            "--no-follow-tags",
            "origin",
            &format!("{head}:refs/heads/{}", work.head),
        ])
        .run()
        .map_err(|error| error.push_error("origin"))?;
    Ok(Kept::Pushed { head, files })
}

fn has_markers(repo: &Repo, path: &str) -> bool {
    match disk::read(repo.top.join(path)) {
        Ok(bytes) => String::from_utf8_lossy(&bytes)
            .lines()
            .any(|line| line.starts_with("<<<<<<< ") || line.starts_with(">>>>>>> ")),
        // One side deleted it, and it is gone here too. That is an answer.
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Rebased {
    pub moved: bool,
    pub said: String,
}

/// Puts the chat's commits on top of the newest base branch and publishes that, when the remote still has the commit
/// the person saw. On a conflict, or when the remote moved, everything goes back to how it was.
pub fn rebase(folder: &Path, work: &Work) -> Result<Rebased, String> {
    work.check()?;
    let repo = Repo::write_files(folder)?;
    check_origin(&repo, &work.repository)?;
    on_its_branch(&repo, &work.head)?;
    repo.ensure_idle()?;
    if !is_clean(&repo)? {
        return Err("Commit or undo the changes in this chat's folder first.".into());
    }
    fetch(&repo, &[&work.head, &work.base])?;
    let before = repo.head().ok_or("This branch has no commit yet.")?;
    let moved = "Someone else pushed to this branch since you last looked. Nothing was changed.";
    if repo.oid(&work.remote_head()).as_deref() != Some(work.seen.as_str())
        || !contains(&repo, &before, &work.seen)
    {
        return Err(moved.into());
    }
    if contains(&repo, &before, &work.remote_base()) {
        return Ok(Rebased {
            moved: false,
            said: format!("This branch already has everything from {}.", work.base),
        });
    }
    let done = repo
        .run()
        .with_hooks()
        .env("GIT_EDITOR", "true")
        .env("GIT_SEQUENCE_EDITOR", "true")
        .args([
            "rebase",
            "--no-autostash",
            "--no-update-refs",
            &work.remote_base(),
        ])
        .run();
    if let Err(error) = done {
        let conflicts = repo.conflicts();
        let stopped = repo.unfinished().is_none()
            || repo.run().timeout(LONG).args(["rebase", "--abort"]).ok();
        if !stopped {
            return Err("The rebase stopped halfway. Finish or stop it in Terminal.".into());
        }
        return Err(if conflicts.is_empty() {
            error.plain(None)
        } else {
            format!(
                "{} changed in both branches. Nothing was changed. Ask this chat to merge {} instead.",
                name_files(conflicts.iter().map(String::as_str)),
                work.base
            )
        });
    }
    let after = repo.head().ok_or("This branch has no commit yet.")?;
    let pushed = repo
        .run()
        .person_remote()
        .with_hooks()
        .args([
            "push",
            "--no-follow-tags",
            &format!("--force-with-lease=refs/heads/{}:{}", work.head, work.seen),
            "origin",
            &format!("{after}:refs/heads/{}", work.head),
        ])
        .run();
    if let Err(error) = pushed {
        let back = repo
            .run()
            .timeout(LONG)
            .args(["reset", "--keep", &before])
            .ok();
        let why = error.push_error("origin");
        return Err(if back {
            format!("{why} Nothing was changed.")
        } else {
            format!("{why} The rebased commits are only in this chat's folder.")
        });
    }
    Ok(Rebased {
        moved: true,
        said: format!("Rebased on {} and pushed.", work.base),
    })
}

/// Gets a branch of `origin` and makes the local one the same, so that a worktree can open it. A local branch with
/// commits of its own is left as it is, and the chat starts from there.
pub fn bring_branch(folder: &Path, branch: &str) -> Result<(), String> {
    let branch = checked_branch(branch)?;
    let repo = Repo::write(folder)?;
    let local = format!("refs/heads/{branch}");
    let remote = format!("refs/remotes/origin/{branch}");
    if let Some(open) = repo.ask(["for-each-ref", "--format=%(worktreepath)", &local]) {
        return Err(format!("{branch} is already open in {open}."));
    }
    let fetched = fetch(&repo, &[branch]);
    let theirs = repo.oid(&remote);
    match (repo.oid(&local), theirs) {
        // Only on this computer, which is fine to start from.
        (Some(_), None) => Ok(()),
        (None, None) => Err(fetched
            .err()
            .unwrap_or_else(|| format!("There is no branch called {branch}."))),
        (mine, Some(theirs)) => {
            fetched?;
            let behind = mine
                .as_deref()
                .is_none_or(|mine| contains(&repo, &theirs, mine));
            if behind {
                let old = mine.unwrap_or_else(|| "0".repeat(theirs.len()));
                repo.run()
                    .args([
                        "update-ref",
                        "-m",
                        "misty: catch up with origin",
                        &local,
                        &theirs,
                        &old,
                    ])
                    .run()
                    .map_err(|error| error.plain(None))?;
            }
            repo.run()
                .args([
                    "branch",
                    &format!("--set-upstream-to=origin/{branch}"),
                    branch,
                ])
                .run()
                .map(|_| ())
                .map_err(|error| error.plain(None))
        }
    }
}

/// The branch a folder is on, for finding its pull request.
pub fn branch_of(folder: &Path) -> Result<Option<String>, String> {
    Ok(Repo::read(folder)?.branch())
}

/// Names a repository on this computer, the same for all of its worktrees.
pub fn shared_folder(folder: &Path) -> Result<String, String> {
    let repo = Repo::read(folder)?;
    let common = repo
        .ask(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .ok_or("That folder isn't a Git repository.")?;
    disk::canonicalize(&common)
        .map(|path| path.to_string_lossy().into_owned())
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_branches_are_never_pushed_to() {
        let work = |head: &str, base: &str| Work {
            repository: "github.com/a/b".into(),
            head: head.into(),
            base: base.into(),
            default_branch: "develop".into(),
            seen: "ab".repeat(20),
        };
        assert!(work("fix/one", "develop").check().is_ok());
        for (head, base) in [
            ("develop", "next"),
            ("main", "develop"),
            ("next", "next"),
            ("-x", "develop"),
        ] {
            assert!(work(head, base).check().is_err(), "{head} into {base}");
        }
    }
}
