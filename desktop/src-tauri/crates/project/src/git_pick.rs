//! Cherry-pick and revert, and continuing or stopping whatever Git is in the middle of.

use std::path::Path;

use crate::git::{Failure, Repo};
use crate::git_client::GitMutationResult;
use crate::git_recovery::{self as recovery, record};
use crate::git_snapshot::name_files;
use crate::path::check_git_revision;

/// Which parent a merge commit is compared with, or nothing for an ordinary commit.
pub(crate) fn mainline(repo: &Repo, sha: &str) -> Option<&'static str> {
    repo.oid(&format!("{sha}^2")).map(|_| "1")
}

fn pick(root: &Path, sha: &str, command: &'static str) -> Result<GitMutationResult, String> {
    let rev = check_git_revision(sha)?;
    let repo = Repo::write_files(root)?;
    repo.ensure_idle()?;
    let title = repo
        .ask(["log", "-1", "--format=%h %s", &rev])
        .ok_or("That commit isn't here any more. Refresh history.")?;
    let verb = if command == "revert" {
        "Revert"
    } else {
        "Cherry-pick"
    };
    record(&repo, &format!("{verb} {title}"), None, || {
        let mut run = repo
            .run()
            .with_hooks()
            .env("GIT_EDITOR", "true")
            .args([command, "--no-edit"]);
        if let Some(parent) = mainline(&repo, &rev) {
            run = run.args(["-m", parent]);
        }
        let ran = run.arg(&rev).run().map(|_| ());
        settle_pick(&repo, command, ran)
    })
}

/// Turns how a cherry-pick or revert ended into an outcome.
fn settle_pick(
    repo: &Repo,
    command: &str,
    ran: Result<(), Failure>,
) -> Result<GitMutationResult, String> {
    let outcome = |text: &str| GitMutationResult {
        sha: repo.head(),
        outcome: Some(text.into()),
        ..Default::default()
    };
    let Err(error) = ran else {
        return Ok(outcome(if command == "revert" {
            "Reverted the commit."
        } else {
            "Added the commit to this branch."
        }));
    };
    let conflicts = repo.conflicts();
    if !conflicts.is_empty() {
        return Ok(GitMutationResult {
            conflicted_files: conflicts,
            paused: true,
            ..outcome("conflicts")
        });
    }
    let said = format!("{}\n{}", error.stdout(), error.stderr());
    let nothing = [
        "nothing to commit",
        "nothing added to commit",
        "previous cherry-pick is now empty",
    ]
    .iter()
    .any(|sign| said.contains(sign));
    let staged = repo
        .run()
        .args(["diff", "--cached", "--quiet"])
        .run()
        .is_err();
    if nothing && !staged {
        if repo.unfinished() == Some(command) {
            repo.run()
                .args([command, "--skip"])
                .run()
                .map_err(|e| e.plain(None))?;
        }
        return Ok(outcome(
            "Those changes are already here, so nothing was committed.",
        ));
    }
    if repo.unfinished() == Some(command) {
        // Something other than a conflict stopped it, such as a hook. Leave nothing half done.
        let _ = repo.run().args([command, "--abort"]).run();
    }
    Err(error.detail())
}

pub fn git_cherry_pick(root: &Path, sha: &str) -> Result<GitMutationResult, String> {
    pick(root, sha, "cherry-pick")
}

pub fn git_revert(root: &Path, sha: &str) -> Result<GitMutationResult, String> {
    pick(root, sha, "revert")
}

/// Finishes a merge, rebase, cherry-pick or revert once its conflicts are resolved and staged.
pub fn git_continue(root: &Path) -> Result<GitMutationResult, String> {
    let repo = Repo::write_files(root)?;
    let what = repo.unfinished().ok_or("There is nothing to continue.")?;
    if what == "rebase" {
        drop(repo);
        return crate::git_rebase::git_rebase_continue(root);
    }
    let conflicts = repo.conflicts();
    if !conflicts.is_empty() {
        return Err(format!(
            "Resolve and stage {} first.",
            name_files(conflicts.iter().map(String::as_str))
        ));
    }
    let open = recovery::waiting(&repo);
    let ran = repo
        .run()
        .with_hooks()
        .env("GIT_EDITOR", "true")
        .args([what, "--continue"])
        .run()
        .map(|_| ());
    let mut result = if what == "merge" {
        ran.map_err(|e| e.detail())?;
        GitMutationResult {
            sha: repo.head(),
            outcome: Some("The merge is done.".into()),
            ..Default::default()
        }
    } else if let Err(error) = ran {
        let staged = repo
            .run()
            .args(["diff", "--cached", "--quiet"])
            .run()
            .is_err();
        if staged {
            // A hook refused. The resolved files stay as they are.
            return Err(error.detail());
        }
        settle_pick(&repo, what, Err(error))?
    } else {
        settle_pick(&repo, what, Ok(()))?
    };
    result.recovery_point = recovery::settle(&repo).or(open);
    Ok(result)
}

/// Stops whatever is in progress and goes back to where it started.
pub fn git_stop(root: &Path, only: Option<&str>) -> Result<GitMutationResult, String> {
    let repo = Repo::write_files(root)?;
    match repo.unfinished() {
        Some(what) if only.is_none_or(|only| only == what) => recovery::stop(&repo, what),
        _ => Err(format!(
            "There is no {} in progress.",
            only.unwrap_or("Git action")
        )),
    }
}

#[cfg(test)]
#[path = "git_pick_tests.rs"]
mod tests;
