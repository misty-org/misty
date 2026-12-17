//! Orca workspace-cleanup-scan-method and workspace-cleanup-evaluation
//! (MIT, Lovecast Inc.). Only return local evidence. No fetch, checkout,
//! archive, index refresh on disk, subprocess, executable filter or hook.
use super::{workspace_folder, workspace_spelling};
use git2::{
    BranchType, Repository, RepositoryOpenFlags, Status, StatusOptions, WorktreeLockStatus,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use tauri::Manager;

const INVALID: &str = "Could not verify the linked checkout.";
// An in-process status walk cannot be cancelled once started. Retain the
// permit in the worker so refreshes or closed windows never stack scans.
static SCANS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StaleWorktree {
    pub name: String,
    pub path: String,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    pub(super) worktree: bool,
    pub(super) changed: usize,
    pub(super) untracked: usize,
    pub(super) conflicts: usize,
    pub(super) detached: bool,
    // Local tracking ref only. Missing upstream or incomplete graph is unknown.
    pub(super) ahead: Option<usize>,
    pub(super) operation: bool,
    pub(super) locked: bool,
    pub(super) branch: Option<String>,
    pub(super) head: Option<String>,
    pub(super) is_project_root: bool,
    pub(super) writable: bool,
    pub(super) stale_worktrees: Vec<StaleWorktree>,
}

fn pointer(path: &Path, prefix: &str) -> Result<PathBuf, String> {
    let stat = fs::symlink_metadata(path).map_err(|_| INVALID)?;
    if !stat.is_file() || stat.len() > 16_384 {
        return Err(INVALID.into());
    }
    let raw = fs::read_to_string(path).map_err(|_| INVALID)?;
    let target = raw
        .trim_end_matches(['\r', '\n'])
        .strip_prefix(prefix)
        .ok_or(INVALID)?;
    if target.is_empty() || target.contains(['\r', '\n', '\0']) {
        return Err(INVALID.into());
    }
    // Git writes relative paths with '..' here. Check components before any
    // normalization so an intervening symlink cannot change their meaning.
    let mut checked = PathBuf::new();
    for part in path.parent().ok_or(INVALID)?.join(target).components() {
        use std::path::Component;
        match part {
            Component::CurDir => continue,
            Component::ParentDir if checked.pop() => continue,
            Component::ParentDir => return Err(INVALID.into()),
            _ => checked.push(part),
        }
        if matches!(part, Component::Normal(_))
            && fs::symlink_metadata(&checked)
                .map_err(|_| INVALID)?
                .file_type()
                .is_symlink()
        {
            return Err(INVALID.into());
        }
    }
    let resolved = checked.canonicalize().map_err(|_| INVALID)?;
    if workspace_spelling(&resolved) != workspace_spelling(&checked) {
        return Err(INVALID.into());
    }
    Ok(resolved)
}

// Validate both sides of a worktree link before libgit2 opens anything.
// A pasted .git file is not authority to follow an arbitrary pointer.
pub(crate) fn directories(
    root: &Path,
    allowed: &impl Fn(&Path) -> bool,
) -> Result<Option<(PathBuf, PathBuf)>, String> {
    if !allowed(root) || root.canonicalize().ok().as_deref() != Some(root) {
        return Err(INVALID.into());
    }
    let dot = root.join(".git");
    let meta = match fs::symlink_metadata(&dot) {
        Ok(value) => value,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(INVALID.into()),
    };
    let (admin, common) = if meta.is_dir() {
        (dot.clone(), dot)
    } else {
        let admin = pointer(&dot, "gitdir: ")?;
        if !allowed(&admin) {
            return Err(INVALID.into());
        }
        let common = pointer(&admin.join("commondir"), "")?;
        if !allowed(&common)
            || admin.parent() != Some(common.join("worktrees").as_path())
            || pointer(&admin.join("gitdir"), "")? != dot
        {
            return Err(INVALID.into());
        }
        (admin, common)
    };
    for path in [
        common.join("objects"),
        common.join("refs"),
        common.join("objects/info"),
    ] {
        match fs::symlink_metadata(path) {
            Ok(m) if m.is_dir() => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            _ => return Err(INVALID.into()),
        }
    }
    if !allowed(&common)
        || common.join("commondir").try_exists().unwrap_or(true)
        || common
            .join("objects/info/alternates")
            .try_exists()
            .unwrap_or(true)
    {
        return Err(INVALID.into());
    }
    for path in [
        admin.join("index"),
        admin.join("HEAD"),
        common.join("config"),
        common.join("packed-refs"),
        admin.join("config.worktree"),
    ] {
        match fs::symlink_metadata(path) {
            Ok(m) if m.is_file() => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            _ => return Err(INVALID.into()),
        }
    }
    Ok(Some((admin, common)))
}

#[cfg(test)]
fn inspect(root: &Path, allowed: impl Fn(&Path) -> bool) -> Result<Option<Evidence>, String> {
    inspect_with_folders(root, allowed, &[])
}

fn dir_writable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| !m.permissions().readonly())
}

pub(super) fn inspect_with_folders(
    root: &Path,
    allowed: impl Fn(&Path) -> bool,
    project_roots: &[PathBuf],
) -> Result<Option<Evidence>, String> {
    let Some((admin, common)) = directories(root, &allowed)? else {
        return Ok(None);
    };
    let repo = Repository::open_ext(
        root,
        RepositoryOpenFlags::NO_SEARCH,
        std::iter::empty::<&Path>(),
    )
    .map_err(|_| INVALID)?;
    if repo
        .workdir()
        .and_then(|p| p.canonicalize().ok())
        .as_deref()
        != Some(root)
        || repo.path().canonicalize().ok().as_ref() != Some(&admin)
        || repo.commondir().canonicalize().ok().as_ref() != Some(&common)
        || repo.is_worktree() != (admin != common)
    {
        return Err(INVALID.into());
    }
    let mut options = StatusOptions::new();
    options
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_unreadable(true)
        .exclude_submodules(true)
        .update_index(false);
    let statuses = repo.statuses(Some(&mut options)).map_err(|_| INVALID)?;
    let head_ref = repo.head().ok();
    let head = head_ref
        .as_ref()
        .and_then(|h| h.target())
        .map(|oid| oid.to_string());
    let branch = head_ref
        .as_ref()
        .filter(|h| h.is_branch())
        .and_then(|h| h.shorthand().map(str::to_owned));
    let ahead = (|| {
        let head = head_ref.as_ref()?;
        if !head.is_branch() {
            return None;
        }
        let local = repo
            .find_branch(head.shorthand()?, BranchType::Local)
            .ok()?;
        let remote = local.upstream().ok()?;
        repo.graph_ahead_behind(head.target()?, remote.get().target()?)
            .ok()
            .map(|(n, _)| n)
    })();
    let is_worktree = repo.is_worktree();
    let locked = if is_worktree {
        admin.join("locked").try_exists().unwrap_or(true)
    } else {
        false
    };
    let spelled_root = workspace_spelling(root);
    let is_project_root = project_roots.iter().any(|p| {
        let candidate = p.canonicalize().unwrap_or_else(|_| p.clone());
        let spelled = workspace_spelling(&candidate);
        spelled == spelled_root || crate::engines::store::within(spelled, spelled_root)
    });
    let writable = dir_writable(root)
        && (!is_worktree
            || (root.parent().is_some_and(dir_writable) && dir_writable(&common.join("worktrees"))));
    let mut stale_worktrees = Vec::new();
    if !is_worktree {
        if let Ok(names) = repo.worktrees() {
            for name in names.iter().flatten() {
                let Ok(wt) = repo.find_worktree(name) else {
                    continue;
                };
                if !matches!(wt.is_locked(), Ok(WorktreeLockStatus::Unlocked)) {
                    continue;
                }
                if !wt.is_prunable(None).unwrap_or(false) {
                    continue;
                }
                let wt_path = wt.path();
                if wt_path.file_name().is_none_or(|f| f == ".git") {
                    continue;
                }
                let missing = matches!(
                    fs::symlink_metadata(wt_path),
                    Err(e) if e.kind() == io::ErrorKind::NotFound
                );
                if !missing || !wt_path.parent().is_some_and(&allowed) {
                    continue;
                }
                if let Some(path_str) = wt_path.to_str() {
                    stale_worktrees.push(StaleWorktree {
                        name: name.to_owned(),
                        path: path_str.to_owned(),
                    });
                }
            }
        }
    }
    let evidence = Evidence {
        worktree: is_worktree,
        changed: statuses.len(),
        untracked: statuses
            .iter()
            .filter(|row| row.status().contains(Status::WT_NEW))
            .count(),
        conflicts: statuses
            .iter()
            .filter(|row| row.status().contains(Status::CONFLICTED))
            .count(),
        detached: repo.head_detached().map_err(|_| INVALID)?,
        ahead,
        operation: repo.state() != git2::RepositoryState::Clean,
        locked,
        branch,
        head,
        is_project_root,
        writable,
        stale_worktrees,
    };
    if directories(root, &allowed)? != Some((admin, common)) {
        return Err(INVALID.into());
    }
    Ok(Some(evidence))
}

#[tauri::command]
pub async fn project_workspace_maintenance<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    workspace_root: String,
) -> Result<Option<Evidence>, String> {
    let root = workspace_folder(&webview, &account, &workspace_root).await?;
    let slot = SCANS.try_acquire().map_err(|_| INVALID)?;
    let (dir, owner) = (root.clone(), account.clone());
    let db = webview
        .app_handle()
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    let label = webview.label().to_owned();
    let snapshot = tokio::task::spawn_blocking(move || {
        let _slot = slot;
        let project_roots = crate::engines::store::all_folders(&db).unwrap_or_default();
        let connection = db.connect().map_err(|_| INVALID)?;
        inspect_with_folders(
            &dir,
            |path| {
                crate::agents::run_control::windows::account_of_window(&label).as_deref()
                    == Some(owner.as_str())
                    && crate::engines::store::in_linked_project(
                        &connection,
                        &owner,
                        workspace_spelling(path),
                    )
                    .unwrap_or(false)
            },
            &project_roots,
        )
    })
    .await
    .map_err(|_| INVALID)??;
    if workspace_folder(&webview, &account, &workspace_root).await? != root {
        return Err(INVALID.into());
    }
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn repo(root: &Path) -> Repository {
        let repo = Repository::init(root).unwrap();
        fs::write(root.join("tracked"), "base").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("tracked")).unwrap();
        index.write().unwrap();
        let tree = index.write_tree().unwrap();
        let author = git2::Signature::now("Tester", "tester@example.invalid").unwrap();
        repo.commit(
            Some("HEAD"),
            &author,
            &author,
            "base",
            &repo.find_tree(tree).unwrap(),
            &[],
        )
        .unwrap();
        repo
    }

    #[test]
    fn counts_local_changes_without_touching_the_index_or_searching_parents() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let repo = repo(&root);
        let allow = |p: &Path| p.starts_with(&root);
        let initial = inspect(&root, allow).unwrap().unwrap();
        assert!(!initial.worktree);
        assert_eq!(initial.changed, 0);
        assert_eq!(initial.ahead, None);
        let index = repo.path().join("index");
        let before = fs::read(&index).unwrap();
        fs::write(root.join("tracked"), "edited text").unwrap();
        fs::create_dir(root.join("nested")).unwrap();
        fs::write(root.join("nested/new"), "unsaved").unwrap();
        let dirty = inspect(&root, allow).unwrap().unwrap();
        assert_eq!((dirty.changed, dirty.untracked, dirty.conflicts), (2, 1, 0));
        assert_eq!(fs::read(index).unwrap(), before);
        assert!(inspect(&root.join("nested"), allow).unwrap().is_none());
        assert!(inspect(&root, |_| false).is_err());
    }

    #[test]
    fn checks_linked_tree_and_common_authority_both_ways() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let repo = repo(&root.join("primary"));
        let tree = root.join("other");
        repo.worktree("other", &tree, None).unwrap();
        assert!(inspect(&tree, |p| p.starts_with(&tree)).is_err());
        let allow = |p: &Path| p.starts_with(&root);
        assert!(inspect(&tree, allow).unwrap().unwrap().worktree);
        fs::write(repo.path().join("worktrees/other/gitdir"), "broken").unwrap();
        assert!(inspect(&tree, allow).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_metadata_is_not_authority_even_for_a_linked_folder() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let repo = repo(&root.join("primary"));
        let tree = root.join("other");
        repo.worktree("other", &tree, None).unwrap();
        symlink(repo.path().join("worktrees"), root.join("alias")).unwrap();
        fs::write(
            tree.join(".git"),
            format!("gitdir: {}\n", root.join("alias/other").display()),
        )
        .unwrap();
        assert!(directories(&tree, &|_| true).is_err());
        assert!(directories(&root.join("alias"), &|_| true).is_err());
    }
}
