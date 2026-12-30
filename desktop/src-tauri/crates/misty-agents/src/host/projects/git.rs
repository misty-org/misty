use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use misty_core::project::git::CheckoutGuard;
use misty_core::protocol::{GitInfo, HostError, Reply, WorktreeInfo, WorktreeRequest};

use crate::host::terminal::workspace_git::{self as git, GitStatusRefreshDemand};
use crate::host::terminal::worktree::{self, ExistingWorktree, WorktreeCommand};

#[path = "git_confined.rs"]
mod confined;

const MOST_NAME: usize = 255;
/// How long a worktree waits for another Git action in the same repository.
const MOST_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

#[derive(Default)]
pub(crate) struct Worktrees {
    busy: Mutex<HashSet<PathBuf>>,
}

struct Busy<'a> {
    worktrees: &'a Worktrees,
    path: PathBuf,
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.worktrees
            .busy
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.path);
    }
}

fn denied(why: impl Into<String>) -> HostError {
    HostError::Denied(why.into())
}

fn failed(why: impl Into<String>) -> HostError {
    HostError::Failed(why.into())
}

fn full_path(path: &Path, what: &str) -> Result<PathBuf, HostError> {
    if !path.is_absolute() {
        return Err(denied(format!("the {what} must be a full path")));
    }
    if path
        .components()
        .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err(denied(format!("the {what} can't step out with ..")));
    }
    Ok(path.to_path_buf())
}

fn plain_name(name: &str, what: &str) -> Result<(), HostError> {
    let fine = !name.is_empty()
        && name.len() <= MOST_NAME
        && !name.starts_with('-')
        && !name.chars().any(|ch| ch.is_whitespace() || ch.is_control());
    if fine {
        Ok(())
    } else {
        Err(denied(format!("{name:?} isn't a {what} Git takes")))
    }
}

fn info_of(entry: ExistingWorktree, main: bool) -> WorktreeInfo {
    WorktreeInfo {
        path: entry.path,
        branch: entry.branch,
        detached: entry.is_detached,
        bare: entry.is_bare,
        prunable: entry.is_prunable,
        main,
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "reads only what a folder the account linked is (folder, file, link) before handing the work to the person's own git"
)]
fn repository_root(path: &Path) -> Result<git::GitWorktreeInfo, HostError> {
    if !path.is_dir() {
        return Err(HostError::NotFound(format!(
            "{} isn't a folder",
            path.display()
        )));
    }
    git::git_worktree_info(path)
        .ok_or_else(|| HostError::NotFound(format!("{} isn't in a Git repository", path.display())))
}

pub(crate) fn checked_path(path: &Path, what: &str) -> Result<PathBuf, HostError> {
    full_path(path, what)
}

#[allow(
    clippy::disallowed_methods,
    reason = "resolves where a worktree that isn't made yet would go, by its parent folder, to see whose folder it is in"
)]
pub(crate) fn place(path: &Path) -> PathBuf {
    if let Ok(found) = std::fs::canonicalize(path) {
        return found;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => place(parent).join(name),
        _ => path.to_path_buf(),
    }
}

pub(crate) fn repository(path: &Path) -> Result<(PathBuf, PathBuf), HostError> {
    let found = repository_root(&full_path(path, "folder")?)?;
    trusted(&found)?;
    Ok((found.repo_root, found.git_common_dir))
}

#[allow(
    clippy::disallowed_methods,
    reason = "creates the repository's own .worktrees directory and adds it to git's local info/exclude so local worktrees stay untracked"
)]
fn prepare_repo_worktrees_dir(
    root: &Path,
    git_common_dir: &Path,
    target: &Path,
) -> Result<(), HostError> {
    let worktrees_dir = root.join(".worktrees");
    if target.parent().map(place) != Some(place(&worktrees_dir)) {
        return Ok(());
    }
    match std::fs::symlink_metadata(&worktrees_dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(denied(
                    ".worktrees must be a real folder inside the repository",
                ));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir(&worktrees_dir).map_err(|err| failed(err.to_string()))?;
        }
        Err(error) => return Err(failed(error.to_string())),
    }
    let info_dir = git_common_dir.join("info");
    if let Err(error) = std::fs::create_dir_all(&info_dir) {
        tracing::warn!(%error, "couldn't create git info dir for .worktrees exclude");
        return Ok(());
    }
    let exclude = info_dir.join("exclude");
    let existing = std::fs::read_to_string(&exclude).unwrap_or_default();
    let already_ignored = existing.lines().any(|line| {
        matches!(
            line.trim(),
            ".worktrees" | ".worktrees/" | "/.worktrees" | "/.worktrees/"
        )
    });
    if !already_ignored {
        let prefix = if existing.is_empty() || existing.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        let next = format!("{existing}{prefix}.worktrees/\n");
        let _ = std::fs::write(&exclude, next);
    }
    Ok(())
}

fn inside(path: &Path, folder: &Path) -> bool {
    worktree::canonical_or_original(path).starts_with(worktree::canonical_or_original(folder))
}

#[allow(
    clippy::disallowed_methods,
    reason = "reads only what a folder the account linked is (folder, file, link) before handing the work to the person's own git"
)]
pub(crate) fn trusted(found: &git::GitWorktreeInfo) -> Result<(), HostError> {
    let root = &found.repo_root;
    let git_file = std::fs::symlink_metadata(root.join(".git")).is_ok_and(|kind| kind.is_file());
    if git_file {
        let points_home = found.git_dir.parent()
            == Some(found.git_common_dir.join("worktrees").as_path())
            || found.git_dir == found.git_common_dir;
        if inside(&found.git_dir, root) || inside(&found.git_common_dir, root) || !points_home {
            return Err(denied(
                "Misty won't run Git there: that folder's Git points at its own copy of the repository",
            ));
        }
    }
    let output = crate::host::terminal::noninteractive_process::command("git")
        .arg("-C")
        .arg(root)
        .args([
            "config",
            "--show-scope",
            "--get-regexp",
            r"^filter\..*\.(clean|smudge|process)$",
        ])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| failed(error.to_string()))?;
    let own_filters = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .any(|scope| scope != "global");
    if own_filters {
        return Err(denied(
            "Misty won't run Git there: the repository sets Git filters of its own",
        ));
    }
    Ok(())
}

fn listed(root: &Path) -> Result<Vec<WorktreeInfo>, HostError> {
    let entries = worktree::list_existing_worktrees(root, false).map_err(failed)?;
    Ok(entries
        .into_iter()
        .enumerate()
        .map(|(index, entry)| info_of(entry, index == 0))
        .collect())
}

fn same_place(left: &Path, right: &Path) -> bool {
    worktree::canonical_or_original(left) == worktree::canonical_or_original(right)
}

pub(crate) fn default_path(repo_root: &Path, branch: Option<&str>, seed: u64) -> PathBuf {
    let name = repo_root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "repository".into());
    let parent = repo_root.parent().unwrap_or(repo_root);
    let branch = branch
        .map(str::to_owned)
        .unwrap_or_else(|| worktree::generated_branch_slug(seed));
    worktree::default_checkout_path(parent, &format!("{name}.worktrees"), &branch)
}

fn detached_add_command(root: &Path, path: &Path, base: Option<&str>) -> WorktreeCommand {
    let mut args = vec![
        "-C".to_owned(),
        root.display().to_string(),
        "worktree".to_owned(),
        "add".to_owned(),
        "--detach".to_owned(),
        path.display().to_string(),
    ];
    args.extend(base.map(str::to_owned));
    WorktreeCommand {
        program: "git".to_owned(),
        args,
    }
}

fn dirty_message(error: String) -> HostError {
    if worktree::is_dirty_worktree_remove_error(&error) {
        failed("That worktree has changes that aren't committed.")
    } else {
        failed(error)
    }
}

impl Worktrees {
    fn hold(&self, path: &Path) -> Result<Busy<'_>, HostError> {
        let path = worktree::canonical_or_original(path);
        let mut busy = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        if !busy.insert(path.clone()) {
            return Err(failed("Something is already changing that worktree."));
        }
        Ok(Busy {
            worktrees: self,
            path,
        })
    }

    pub(crate) fn handle(&self, request: WorktreeRequest) -> Result<Reply, HostError> {
        self.handle_within(request, None)
    }

    /// Bot-safe worktree entrypoint: hard-refuses `force: true` on `worktree.remove`.
    pub(crate) fn handle_for_bot(
        &self,
        request: WorktreeRequest,
        writable: Option<&[PathBuf]>,
    ) -> Result<Reply, HostError> {
        if matches!(request, WorktreeRequest::Remove { force: true, .. }) {
            return Err(denied("Bots cannot force-remove git worktrees."));
        }
        self.handle_within(request, writable)
    }

    pub(crate) fn handle_within(
        &self,
        request: WorktreeRequest,
        writable: Option<&[PathBuf]>,
    ) -> Result<Reply, HostError> {
        match request {
            WorktreeRequest::List { repo } => {
                let repo = full_path(&repo, "repository")?;
                let found = repository_root(&repo)?;
                trusted(&found)?;
                listed(&found.repo_root).map(Reply::Worktrees)
            }
            WorktreeRequest::Add {
                repo,
                branch,
                new_branch,
                base,
                path,
            } => self
                .add(repo, branch, new_branch, base, path, writable)
                .map(Reply::Worktree),
            WorktreeRequest::Remove { path, force } => {
                self.remove(&path, force, writable).map(|()| Reply::Done)
            }
        }
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "checks that the new worktree's place is still free before the person's own git makes it"
    )]
    fn add(
        &self,
        repo: PathBuf,
        branch: Option<String>,
        new_branch: bool,
        base: Option<String>,
        path: Option<PathBuf>,
        writable: Option<&[PathBuf]>,
    ) -> Result<WorktreeInfo, HostError> {
        let repo = full_path(&repo, "repository")?;
        if let Some(branch) = &branch {
            plain_name(branch, "branch name")?;
        }
        if let Some(base) = &base {
            plain_name(base, "commit")?;
        }
        if new_branch && branch.is_none() {
            return Err(denied("a new branch needs a name"));
        }
        let found = repository_root(&repo)?;
        trusted(&found)?;
        let root = found.repo_root;
        let path = match path {
            Some(path) => full_path(&path, "worktree's folder")?,
            None => default_path(
                &root,
                branch.as_deref(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_nanos() as u64)
                    .unwrap_or(0),
            ),
        };
        prepare_repo_worktrees_dir(&root, &found.git_common_dir, &path)?;
        let confined = writable
            .map(|writable| confined::Confined::new(&path, writable))
            .transpose()?;
        let path = match &confined {
            Some(confined) => confined.for_git(),
            None => path,
        };
        if std::fs::symlink_metadata(&path).is_ok() {
            return Err(denied(format!("{} is already there", path.display())));
        }
        let _busy = self.hold(&path)?;
        let _write = CheckoutGuard::wait(&root, MOST_WAIT).map_err(failed)?;
        let pin = confined
            .as_ref()
            .map(|confined| confined.pin(true))
            .transpose()?;
        let command = match (&branch, new_branch) {
            (None, _) => detached_add_command(&root, &path, base.as_deref()),
            (Some(branch), true) => worktree::build_worktree_add_new_branch_command(
                &root,
                &path,
                branch,
                base.as_deref().unwrap_or("HEAD"),
                false,
            ),
            (Some(branch), false) => {
                worktree::build_worktree_add_existing_branch_command(&root, &path, branch, false)
            }
        };
        let ran = match &confined {
            Some(confined) => confined.run(&command),
            None => worktree::run_worktree_command(&command),
        };
        if let Err(error) = ran {
            if let Some(pin) = pin {
                pin.undo();
            }
            return Err(failed(error));
        }
        if let Some(confined) = &confined {
            if !confined.still_inside() {
                let remove = worktree::build_worktree_remove_command(&root, &path, true, false);
                let _ = confined.run(&remove);
                return Err(denied(format!(
                    "{} moved out of the folders this run may change",
                    path.display()
                )));
            }
        }
        let added = listed(&root)?
            .into_iter()
            .find(|entry| same_place(&entry.path, &path));
        added.ok_or_else(|| failed("Git added the worktree but doesn't list it"))
    }

    fn remove(
        &self,
        path: &Path,
        force: bool,
        writable: Option<&[PathBuf]>,
    ) -> Result<(), HostError> {
        let path = full_path(path, "worktree's folder")?;
        let confined = writable
            .map(|writable| confined::Confined::new(&path, writable))
            .transpose()?;
        let path = match &confined {
            Some(confined) => confined.for_git(),
            None => path,
        };
        let found = repository_root(&path)?;
        if !same_place(&found.repo_root, &path) {
            return Err(denied("pick the worktree's own folder"));
        }
        trusted(&found)?;
        if !found.is_linked_worktree {
            return Err(denied(
                "that is the repository's own folder, not one of its worktrees",
            ));
        }
        let entries = listed(&found.repo_root)?;
        let main = entries
            .iter()
            .find(|entry| entry.main)
            .map(|entry| {
                if entry.bare {
                    found.git_common_dir.clone()
                } else {
                    entry.path.clone()
                }
            })
            .unwrap_or_else(|| found.git_common_dir.clone());
        let _busy = self.hold(&path)?;
        // Let an action inside the worktree finish. Its own lock goes away with the folder.
        drop(CheckoutGuard::wait(&path, MOST_WAIT).map_err(failed)?);
        let _write = CheckoutGuard::wait(&main, MOST_WAIT).map_err(failed)?;
        #[cfg(windows)]
        if !force && worktree::checkout_has_dirty_files(&path, false).unwrap_or(false) {
            return Err(dirty_message(worktree::worktree_dirty_remove_message(
                &path,
            )));
        }
        let command = worktree::build_worktree_remove_command(&main, &path, force, false);
        match &confined {
            Some(confined) => {
                let _pin = confined.pin(false)?;
                confined.run(&command).map_err(dirty_message)
            }
            None => worktree::run_worktree_remove_command_with_recovery(
                &command, &main, &path, force, false,
            )
            .map_err(dirty_message),
        }
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "reads only what a folder the account linked is (folder, file, link) before handing the work to the person's own git"
)]
pub(crate) fn info(path: &Path) -> Result<Reply, HostError> {
    let path = full_path(path, "folder")?;
    if !path.is_dir() {
        return Err(HostError::NotFound(format!(
            "{} isn't a folder",
            path.display()
        )));
    }
    let Some(found) = git::git_worktree_info(&path) else {
        return Ok(Reply::Git(None));
    };
    trusted(&found)?;
    let (snapshot, _) = git::git_status_snapshot_for_cwd_with_demand(
        &path,
        None,
        GitStatusRefreshDemand {
            branch: true,
            ahead_behind: true,
        },
    );
    let repo_name = snapshot
        .space
        .as_ref()
        .map(|space| space.repo_name.clone())
        .unwrap_or_else(|| git::fallback_label_from_cwd(&found.repo_root));
    let (ahead, behind) = snapshot
        .ahead_behind
        .map(|(ahead, behind)| (Some(ahead as u32), Some(behind as u32)))
        .unwrap_or((None, None));
    Ok(Reply::Git(Some(GitInfo {
        repo_root: found.repo_root,
        repo_name,
        common_dir: found.git_common_dir,
        linked_worktree: found.is_linked_worktree,
        bare: found.is_bare,
        branch: snapshot.branch,
        ahead,
        behind,
    })))
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "tests build their fixtures in their own temporary folders"
)]
#[path = "git_tests.rs"]
mod tests;
