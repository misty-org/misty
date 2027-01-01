// No arbitrary revision expressions, refspecs, force switches, remote fetches or worktree paths
// cross the IPC boundary.
use super::write_guard::CheckoutWrite;
use misty_core::project::{
    git::{with_trusted_programs, Repo},
    git_client::git_branch_create,
    git_ops::{git_branches, git_switch_branch},
};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchCatalog {
    current: Option<String>,
    upstream: Option<String>,
    head: String,
    branches: Vec<Branch>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Branch {
    name: String,
    local_name: String,
    oid: String,
    remote: bool,
    occupied: bool,
    committed_at: Option<i64>,
}

#[derive(Deserialize, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Local,
    Remote,
    New,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BranchChange {
    kind: Kind,
    name: String,
    current: Option<String>,
    head: String,
    target_oid: Option<String>,
}

fn read(root: &Path) -> Result<BranchCatalog, String> {
    let repo = Repo::read(root).map_err(|_| "Choose a Git checkout.")?;
    if !repo.prefix.is_empty() || repo.top.canonicalize().ok() != root.canonicalize().ok() {
        return Err("Open the repository root to switch branches.".into());
    }
    if repo.head().is_none() {
        return Err("Create a commit before switching branches.".into());
    }
    // Return occupancy only. A worktree outside this grant stays private.
    let live = git_branches(root)?;
    Ok(BranchCatalog {
        current: live.current,
        upstream: live.upstream_ref,
        head: live.head,
        branches: live
            .branches
            .into_iter()
            .map(|branch| Branch {
                name: branch.name,
                local_name: branch.local_name,
                oid: branch.oid,
                remote: branch.remote,
                occupied: branch.occupied,
                committed_at: branch.committed_at,
            })
            .collect(),
    })
}

pub(super) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name != "@"
        && name != "HEAD"
        && !name.contains(['\0', '\u{fffd}'])
        && git2::Reference::is_valid_name(&format!("refs/heads/{name}"))
}

fn switch(root: &Path, change: BranchChange) -> Result<(), String> {
    let guard = CheckoutWrite::acquire(root)?;
    if !valid_name(&change.name) {
        return Err("Choose a valid branch name.".into());
    }
    let live = read(root)?;
    if live.current != change.current || live.head != change.head {
        return Err("The checkout changed. Reopen the branch picker.".into());
    }
    let act =
        |work: &dyn Fn() -> Result<(), String>| guard.share(|| with_trusted_programs(|| work()));
    if change.kind == Kind::New {
        if change.target_oid.is_some()
            || live
                .branches
                .iter()
                .any(|branch| branch.local_name == change.name)
        {
            return Err("A branch with that name already exists.".into());
        }
        return act(&|| git_switch_branch(root, &change.name, true));
    }
    let remote = change.kind == Kind::Remote;
    let branch = live
        .branches
        .iter()
        .find(|branch| branch.name == change.name && branch.remote == remote)
        .ok_or("That branch is no longer available.")?;
    if change.target_oid.as_ref() != Some(&branch.oid) {
        return Err("The branch changed. Review it again.".into());
    }
    if branch.occupied {
        return Err("That branch is open in another worktree.".into());
    }
    if !remote {
        return act(&|| git_switch_branch(root, &branch.name, false));
    }
    if !valid_name(&branch.local_name)
        || live
            .branches
            .iter()
            .any(|other| !other.remote && other.name == branch.local_name)
    {
        return Err("Choose the existing local branch instead.".into());
    }
    let start = format!("refs/remotes/{}", branch.name);
    act(&|| git_branch_create(root, &branch.local_name, Some(&start), true))
}

#[tauri::command]
pub async fn repo_git_branches<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    folder: String,
) -> Result<BranchCatalog, String> {
    let root = crate::project::workspace_folder(&webview, &account, &folder).await?;
    tokio::task::spawn_blocking(move || read(&root))
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_switch_branch<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    folder: String,
    change: BranchChange,
) -> Result<(), String> {
    let root = crate::project::workspace_folder(&webview, &account, &folder).await?;
    tokio::task::spawn_blocking(move || switch(&root, change))
        .await
        .map_err(|err| err.to_string())?
}

#[cfg(test)]
mod tests {
    use super::super::forge::run_cli;
    use super::*;

    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        run_cli("git", &["init", "--quiet", "-b", "trunk"], root).unwrap();
        run_cli("git", &["config", "core.hooksPath", ".git/no-hooks"], root).unwrap();
        run_cli(
            "git",
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgSign=false",
                "commit",
                "--allow-empty",
                "-m",
                "initial",
            ],
            root,
        )
        .unwrap();
        dir
    }

    fn target(root: &Path, kind: Kind, name: &str) -> BranchChange {
        let snapshot = read(root).unwrap();
        let target_oid = snapshot
            .branches
            .iter()
            .find(|b| b.name == name)
            .map(|b| b.oid.clone());
        BranchChange {
            kind,
            name: name.to_owned(),
            head: snapshot.head,
            current: snapshot.current,
            target_oid,
        }
    }

    #[test]
    fn reads_the_current_branches_differently_named_tracking_ref_offline() {
        let dir = fixture();
        let root = dir.path();
        assert_eq!(read(root).unwrap().upstream, None);
        run_cli("git", &["remote", "add", "fork", "./unreachable"], root).unwrap();
        run_cli(
            "git",
            &["update-ref", "refs/remotes/fork/release", "HEAD"],
            root,
        )
        .unwrap();
        run_cli("git", &["branch", "--set-upstream-to=fork/release"], root).unwrap();
        let catalog = read(root).unwrap();
        assert_eq!(catalog.current.as_deref(), Some("trunk"));
        assert_eq!(
            catalog.upstream.as_deref(),
            Some("refs/remotes/fork/release")
        );
        run_cli("git", &["switch", "--detach", "HEAD"], root).unwrap();
        assert_eq!(read(root).unwrap().upstream, None);
    }

    #[test]
    fn creates_switches_and_tracks_only_reviewed_local_refs() {
        let dir = fixture();
        let root = dir.path();
        let stale = target(root, Kind::New, "late");
        std::fs::write(root.join("unsaved.txt"), "keep me").unwrap();
        switch(root, target(root, Kind::New, "feature/hello")).unwrap();
        assert_eq!(
            read(root).unwrap().current.as_deref(),
            Some("feature/hello")
        );
        assert!(switch(root, stale).is_err());
        let mut changed = target(root, Kind::Local, "trunk");
        changed.target_oid = Some("different".into());
        assert!(switch(root, changed).is_err());
        switch(root, target(root, Kind::Local, "trunk")).unwrap();
        run_cli("git", &["remote", "add", "origin", "./unreachable"], root).unwrap();
        run_cli(
            "git",
            &["update-ref", "refs/remotes/origin/topic/remote", "HEAD"],
            root,
        )
        .unwrap();
        switch(root, target(root, Kind::Remote, "origin/topic/remote")).unwrap();
        assert_eq!(read(root).unwrap().current.as_deref(), Some("topic/remote"));
        assert_eq!(
            run_cli("git", &["config", "branch.topic/remote.merge"], root)
                .unwrap()
                .trim(),
            "refs/heads/topic/remote"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("unsaved.txt")).unwrap(),
            "keep me"
        );
    }

    #[test]
    fn protects_occupied_worktrees_and_hides_their_paths() {
        let dir = fixture();
        let other = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = other.path().join("other checkout");
        run_cli(
            "git",
            &[
                "worktree",
                "add",
                "--quiet",
                "-b",
                "occupied",
                path.to_str().unwrap(),
                "HEAD",
            ],
            root,
        )
        .unwrap();
        let snapshot = read(root).unwrap();
        assert!(snapshot
            .branches
            .iter()
            .any(|b| b.name == "occupied" && b.occupied));
        assert!(!serde_json::to_string(&snapshot)
            .unwrap()
            .contains("other checkout"));
        assert!(switch(root, target(root, Kind::Local, "occupied")).is_err());
        for name in [
            "",
            "HEAD",
            "-f",
            "@{-1}",
            "one..two",
            "bad name",
            "name\0other",
            "user:feature",
        ] {
            assert!(!valid_name(name));
        }
        std::fs::create_dir(root.join("nested")).unwrap();
        assert!(read(&root.join("nested")).is_err());
    }
}
