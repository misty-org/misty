//! Cherry-pick and revert, and continuing or stopping one that waits for the person.

use std::path::Path;

use crate::project::git::{name_files, Failure, Repo, LONG};
use crate::project::path::check_git_revision;

/// Which parent a merge commit is compared with, or nothing for an ordinary commit.
fn mainline(repo: &Repo, sha: &str) -> Option<&'static str> {
    repo.oid(&format!("{sha}^2")).map(|_| "1")
}

fn pick(root: &Path, sha: &str, command: &'static str) -> Result<(), String> {
    let rev = check_git_revision(sha)?;
    let repo = Repo::write_files(root)?;
    repo.ensure_idle()?;
    repo.oid(&format!("{rev}^{{commit}}"))
        .ok_or("That commit isn't here any more. Refresh history.")?;
    let mut run = repo
        .run()
        .with_hooks()
        .env("GIT_EDITOR", "true")
        .args([command, "--no-edit"]);
    if let Some(parent) = mainline(&repo, &rev) {
        run = run.args(["-m", parent]);
    }
    let ran = run.arg(&rev).run().map(|_| ());
    settle(&repo, command, ran)
}

/// Accepts a stop at a conflict, which waits for the person, and changes that are already here.
fn settle(repo: &Repo, command: &str, ran: Result<(), Failure>) -> Result<(), String> {
    let Err(error) = ran else {
        return Ok(());
    };
    if !repo.conflicts().is_empty() {
        return Ok(());
    }
    let said = format!("{}\n{}", error.stdout(), error.stderr());
    let nothing = [
        "nothing to commit",
        "nothing added to commit",
        "previous cherry-pick is now empty",
    ]
    .iter()
    .any(|sign| said.contains(sign));
    if nothing && !has_staged(repo) {
        if repo.unfinished() == Some(command) {
            repo.run()
                .args([command, "--skip"])
                .run()
                .map_err(|e| e.plain(None))?;
        }
        return Ok(());
    }
    if repo.unfinished() == Some(command) {
        // Something other than a conflict stopped it, such as a hook. Leave nothing half done.
        let _ = repo.run().args([command, "--abort"]).run();
    }
    Err(error.detail())
}

fn has_staged(repo: &Repo) -> bool {
    repo.run()
        .args(["diff", "--cached", "--quiet"])
        .run()
        .is_err()
}

pub(crate) fn git_cherry_pick(root: &Path, sha: &str) -> Result<(), String> {
    pick(root, sha, "cherry-pick")
}

pub(crate) fn git_revert(root: &Path, sha: &str) -> Result<(), String> {
    pick(root, sha, "revert")
}

/// The cherry-pick or revert that waits for the person.
fn waiting(repo: &Repo) -> Option<&'static str> {
    repo.unfinished()
        .filter(|what| matches!(*what, "cherry-pick" | "revert"))
}

/// Finishes a cherry-pick or revert once its conflicts are resolved and staged.
pub(crate) fn git_continue(root: &Path) -> Result<(), String> {
    let repo = Repo::write_files(root)?;
    let what = waiting(&repo).ok_or("There is nothing to continue.")?;
    let conflicts = repo.conflicts();
    if !conflicts.is_empty() {
        return Err(format!(
            "Resolve and stage {} first.",
            name_files(conflicts.iter().map(String::as_str))
        ));
    }
    let ran = repo
        .run()
        .with_hooks()
        .env("GIT_EDITOR", "true")
        .args([what, "--continue"])
        .run()
        .map(|_| ());
    match ran {
        // A hook refused. The resolved files stay as they are.
        Err(error) if has_staged(&repo) => Err(error.detail()),
        ran => settle(&repo, what, ran),
    }
}

/// Stops a cherry-pick or revert and goes back to where it started.
pub(crate) fn git_stop(root: &Path, command: &str) -> Result<(), String> {
    let repo = Repo::write_files(root)?;
    if waiting(&repo) != Some(command) {
        return Err(format!("There is no {command} in progress."));
    }
    repo.run()
        .timeout(LONG)
        .args([command, "--abort"])
        .run()
        .map(|_| ())
        .map_err(|e| e.plain(None))
}

#[cfg(test)]
#[path = "git_pick_tests.rs"]
mod tests;
