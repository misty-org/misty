//! Worktree manager inspection, safe sweep removal, and trusted settle-script execution.
//! All operations verify window ownership, linked project authorization, Git write locks, and
//! script SHA-256 trust without leaking raw host paths in unexpected errors.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::UNIX_EPOCH;

use git2::{BranchType, Oid, Repository, RepositoryOpenFlags, WorktreeLockStatus};
use misty_core::project::repo_scripts::{
    effective_cleanup_policy, inspect_settle_script, run_worktree_settle_script, RepoCleanupPolicy,
    SettleScriptInfo, SettleScriptOutcome, SETTLE_SCRIPT_TIMEOUT,
};
use tauri::Manager;

use super::{
    files::workspace_save,
    linked_path,
    maintenance::{directories, inspect_with_folders},
    maintenance_cleanup::{run_prune_stale_worktree, CleanupOutcome},
    person_window,
    terminal::workspace_storage::has_tracked_overlap,
    workspace_spelling,
};
use crate::repository::{git::Git, write_guard::CheckoutWrite};

const INVALID: &str = "Could not verify the linked checkout.";

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectedWorktree {
    pub name: String,
    pub path: String,
    pub repo_root: String,
    pub branch: Option<String>,
    pub head: Option<String>,
    pub detached: bool,
    pub locked: bool,
    pub prunable: bool,
    pub exists: bool,
    pub changed: usize,
    pub untracked: usize,
    pub conflicts: usize,
    pub operation: bool,
    pub ahead: Option<usize>,
    pub behind: Option<usize>,
    pub merged_into_default: Option<bool>,
    pub commits_ahead_of_default: Option<usize>,
    pub at_base_commit: bool,
    pub writable: bool,
    pub is_project_root: bool,
    pub has_tracked_terminals: bool,
    pub last_activity_ms: Option<u64>,
    pub settle: SettleScriptInfo,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoWorktreeInspection {
    pub repo_root: String,
    pub default_branch: Option<String>,
    pub cleanup_policy: RepoCleanupPolicy,
    pub worktrees: Vec<InspectedWorktree>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SweepRemoveRequest {
    pub repo_root: String,
    pub worktree_path: String,
    pub worktree_name: Option<String>,
    pub expected_head: Option<String>,
    pub expected_branch: Option<String>,
    #[serde(default)]
    pub prunable: bool,
    #[serde(default)]
    pub pr_merged_head_match: bool,
    #[serde(default)]
    pub allow_unsafe: bool,
    #[serde(default)]
    pub force_dirty: bool,
    #[serde(default)]
    pub skip_settle: bool,
    #[serde(default)]
    pub allow_settle_failure: bool,
}

#[derive(Debug, serde::Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum SweepRemoveOutcome {
    #[serde(rename_all = "camelCase")]
    Done {
        settle_ran: bool,
        settle_output: Option<String>,
        settle_warning: Option<String>,
    },
    Kept {
        reason: String,
    },
    #[serde(rename_all = "camelCase")]
    NeedsTrust {
        file: String,
        sha256: String,
        command: String,
        config_root: String,
    },
    #[serde(rename_all = "camelCase")]
    SettleFailed {
        error: String,
        timed_out: bool,
        exit_code: Option<i32>,
        stdout: String,
        stderr: String,
    },
    Cancelled,
}

fn file_mtime_ms(path: &Path) -> Option<u64> {
    fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as u64)
}

fn resolve_default_branch(repo: &Repository) -> (Option<String>, Option<Oid>) {
    if let Ok(sym) = repo.find_reference("refs/remotes/origin/HEAD") {
        if let Some(target_name) = sym.symbolic_target() {
            if let Ok(resolved) = repo.find_reference(target_name) {
                if let Ok(commit) = resolved.peel_to_commit() {
                    let short = target_name
                        .strip_prefix("refs/remotes/origin/")
                        .unwrap_or(target_name)
                        .to_owned();
                    return (Some(short), Some(commit.id()));
                }
            }
        }
    }
    for (ref_name, label) in [
        ("refs/heads/main", "main"),
        ("refs/heads/master", "master"),
        ("refs/remotes/origin/main", "main"),
        ("refs/remotes/origin/master", "master"),
    ] {
        if let Ok(reference) = repo.find_reference(ref_name) {
            if let Ok(commit) = reference.peel_to_commit() {
                return (Some(label.to_owned()), Some(commit.id()));
            }
        }
    }
    (None, None)
}

fn merged_status(
    repo: &Repository,
    head_oid: Option<Oid>,
    default_oid: Option<Oid>,
) -> (Option<bool>, Option<usize>) {
    let (Some(head), Some(base)) = (head_oid, default_oid) else {
        return (None, None);
    };
    if head == base {
        return (Some(true), Some(0));
    }
    match repo.graph_ahead_behind(head, base) {
        Ok((ahead, _)) => (Some(ahead == 0), Some(ahead)),
        Err(_) => (None, None),
    }
}

fn upstream_behind(wt_repo: &Repository) -> Option<usize> {
    let head = wt_repo.head().ok()?;
    if !head.is_branch() {
        return None;
    }
    let local = wt_repo
        .find_branch(head.shorthand()?, BranchType::Local)
        .ok()?;
    let upstream = local.upstream().ok()?;
    wt_repo
        .graph_ahead_behind(head.target()?, upstream.get().target()?)
        .ok()
        .map(|(_, behind)| behind)
}

fn worktree_last_activity_ms(
    wt_repo: Option<&Repository>,
    wt_admin_dir: &Path,
    wt_path: &Path,
) -> Option<u64> {
    let mut best: Option<u64> = None;
    let mut consider = |candidate: Option<u64>| {
        if let Some(ms) = candidate {
            if ms > 0 {
                best = Some(best.map_or(ms, |cur| cur.max(ms)));
            }
        }
    };
    if let Some(repo) = wt_repo {
        if let Ok(commit) = repo.head().and_then(|h| h.peel_to_commit()) {
            let secs = commit.time().seconds();
            if secs > 0 {
                consider(Some((secs as u64).saturating_mul(1000)));
            }
        }
    }
    consider(file_mtime_ms(&wt_admin_dir.join("logs").join("HEAD")));
    consider(file_mtime_ms(&wt_admin_dir.join("HEAD")));
    consider(file_mtime_ms(wt_path));
    best
}

fn inspect_repo_worktrees(
    repo_root: &Path,
    owner: &str,
    allowed: &impl Fn(&Path) -> bool,
    project_roots: &[PathBuf],
) -> Result<RepoWorktreeInspection, String> {
    if directories(repo_root, allowed)?.is_none() {
        return Err(INVALID.into());
    }
    let repo = Repository::open_ext(
        repo_root,
        RepositoryOpenFlags::NO_SEARCH,
        std::iter::empty::<&Path>(),
    )
    .map_err(|_| INVALID)?;
    let (default_branch, default_oid) = resolve_default_branch(&repo);
    let cleanup_policy = effective_cleanup_policy(repo_root, false, 30);
    let common_dir = repo
        .commondir()
        .canonicalize()
        .unwrap_or_else(|_| repo.commondir().to_path_buf());
    let repo_root_str = repo_root.to_string_lossy().into_owned();
    let mut worktrees = Vec::new();

    if let Ok(names) = repo.worktrees() {
        for name in names.iter().flatten() {
            let Ok(wt) = repo.find_worktree(name) else {
                continue;
            };
            let wt_path_raw = wt.path().to_path_buf();
            let locked = !matches!(wt.is_locked(), Ok(WorktreeLockStatus::Unlocked));
            let prunable = wt.is_prunable(None).unwrap_or(false);
            let admin_dir = common_dir.join("worktrees").join(name);

            let exists = match fs::symlink_metadata(&wt_path_raw) {
                Ok(meta) => meta.file_type().is_dir(),
                Err(err) if err.kind() == io::ErrorKind::NotFound => false,
                Err(_) => false,
            };

            if !exists {
                if !wt_path_raw.parent().is_some_and(allowed) {
                    continue;
                }
                worktrees.push(InspectedWorktree {
                    name: name.to_owned(),
                    path: wt_path_raw.to_string_lossy().into_owned(),
                    repo_root: repo_root_str.clone(),
                    branch: None,
                    head: None,
                    detached: false,
                    locked,
                    prunable: true,
                    exists: false,
                    changed: 0,
                    untracked: 0,
                    conflicts: 0,
                    operation: false,
                    ahead: None,
                    behind: None,
                    merged_into_default: None,
                    commits_ahead_of_default: None,
                    at_base_commit: false,
                    writable: true,
                    is_project_root: false,
                    has_tracked_terminals: has_tracked_overlap(owner, &wt_path_raw),
                    last_activity_ms: worktree_last_activity_ms(None, &admin_dir, &wt_path_raw),
                    settle: SettleScriptInfo::default(),
                });
                continue;
            }

            let Ok(wt_path) = wt_path_raw.canonicalize() else {
                continue;
            };
            if !allowed(&wt_path) {
                continue;
            }
            let Ok(Some(ev)) = inspect_with_folders(&wt_path, allowed, project_roots) else {
                continue;
            };
            let wt_repo = Repository::open_ext(
                &wt_path,
                RepositoryOpenFlags::NO_SEARCH,
                std::iter::empty::<&Path>(),
            )
            .ok();
            let head_oid = ev.head.as_deref().and_then(|s| Oid::from_str(s).ok());
            let (merged_into_default, commits_ahead_of_default) =
                merged_status(&repo, head_oid, default_oid);
            let at_base_commit = head_oid.is_some()
                && head_oid == default_oid
                && ev.changed == 0
                && ev.untracked == 0;
            let behind = wt_repo.as_ref().and_then(upstream_behind);
            let last_activity_ms =
                worktree_last_activity_ms(wt_repo.as_ref(), &admin_dir, &wt_path);
            let settle = inspect_settle_script(repo_root, &wt_path);

            worktrees.push(InspectedWorktree {
                name: name.to_owned(),
                path: wt_path.to_string_lossy().into_owned(),
                repo_root: repo_root_str.clone(),
                branch: ev.branch,
                head: ev.head,
                detached: ev.detached,
                locked: ev.locked || locked,
                prunable,
                exists: true,
                changed: ev.changed,
                untracked: ev.untracked,
                conflicts: ev.conflicts,
                operation: ev.operation,
                ahead: ev.ahead,
                behind,
                merged_into_default,
                commits_ahead_of_default,
                at_base_commit,
                writable: ev.writable,
                is_project_root: ev.is_project_root,
                has_tracked_terminals: has_tracked_overlap(owner, &wt_path),
                last_activity_ms,
                settle,
            });
        }
    }

    Ok(RepoWorktreeInspection {
        repo_root: repo_root_str,
        default_branch,
        cleanup_policy,
        worktrees,
    })
}

#[allow(clippy::too_many_arguments)]
fn execute_sweep_remove(
    repo_root: &Path,
    wt_root: &Path,
    request: &SweepRemoveRequest,
    owner: &str,
    allowed: &impl Fn(&Path) -> bool,
    project_roots: &[PathBuf],
    another_dirty: bool,
) -> Result<SweepRemoveOutcome, String> {
    let kept = |reason: &str| {
        Ok(SweepRemoveOutcome::Kept {
            reason: reason.to_owned(),
        })
    };

    if request.prunable {
        let Some(name) = request.worktree_name.as_deref() else {
            return kept("Missing worktree registration name.");
        };
        let cancel = AtomicBool::new(false);
        return match run_prune_stale_worktree(
            repo_root,
            name,
            &request.worktree_path,
            allowed,
            another_dirty,
            |p| has_tracked_overlap(owner, p),
            &cancel,
        )? {
            CleanupOutcome::Done => Ok(SweepRemoveOutcome::Done {
                settle_ran: false,
                settle_output: None,
                settle_warning: None,
            }),
            CleanupOutcome::Kept { reason } => Ok(SweepRemoveOutcome::Kept { reason }),
            CleanupOutcome::Cancelled => Ok(SweepRemoveOutcome::Cancelled),
        };
    }

    let Some((admin, common)) = directories(wt_root, allowed)? else {
        return kept("Not a linked Git worktree.");
    };
    if admin == common {
        return kept("Primary checkouts cannot be removed here.");
    }
    if another_dirty && !request.allow_unsafe {
        return kept("Save edits in another Misty window before removing.");
    }
    if has_tracked_overlap(owner, wt_root) && !request.allow_unsafe {
        return kept("Close running terminals using this checkout first.");
    }
    let _write_guard = match CheckoutWrite::acquire(wt_root) {
        Ok(guard) => guard,
        Err(_) => return kept("Another Git action is already running in this checkout."),
    };
    let Some(ev) = inspect_with_folders(wt_root, allowed, project_roots)? else {
        return kept("Not a linked Git worktree.");
    };
    if !ev.worktree {
        return kept("Primary checkouts cannot be removed here.");
    }
    if ev.is_project_root {
        return kept("Linked project folders cannot be removed here.");
    }
    if ev.locked {
        return kept("Worktree is locked.");
    }
    if !ev.writable {
        return kept("Checkout folder is not writable.");
    }
    if ev.head.as_deref() != request.expected_head.as_deref()
        || ev.branch.as_deref() != request.expected_branch.as_deref()
    {
        return kept("Branch or HEAD changed since review.");
    }

    let main_dir = if common.file_name().is_some_and(|n| n == ".git") {
        common.parent().ok_or(INVALID)?
    } else {
        common.as_path()
    };

    if !request.allow_unsafe {
        if ev.operation {
            return kept("A Git operation is in progress.");
        }
        if ev.conflicts > 0 {
            return kept("Resolve merge conflicts first.");
        }
        if ev.changed > 0 || ev.untracked > 0 {
            return kept("Checkout has uncommitted or untracked changes.");
        }
        let repo = Repository::open_ext(
            main_dir,
            RepositoryOpenFlags::NO_SEARCH,
            std::iter::empty::<&Path>(),
        )
        .map_err(|_| INVALID)?;
        let (_, default_oid) = resolve_default_branch(&repo);
        let head_oid = ev.head.as_deref().and_then(|s| Oid::from_str(s).ok());
        let (merged_into_default, _) = merged_status(&repo, head_oid, default_oid);
        let proven_safe = merged_into_default == Some(true)
            || request.pr_merged_head_match
            || ev.ahead == Some(0);
        if !proven_safe {
            return kept("Worktree has unpushed or unmerged commits.");
        }
    } else if !request.force_dirty && (ev.changed > 0 || ev.untracked > 0) {
        return kept("Checkout has uncommitted changes. Confirm force removal to discard them.");
    }

    let mut settle_ran = false;
    let mut settle_output = None;
    let mut settle_warning = None;
    if !request.skip_settle {
        let outcome = run_worktree_settle_script(main_dir, wt_root, SETTLE_SCRIPT_TIMEOUT)?;
        if outcome.needs_trust {
            return Ok(SweepRemoveOutcome::NeedsTrust {
                file: outcome
                    .source_file
                    .unwrap_or_else(|| "misty.json".to_owned()),
                sha256: outcome.sha256.unwrap_or_default(),
                command: outcome.command.unwrap_or_default(),
                config_root: outcome
                    .config_root
                    .unwrap_or_else(|| main_dir.to_string_lossy().into_owned()),
            });
        }
        if outcome.ran {
            settle_ran = true;
            if !outcome.stdout.trim().is_empty() {
                settle_output = Some(outcome.stdout.clone());
            }
            if let Some(err) = outcome.error {
                if !request.allow_settle_failure {
                    return Ok(SweepRemoveOutcome::SettleFailed {
                        error: err,
                        timed_out: outcome.timed_out,
                        exit_code: outcome.exit_code,
                        stdout: outcome.stdout,
                        stderr: outcome.stderr,
                    });
                }
                settle_warning = Some(err);
            }
        }
    }

    let git = Git::find().ok_or("Git is unavailable.")?;
    let mut cmd = git.in_dir(main_dir).arg("worktree").arg("remove");
    if request.allow_unsafe && request.force_dirty {
        cmd = cmd.arg("--force");
    }
    if cmd.arg("--").arg(wt_root).run().is_err() {
        return kept("Git refused to remove the worktree.");
    }
    Ok(SweepRemoveOutcome::Done {
        settle_ran,
        settle_output,
        settle_warning,
    })
}

fn ensure_window_owner<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    account: &str,
) -> Result<(), String> {
    person_window(webview)?;
    if account.is_empty()
        || crate::agents::run_control::windows::account_of_window(webview.label()).as_deref()
            != Some(account)
    {
        return Err(INVALID.into());
    }
    Ok(())
}

/// Runs a repository/worktree `misty.json` settle script with a 60-second limit and SHA-256 trust enforcement.
#[tauri::command]
pub async fn project_worktree_run_settle<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    repo_root: String,
    worktree_path: String,
) -> Result<SettleScriptOutcome, String> {
    ensure_window_owner(&webview, &account)?;
    let repo = linked_path(webview.app_handle(), &account, &repo_root).await?;
    let wt = linked_path(webview.app_handle(), &account, &worktree_path).await?;
    tokio::task::spawn_blocking(move || {
        run_worktree_settle_script(&repo, &wt, SETTLE_SCRIPT_TIMEOUT)
    })
    .await
    .map_err(|_| INVALID)?
}

/// Inspects every linked and stale worktree of a linked repository in one read-only local pass.
#[tauri::command]
pub async fn project_worktree_inspect_repo<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    repo_root: String,
) -> Result<RepoWorktreeInspection, String> {
    ensure_window_owner(&webview, &account)?;
    let root = linked_path(webview.app_handle(), &account, &repo_root).await?;
    if !misty_core::files::fs::is_dir(&root) {
        return Err(INVALID.into());
    }
    let db = webview
        .app_handle()
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    let label = webview.label().to_owned();
    let owner = account.clone();
    tokio::task::spawn_blocking(move || {
        let project_roots = crate::engines::store::all_folders(&db).unwrap_or_default();
        let connection = db.connect().map_err(|_| INVALID)?;
        let allowed = |path: &Path| {
            crate::agents::run_control::windows::account_of_window(&label).as_deref()
                == Some(owner.as_str())
                && crate::engines::store::in_linked_project(
                    &connection,
                    &owner,
                    workspace_spelling(path),
                )
                .unwrap_or(false)
        };
        inspect_repo_worktrees(&root, &owner, &allowed, &project_roots)
    })
    .await
    .map_err(|_| INVALID)?
}

/// Re-verifies safety right before removal, runs any trusted settle script (60s limit), and removes
/// the worktree or prunes its stale registration.
#[tauri::command]
pub async fn project_worktree_sweep_remove<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    request_id: String,
    request: SweepRemoveRequest,
) -> Result<SweepRemoveOutcome, String> {
    ensure_window_owner(&webview, &account)?;
    if request_id.is_empty() || request_id.len() > 80 {
        return Err(INVALID.into());
    }
    let repo_dir = linked_path(webview.app_handle(), &account, &request.repo_root).await?;
    if !misty_core::files::fs::is_dir(&repo_dir) {
        return Err(INVALID.into());
    }
    let wt_dir = if request.prunable {
        let raw = PathBuf::from(&request.worktree_path);
        if !raw.is_absolute()
            || raw
                .components()
                .any(|part| matches!(part, std::path::Component::ParentDir))
        {
            return Err(INVALID.into());
        }
        raw
    } else {
        let resolved = linked_path(webview.app_handle(), &account, &request.worktree_path).await?;
        if !misty_core::files::fs::is_dir(&resolved) {
            return Err(INVALID.into());
        }
        resolved
    };
    let db = webview
        .app_handle()
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    let label = webview.label().to_owned();
    let owner = account.clone();
    tokio::task::spawn_blocking(move || {
        let project_roots = crate::engines::store::all_folders(&db).unwrap_or_default();
        let connection = db.connect().map_err(|_| INVALID)?;
        let allowed = |path: &Path| {
            crate::agents::run_control::windows::account_of_window(&label).as_deref()
                == Some(owner.as_str())
                && crate::engines::store::in_linked_project(
                    &connection,
                    &owner,
                    workspace_spelling(path),
                )
                .unwrap_or(false)
        };
        let another_dirty = workspace_save::another_dirty_window(&label, &owner);
        execute_sweep_remove(
            &repo_dir,
            &wt_dir,
            &request,
            &owner,
            &allowed,
            &project_roots,
            another_dirty,
        )
    })
    .await
    .map_err(|_| INVALID)?
}
