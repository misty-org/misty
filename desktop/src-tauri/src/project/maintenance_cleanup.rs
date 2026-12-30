//! Never uses --force, never disables safety rechecks, and never leaks raw paths in errors.
use super::{
    files::workspace_save,
    maintenance::{directories, inspect_with_folders},
    person_window,
    terminal::workspace_storage::has_tracked_overlap,
    workspace_folder, workspace_spelling,
};
use crate::repository::{git::Git, write_guard::CheckoutWrite};
use git2::{Repository, RepositoryOpenFlags, WorktreeLockStatus, WorktreePruneOptions};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, LazyLock, Mutex,
    },
};
use tauri::Manager;

const INVALID: &str = "Could not verify the linked checkout.";

struct Running {
    request: String,
    cancelled: Arc<AtomicBool>,
}

static ACTIVE: LazyLock<Mutex<HashMap<String, Running>>> = LazyLock::new(Default::default);

struct CleanupGuard {
    window: String,
    request: String,
    cancelled: Arc<AtomicBool>,
}

impl CleanupGuard {
    fn start(window: &str, request: &str) -> Result<Self, String> {
        if request.is_empty() || request.len() > 80 {
            return Err(INVALID.into());
        }
        let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        if active
            .get(window)
            .is_some_and(|entry| !entry.cancelled.load(Ordering::SeqCst))
        {
            return Err("Another workspace cleanup is already running.".into());
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        active.insert(
            window.to_owned(),
            Running {
                request: request.to_owned(),
                cancelled: cancelled.clone(),
            },
        );
        Ok(Self {
            window: window.to_owned(),
            request: request.to_owned(),
            cancelled,
        })
    }
}

impl Drop for CleanupGuard {
    fn drop(&mut self) {
        let mut active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        if active
            .get(&self.window)
            .is_some_and(|entry| entry.request == self.request)
        {
            active.remove(&self.window);
        }
    }
}

fn cancel_request(window: &str, request: &str) {
    let active = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(entry) = active.get(window) {
        if entry.request == request {
            entry.cancelled.store(true, Ordering::SeqCst);
        }
    }
}

#[derive(Debug, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum CleanupAction {
    #[serde(rename_all = "camelCase")]
    RemoveWorktree {
        workspace_root: String,
        expected_head: Option<String>,
        expected_branch: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    PruneStaleWorktree {
        repo_root: String,
        name: String,
        expected_path: String,
    },
}

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum CleanupOutcome {
    Done,
    Kept { reason: String },
    Cancelled,
}

fn kept(reason: &str) -> Result<CleanupOutcome, String> {
    Ok(CleanupOutcome::Kept {
        reason: reason.to_owned(),
    })
}

pub(super) fn run_remove_worktree(
    root: &Path,
    expected_head: Option<&str>,
    expected_branch: Option<&str>,
    allowed: impl Fn(&Path) -> bool,
    project_roots: &[PathBuf],
    another_dirty: bool,
    tracked_overlap: bool,
    cancelled: &AtomicBool,
) -> Result<CleanupOutcome, String> {
    if cancelled.load(Ordering::SeqCst) {
        return Ok(CleanupOutcome::Cancelled);
    }
    let Some((admin, common)) = directories(root, &allowed)? else {
        return kept("Not a linked Git worktree.");
    };
    if admin == common {
        return kept("Primary checkouts cannot be removed here.");
    }
    if another_dirty {
        return kept("Save edits in another Misty window before removing.");
    }
    if tracked_overlap {
        return kept("Close running terminals using this checkout first.");
    }
    let _write_guard = match CheckoutWrite::acquire(root) {
        Ok(guard) => guard,
        Err(_) => return kept("Another Git action is already running in this checkout."),
    };
    let Some(ev) = inspect_with_folders(root, &allowed, project_roots)? else {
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
    if ev.operation {
        return kept("A Git operation is in progress.");
    }
    if ev.conflicts > 0 {
        return kept("Resolve merge conflicts first.");
    }
    if ev.changed > 0 || ev.untracked > 0 {
        return kept("Checkout has uncommitted or untracked changes.");
    }
    if ev.ahead.is_none() {
        return kept("Upstream status is unknown.");
    }
    if ev.ahead != Some(0) {
        return kept("Checkout has unpushed commits.");
    }
    if ev.head.as_deref() != expected_head || ev.branch.as_deref() != expected_branch {
        return kept("Branch or HEAD changed since review.");
    }
    if !ev.writable {
        return kept("Checkout folder is not writable.");
    }
    if cancelled.load(Ordering::SeqCst) {
        return Ok(CleanupOutcome::Cancelled);
    }
    let main_dir = if common.file_name().is_some_and(|n| n == ".git") {
        common.parent().ok_or(INVALID)?
    } else {
        common.as_path()
    };
    let settle = misty_core::project::repo_scripts::run_worktree_settle_script(
        main_dir,
        root,
        misty_core::project::repo_scripts::SETTLE_SCRIPT_TIMEOUT,
    )?;
    if settle.needs_trust {
        return kept("Repository cleanup script in misty.json is not trusted yet.");
    }
    if let Some(err) = settle.error {
        return kept(&format!("Cleanup script did not finish cleanly: {err}"));
    }
    if cancelled.load(Ordering::SeqCst) {
        return Ok(CleanupOutcome::Cancelled);
    }
    let git = Git::find().ok_or("Git is unavailable.")?;
    if git
        .in_dir(main_dir)
        .arg("worktree")
        .arg("remove")
        .arg("--")
        .arg(root)
        .run()
        .is_err()
    {
        return kept("Git refused to remove the worktree.");
    }
    Ok(CleanupOutcome::Done)
}

pub(super) fn run_prune_stale_worktree(
    repo_root: &Path,
    name: &str,
    expected_path: &str,
    allowed: impl Fn(&Path) -> bool,
    another_dirty: bool,
    tracked_overlap: impl Fn(&Path) -> bool,
    cancelled: &AtomicBool,
) -> Result<CleanupOutcome, String> {
    if cancelled.load(Ordering::SeqCst) {
        return Ok(CleanupOutcome::Cancelled);
    }
    if name.is_empty()
        || name.len() > 200
        || name.starts_with('-')
        || name.contains(['/', '\\', '\0'])
        || matches!(name, "." | "..")
    {
        return Err(INVALID.into());
    }
    if another_dirty {
        return kept("Save edits in another Misty window before pruning.");
    }
    if directories(repo_root, &allowed)?.is_none() {
        return kept("Repository could not be verified.");
    }
    let repo = Repository::open_ext(
        repo_root,
        RepositoryOpenFlags::NO_SEARCH,
        std::iter::empty::<&Path>(),
    )
    .map_err(|_| INVALID)?;
    let wt = match repo.find_worktree(name) {
        Ok(wt) => wt,
        Err(_) => return kept("Worktree registration was already removed."),
    };
    if !matches!(wt.is_locked(), Ok(WorktreeLockStatus::Unlocked)) {
        return kept("Worktree is locked.");
    }
    if !wt.is_prunable(None).unwrap_or(false) {
        return kept("Worktree is no longer stale.");
    }
    let wt_path = wt.path();
    if wt_path != Path::new(expected_path)
        || wt_path.file_name().is_none_or(|f| f == ".git")
        || !wt_path.parent().is_some_and(&allowed)
    {
        return kept("Worktree registration changed since review.");
    }
    match fs::symlink_metadata(wt_path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Ok(_) => return kept("Checkout folder exists on disk."),
        Err(_) => return kept("Could not verify checkout folder state."),
    }
    if tracked_overlap(wt_path) {
        return kept("Close running terminals using this checkout first.");
    }
    if cancelled.load(Ordering::SeqCst) {
        return Ok(CleanupOutcome::Cancelled);
    }
    let mut opts = WorktreePruneOptions::new();
    opts.valid(false).locked(false).working_tree(false);
    wt.prune(Some(&mut opts))
        .map_err(|_| "Could not prune the stale worktree registration.")?;
    Ok(CleanupOutcome::Done)
}

#[tauri::command]
pub async fn project_workspace_cleanup<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    request_id: String,
    action: CleanupAction,
) -> Result<CleanupOutcome, String> {
    person_window(&webview)?;
    let guard = CleanupGuard::start(webview.label(), &request_id)?;
    let target_root = match &action {
        CleanupAction::RemoveWorktree { workspace_root, .. } => workspace_root.clone(),
        CleanupAction::PruneStaleWorktree { repo_root, .. } => repo_root.clone(),
    };
    let root = workspace_folder(&webview, &account, &target_root).await?;
    let db = webview
        .app_handle()
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    let label = webview.label().to_owned();
    let owner = account.clone();
    let cancelled = guard.cancelled.clone();
    let dir = root.clone();
    let outcome = tokio::task::spawn_blocking(move || {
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
        match action {
            CleanupAction::RemoveWorktree {
                expected_head,
                expected_branch,
                ..
            } => run_remove_worktree(
                &dir,
                expected_head.as_deref(),
                expected_branch.as_deref(),
                allowed,
                &project_roots,
                another_dirty,
                has_tracked_overlap(&owner, &dir),
                &cancelled,
            ),
            CleanupAction::PruneStaleWorktree {
                name,
                expected_path,
                ..
            } => run_prune_stale_worktree(
                &dir,
                &name,
                &expected_path,
                allowed,
                another_dirty,
                |p| has_tracked_overlap(&owner, p),
                &cancelled,
            ),
        }
    })
    .await
    .map_err(|_| INVALID)??;
    if matches!(
        outcome,
        CleanupOutcome::Done | CleanupOutcome::Kept { .. } | CleanupOutcome::Cancelled
    ) && !matches!(outcome, CleanupOutcome::Done)
    {
        let _ = workspace_folder(&webview, &account, &target_root).await;
    }
    Ok(outcome)
}

#[tauri::command]
pub fn project_cancel_workspace_cleanup<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    request_id: String,
) -> Result<(), String> {
    person_window(&webview)?;
    cancel_request(webview.label(), &request_id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git_cmd(dir: &Path, args: &[&str]) {
        let out = std::process::Command::new("git")
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn setup_repo_with_worktree() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(dir.path()).unwrap();
        let bare = base.join("remote.git");
        let primary = base.join("primary");
        let wt = base.join("wt-feature");
        fs::create_dir_all(&bare).unwrap();
        fs::create_dir_all(&primary).unwrap();
        git_cmd(&bare, &["init", "--bare"]);
        git_cmd(&primary, &["init", "-b", "trunk"]);
        git_cmd(&primary, &["config", "user.name", "Tester"]);
        git_cmd(
            &primary,
            &["config", "user.email", "tester@example.invalid"],
        );
        fs::write(primary.join("tracked.txt"), "hello\n").unwrap();
        git_cmd(&primary, &["add", "tracked.txt"]);
        git_cmd(&primary, &["commit", "-m", "init"]);
        git_cmd(
            &primary,
            &["remote", "add", "origin", bare.to_str().unwrap()],
        );
        git_cmd(&primary, &["push", "-u", "origin", "trunk"]);
        git_cmd(
            &primary,
            &["worktree", "add", "-b", "feat", wt.to_str().unwrap()],
        );
        git_cmd(&wt, &["push", "-u", "origin", "feat"]);
        (dir, base, primary, wt)
    }

    #[test]
    fn remove_worktree_enforces_every_guard_and_removes_clean_pushed_worktree() {
        let (_dir, base, main, wt) = setup_repo_with_worktree();
        let allow = |p: &Path| p.starts_with(&base);
        let ev = inspect_with_folders(&wt, allow, &[]).unwrap().unwrap();
        let head = ev.head.clone();
        let branch = ev.branch.clone();
        assert_eq!(ev.ahead, Some(0));
        let cancel = AtomicBool::new(false);

        // Primary checkout rejected
        assert!(matches!(
            run_remove_worktree(
                &main,
                head.as_deref(),
                Some("trunk"),
                allow,
                &[],
                false,
                false,
                &cancel
            )
            .unwrap(),
            CleanupOutcome::Kept { .. }
        ));
        // Linked project root rejected
        assert!(matches!(
            run_remove_worktree(
                &wt,
                head.as_deref(),
                branch.as_deref(),
                allow,
                &[wt.clone()],
                false,
                false,
                &cancel
            )
            .unwrap(),
            CleanupOutcome::Kept { .. }
        ));
        // Another dirty window & tracked terminal overlap rejected
        assert!(matches!(
            run_remove_worktree(
                &wt,
                head.as_deref(),
                branch.as_deref(),
                allow,
                &[],
                true,
                false,
                &cancel
            )
            .unwrap(),
            CleanupOutcome::Kept { .. }
        ));
        assert!(matches!(
            run_remove_worktree(
                &wt,
                head.as_deref(),
                branch.as_deref(),
                allow,
                &[],
                false,
                true,
                &cancel
            )
            .unwrap(),
            CleanupOutcome::Kept { .. }
        ));
        // Drifted HEAD/branch rejected
        assert!(matches!(
            run_remove_worktree(
                &wt,
                Some("deadbeef"),
                branch.as_deref(),
                allow,
                &[],
                false,
                false,
                &cancel
            )
            .unwrap(),
            CleanupOutcome::Kept { .. }
        ));
        // Dirty untracked file rejected
        fs::write(wt.join("untracked.txt"), "wip").unwrap();
        assert!(matches!(
            run_remove_worktree(
                &wt,
                head.as_deref(),
                branch.as_deref(),
                allow,
                &[],
                false,
                false,
                &cancel
            )
            .unwrap(),
            CleanupOutcome::Kept { .. }
        ));
        fs::remove_file(wt.join("untracked.txt")).unwrap();
        // Locked worktree rejected
        git_cmd(&main, &["worktree", "lock", wt.to_str().unwrap()]);
        assert!(matches!(
            run_remove_worktree(
                &wt,
                head.as_deref(),
                branch.as_deref(),
                allow,
                &[],
                false,
                false,
                &cancel
            )
            .unwrap(),
            CleanupOutcome::Kept { .. }
        ));
        git_cmd(&main, &["worktree", "unlock", wt.to_str().unwrap()]);
        // Pre-cancelled returns Cancelled
        cancel.store(true, Ordering::SeqCst);
        assert_eq!(
            run_remove_worktree(
                &wt,
                head.as_deref(),
                branch.as_deref(),
                allow,
                &[],
                false,
                false,
                &cancel
            )
            .unwrap(),
            CleanupOutcome::Cancelled
        );
        cancel.store(false, Ordering::SeqCst);
        // Clean pushed worktree removes cleanly and leaves primary checkout intact
        assert_eq!(
            run_remove_worktree(
                &wt,
                head.as_deref(),
                branch.as_deref(),
                allow,
                &[],
                false,
                false,
                &cancel
            )
            .unwrap(),
            CleanupOutcome::Done
        );
        assert!(!wt.exists());
        assert!(main.join("tracked.txt").exists());
    }

    #[test]
    fn prune_stale_worktree_prunes_only_selected_missing_entry() {
        let (_dir, base, main, wt1) = setup_repo_with_worktree();
        let wt2 = base.join("wt-second");
        git_cmd(
            &main,
            &["worktree", "add", "-b", "feat2", wt2.to_str().unwrap()],
        );
        let allow = |p: &Path| p.starts_with(&base);
        let cancel = AtomicBool::new(false);

        // Existing worktree refused
        assert!(matches!(
            run_prune_stale_worktree(
                &main,
                "wt-feature",
                wt1.to_str().unwrap(),
                allow,
                false,
                |_| false,
                &cancel
            )
            .unwrap(),
            CleanupOutcome::Kept { .. }
        ));
        // Path traversal name refused
        assert!(run_prune_stale_worktree(
            &main,
            "../bad",
            wt1.to_str().unwrap(),
            allow,
            false,
            |_| false,
            &cancel
        )
        .is_err());

        // Delete both directories on disk, then prune only wt-feature
        fs::remove_dir_all(&wt1).unwrap();
        fs::remove_dir_all(&wt2).unwrap();
        let ev = inspect_with_folders(&main, allow, &[]).unwrap().unwrap();
        assert_eq!(ev.stale_worktrees.len(), 2);

        assert_eq!(
            run_prune_stale_worktree(
                &main,
                "wt-feature",
                wt1.to_str().unwrap(),
                allow,
                false,
                |_| false,
                &cancel
            )
            .unwrap(),
            CleanupOutcome::Done
        );
        let after = inspect_with_folders(&main, allow, &[]).unwrap().unwrap();
        assert_eq!(after.stale_worktrees.len(), 1);
        assert_eq!(after.stale_worktrees[0].name, "wt-second");
    }

    #[test]
    fn cleanup_guard_cancellation_is_window_and_request_scoped() {
        let g1 = CleanupGuard::start("win-o4-a", "req-1").unwrap();
        let g2 = CleanupGuard::start("win-o4-b", "req-1").unwrap();
        cancel_request("win-o4-a", "wrong");
        assert!(!g1.cancelled.load(Ordering::SeqCst));
        cancel_request("win-o4-a", "req-1");
        assert!(g1.cancelled.load(Ordering::SeqCst));
        assert!(!g2.cancelled.load(Ordering::SeqCst));
        drop(g1);
        drop(g2);
    }
}
