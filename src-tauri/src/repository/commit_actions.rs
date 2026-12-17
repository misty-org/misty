// Ported from Orca src/main/git/worktrees/checkout/commit-actions.ts and
// src/main/git/source-control/mutations/operation-run-identity.ts. MIT, see NOTICE.
// Copyright (c) 2026 Lovecast Inc.
use super::{branches::valid_name, clones::require_git, write_guard::CheckoutWrite};
use crate::project::{files::workspace_save, workspace_folder};
use git2::{Oid, Repository, RepositoryState};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tauri::Manager;

mod identity;
#[cfg(test)]
mod tests;

const INVALID: &str = "Choose the root of a linked Git checkout.";
const STALE: &str = "The branch or operation changed. Refresh history and review it again.";
const BUSY: &str = "Finish the current Git operation first.";
const DIRTY: &str =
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

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
pub enum Change {
    Branch { sha: String, name: String },
    CherryPick { sha: String },
    Revert { sha: String },
    Continue {},
    Abort {},
}

#[derive(Debug, Serialize, PartialEq, Eq)]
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
        crate::project::maintenance::directories(root, &|path| allowed(path).is_ok())?
            .ok_or(INVALID)?;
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

fn authorize(
    db: &storage::store::Store,
    label: &str,
    owner: &str,
    path: &Path,
) -> Result<(), String> {
    let connection = db.connect().map_err(|_| INVALID)?;
    if crate::agents::run_control::windows::account_of_window(label).as_deref() != Some(owner)
        || !crate::engines::store::in_linked_project(
            &connection,
            owner,
            crate::project::workspace_spelling(path),
        )?
    {
        return Err(INVALID.into());
    }
    Ok(())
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

fn commit<'a>(repo: &'a Repository, sha: &str) -> Result<git2::Commit<'a>, String> {
    if sha.len() != 40 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Refresh history to load the full commit hash.".into());
    }
    repo.find_commit(Oid::from_str(sha).map_err(|_| STALE)?)
        .map_err(|_| STALE.into())
}

// Git may invoke arbitrary local filter, merge and signing programs. Leave those
// checkouts to a terminal. Do not bypass the person's commit signing preference.
fn ensure_builtin_git(repo: &Repository) -> Result<(), String> {
    let config = repo.config().map_err(|_| INVALID)?;
    let mut entries = config.entries(None).map_err(|_| INVALID)?;
    while let Some(entry) = entries.next() {
        let entry = entry.map_err(|_| INVALID)?;
        let name = entry.name().ok_or(INVALID)?.to_ascii_lowercase();
        if name.starts_with("filter.")
            || (name.starts_with("merge.") && name.ends_with(".driver"))
            || name == "core.attributesfile" && entry.level() == git2::ConfigLevel::Local
        {
            return Err(
                "Use Terminal for a checkout with custom Git filters or merge drivers.".into(),
            );
        }
    }
    match config.get_bool("commit.gpgsign") {
        Ok(false) => {}
        Err(err) if err.code() == git2::ErrorCode::NotFound => {}
        _ => return Err("Use Terminal to create a signed commit.".into()),
    }
    Ok(())
}

fn run(root: &Path, args: &[&str]) -> Result<(), String> {
    invoke(root, args, &mut false)
}

fn invoke(root: &Path, args: &[&str], empty: &mut bool) -> Result<(), String> {
    require_git()?
        .in_dir(root)
        .args([
            "-c",
            "core.editor=true",
            "-c",
            "submodule.recurse=false",
            "-c",
            "rerere.enabled=false",
            "-c",
            "maintenance.auto=false",
            "-c",
            "gc.auto=0",
            "-c",
            "protocol.allow=never",
            "--no-replace-objects",
        ])
        .args(args)
        .inspect_failure(|code, stdout, stderr| {
            // Port Orca's NOTHING_TO_COMMIT check. A failed empty revert can
            // have no REVERT_HEAD. Never convert other Git errors into success.
            let text = String::from_utf8_lossy(stdout);
            *empty = code == Some(1)
                && text.lines().chain(stderr.lines()).any(|line| {
                    [
                        "nothing to commit",
                        "nothing added to commit",
                        "no changes added to commit",
                    ]
                    .iter()
                    .any(|prefix| {
                        line.strip_prefix(prefix).is_some_and(|tail| {
                            tail.is_empty() || tail.starts_with([',', ' ', '.'])
                        })
                    })
                });
        })
        .map(|_| ())
        .map_err(|e| e.plain(None))
}

fn execute(
    root: &Path,
    expected: CommitState,
    change: Change,
    allowed: impl Fn(&Path) -> Result<(), String>,
) -> Result<Outcome, String> {
    let _guard = CheckoutWrite::acquire(root)?;
    let _save = workspace_save::SAVES.lock().map_err(|_| DIRTY)?;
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
        let target = commit(&repo, sha)?;
        recheck()?;
        if state(&repo)? != live {
            return Err(STALE.into());
        }
        repo.branch(name, &target, false)
            .map_err(|_| "Choose an unused local branch name.")?;
        return Ok(Outcome::BranchCreated);
    }
    ensure_builtin_git(&repo)?;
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
                run(root, &[paused.operation.command(), "--abort"])?;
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
    let mut empty = false;
    let result = match sha {
        Some(id) => invoke(root, &[operation.command(), "--no-edit", id], &mut empty),
        None => invoke(root, &[operation.command(), "--continue"], &mut empty),
    };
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
        // Orca's empty-action recovery. Never skip staged work or a different run.
        if identity::statuses(&after)?.is_empty() {
            recheck()?;
            if state(&after)? != current {
                return Err(STALE.into());
            }
            run(root, &[operation.command(), "--skip"])?;
            return Ok(Outcome::Empty);
        }
    } else if empty && identity::statuses(&after)?.is_empty() {
        recheck()?;
        if state(&after)? != current {
            return Err(STALE.into());
        }
        return Ok(Outcome::Empty);
    }
    result?;
    Ok(Outcome::Empty)
}

#[tauri::command]
pub async fn repo_git_commit_state<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    folder: String,
) -> Result<CommitState, String> {
    let root = workspace_folder(&webview, &account, &folder).await?;
    let dir = root.clone();
    let owner = account.clone();
    let label = webview.label().to_owned();
    let db = webview
        .app_handle()
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    let result = tokio::task::spawn_blocking(move || {
        let allowed = |path: &Path| authorize(&db, &label, &owner, path);
        let repo = open_scoped(&dir, &allowed)?;
        let result = state(&repo)?;
        open_scoped(&dir, &allowed)?;
        Ok::<_, String>(result)
    })
    .await
    .map_err(|_| INVALID)??;
    if workspace_folder(&webview, &account, &folder).await? != root {
        return Err(INVALID.into());
    }
    Ok(result)
}

#[tauri::command]
pub async fn repo_git_commit_action<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    folder: String,
    expected: CommitState,
    change: Change,
) -> Result<Outcome, String> {
    let root = workspace_folder(&webview, &account, &folder).await?;
    let owner = account.clone();
    let label = webview.label().to_owned();
    let db = webview
        .app_handle()
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    let dir = root.clone();
    let result = tokio::task::spawn_blocking(move || {
        execute(&dir, expected, change, |path| {
            authorize(&db, &label, &owner, path)?;
            if workspace_save::dirty_count(None) > 0 {
                return Err(DIRTY.into());
            }
            Ok(())
        })
    })
    .await
    .map_err(|_| INVALID)?;
    if workspace_folder(&webview, &account, &folder).await? != root {
        return Err(INVALID.into());
    }
    result
}
