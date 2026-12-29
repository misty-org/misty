//! Actions on one commit from the history, tied to the branch and operation the person saw.

use std::path::Path;

use git2::{Oid, Repository, RepositoryState};
use serde::{Deserialize, Serialize};

use crate::project::files::SAVES;
use crate::project::git::CheckoutGuard;
use crate::project::git_client::git_branch_create;
use crate::project::{git_dirs, git_pick};

mod identity;
#[cfg(test)]
mod tests;

pub const INVALID: &str = "Choose the root of a linked Git checkout.";
const STALE: &str = "The branch or operation changed. Refresh history and review it again.";
const BUSY: &str = "Finish the current Git operation first.";
pub const DIRTY: &str =
    "Save editor drafts and commit or stash local changes before applying a commit.";
const MANUAL: &str = "Finish this operation in Terminal to preserve your local changes.";

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Operation {
    CherryPick,
    Revert,
}

impl Operation {
    fn command(self) -> &'static str {
        match self {
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
        }
    }
    fn marker(self) -> &'static str {
        match self {
            Self::CherryPick => "CHERRY_PICK_HEAD",
            Self::Revert => "REVERT_HEAD",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Paused {
    operation: Operation,
    sha: String,
    revision: String,
    can_continue: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommitState {
    checkout_id: String,
    head: String,
    branch: Option<String>,
    paused: Option<Paused>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum Change {
    Branch { sha: String, name: String },
    CherryPick { sha: String },
    Revert { sha: String },
    Continue {},
    Abort {},
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Applied,
    BranchCreated,
    Conflict,
    Empty,
    Aborted,
}

fn open_scoped(
    root: &Path,
    allowed: &impl Fn(&Path) -> Result<(), String>,
) -> Result<Repository, String> {
    allowed(root)?;
    let (admin, common) =
        git_dirs::directories(root, &|path| allowed(path).is_ok())?.ok_or(INVALID)?;
    let repo = Repository::open_ext(
        root,
        git2::RepositoryOpenFlags::NO_SEARCH,
        std::iter::empty::<&Path>(),
    )
    .map_err(|_| INVALID)?;
    if repo
        .workdir()
        .and_then(|p| p.canonicalize().ok())
        .as_deref()
        != Some(root)
        || repo.path().canonicalize().ok() != Some(admin.clone())
        || repo.commondir().canonicalize().ok().as_ref() != Some(&common)
        || repo.is_worktree() != (admin != common)
    {
        return Err(INVALID.into());
    }
    Ok(repo)
}

fn state(repo: &Repository) -> Result<CommitState, String> {
    let head = repo
        .head()
        .map_err(|_| "Create the first commit before using history actions.")?;
    let branch = if head.is_branch() {
        Some(head.shorthand().ok_or(INVALID)?.to_owned())
    } else {
        None
    };
    let operation = match repo.state() {
        RepositoryState::Clean => None,
        RepositoryState::CherryPick => Some(Operation::CherryPick),
        RepositoryState::Revert => Some(Operation::Revert),
        _ => return Err(BUSY.into()),
    };
    if [
        "sequencer",
        "MERGE_HEAD",
        "REBASE_HEAD",
        "rebase-apply",
        "rebase-merge",
    ]
    .iter()
    .any(|file| repo.path().join(file).try_exists().unwrap_or(true))
    {
        return Err(BUSY.into());
    }
    let paused = operation.map(|op| identity::read(repo, op)).transpose()?;
    Ok(CommitState {
        checkout_id: identity::checkout(repo)?,
        head: head.target().ok_or(INVALID)?.to_string(),
        branch,
        paused,
    })
}

/// Where the checkout stands now, which every action has to name again.
pub fn commit_state(
    root: &Path,
    allowed: impl Fn(&Path) -> Result<(), String>,
) -> Result<CommitState, String> {
    let result = state(&open_scoped(root, &allowed)?)?;
    open_scoped(root, &allowed)?;
    Ok(result)
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name != "@"
        && name != "HEAD"
        && !name.contains(['\0', '\u{fffd}'])
        && git2::Reference::is_valid_name(&format!("refs/heads/{name}"))
}

fn commit<'a>(repo: &'a Repository, sha: &str) -> Result<git2::Commit<'a>, String> {
    if sha.len() != 40 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Refresh history to load the full commit hash.".into());
    }
    repo.find_commit(Oid::from_str(sha).map_err(|_| STALE)?)
        .map_err(|_| STALE.into())
}

pub fn execute(
    root: &Path,
    expected: CommitState,
    change: Change,
    allowed: impl Fn(&Path) -> Result<(), String>,
) -> Result<Outcome, String> {
    let guard = CheckoutGuard::acquire(root)?;
    let _save = SAVES.lock().map_err(|_| DIRTY)?;
    let repo = open_scoped(root, &allowed)?;
    let recheck = || -> Result<(), String> {
        let current = open_scoped(root, &allowed)?;
        if identity::checkout(&current)? != expected.checkout_id {
            return Err(STALE.into());
        }
        Ok(())
    };
    let live = state(&repo)?;
    if live != expected {
        return Err(STALE.into());
    }
    if let Change::Branch { sha, name } = &change {
        if live.paused.is_some() {
            return Err(BUSY.into());
        }
        if !valid_name(name) || name.trim() != name || name.len() > 240 {
            return Err("Choose a valid branch name.".into());
        }
        commit(&repo, sha)?;
        recheck()?;
        if state(&repo)? != live {
            return Err(STALE.into());
        }
        guard
            .share(|| git_branch_create(root, name, Some(sha), false))
            .map_err(|_| "Choose an unused local branch name.")?;
        return Ok(Outcome::BranchCreated);
    }
    let (operation, sha) = match &change {
        Change::Continue {} | Change::Abort {} => {
            let paused = live.paused.as_ref().ok_or(STALE)?;
            let abort = matches!(change, Change::Abort {});
            if !abort && !paused.can_continue {
                return Err("Resolve and stage each conflict before continuing.".into());
            }
            recheck()?;
            if state(&repo)? != live {
                return Err(STALE.into());
            }
            if abort {
                guard.share(|| git_pick::git_stop(root, paused.operation.command()))?;
                return Ok(Outcome::Aborted);
            }
            (paused.operation, None)
        }
        Change::CherryPick { sha } | Change::Revert { sha } => {
            if live.paused.is_some() {
                return Err(BUSY.into());
            }
            let target = commit(&repo, sha)?;
            if target.parent_count() > 1 {
                return Err("Use Terminal to choose the mainline of a merge commit.".into());
            }
            identity::clean_start(&repo, &target)?;
            let operation = if matches!(change, Change::Revert { .. }) {
                Operation::Revert
            } else {
                Operation::CherryPick
            };
            (operation, Some(sha.as_str()))
        }
        Change::Branch { .. } => unreachable!(),
    };
    recheck()?;
    if state(&repo)? != live {
        return Err(STALE.into());
    }
    let result = guard.share(|| match (sha, operation) {
        (Some(sha), Operation::CherryPick) => git_pick::git_cherry_pick(root, sha),
        (Some(sha), Operation::Revert) => git_pick::git_revert(root, sha),
        (None, _) => git_pick::git_continue(root),
    });
    let after = open_scoped(root, &allowed)?;
    let current = state(&after)?;
    if current.checkout_id != live.checkout_id || current.branch != live.branch {
        return Err(STALE.into());
    }
    if current.head != live.head {
        return Ok(Outcome::Applied);
    }
    if let Some(paused) = &current.paused {
        let expected_sha = sha.or_else(|| live.paused.as_ref().map(|p| p.sha.as_str()));
        if paused.operation != operation || Some(paused.sha.as_str()) != expected_sha {
            return Err(STALE.into());
        }
        if !paused.can_continue {
            return Ok(Outcome::Conflict);
        }
    }
    result?;
    Ok(Outcome::Empty)
}
