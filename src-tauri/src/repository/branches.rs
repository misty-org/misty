// Orca's branch picker on the same linked checkout and write guard as
// workspace files and T3 Git. No arbitrary revision expressions, refspecs,
// force switches, remote fetches or worktree paths cross the IPC boundary.
use super::{forge::run_cli, write_guard::CheckoutWrite};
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
    let repo = git2::Repository::open(root).map_err(|_| "Choose a Git checkout.")?;
    let workdir = repo.workdir().and_then(|p| p.canonicalize().ok());
    if workdir.is_none() || workdir != root.canonicalize().ok() {
        return Err("Open the repository root to switch branches.".into());
    }
    let head = repo
        .head()
        .map_err(|_| "Create a commit before switching branches.")?;
    let current = head
        .is_branch()
        .then(|| head.shorthand().map(str::to_owned))
        .flatten();
    let head = head
        .peel_to_commit()
        .map_err(|e| e.to_string())?
        .id()
        .to_string();
    let remotes = run_cli("git", &["remote"], root)?;
    // Return occupancy only. A worktree outside this grant stays private.
    let refs = run_cli("git", &[
        "for-each-ref", "--sort=-committerdate",
        "--format=%(refname)%00%(objectname)%00%(committerdate:unix)%00%(if)%(worktreepath)%(then)1%(end)%00%(symref)%00%(upstream)",
        "refs/heads/", "refs/remotes/",
    ], root)?;
    let mut branches = Vec::new();
    let mut upstream = None;
    for row in refs.lines() {
        let mut fields = row.split('\0');
        let (Some(reference), Some(oid), Some(date), Some(used), Some("")) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            continue;
        };
        let (name, local_name, remote) = if let Some(name) = reference.strip_prefix("refs/heads/") {
            (name, name, false)
        } else if let Some(name) = reference.strip_prefix("refs/remotes/") {
            let Some(local) = remotes
                .lines()
                .filter_map(|remote| name.strip_prefix(remote)?.strip_prefix('/'))
                .min_by_key(|value| value.len())
            else {
                continue;
            };
            (name, local, true)
        } else {
            continue;
        };
        if name.contains('\u{fffd}') {
            continue;
        }
        // Only the checked-out branch can supply the initial worktree base.
        // Never fetch or expose another checkout's path or remote URL.
        if !remote && current.as_deref() == Some(name) {
            upstream = fields
                .next()
                .filter(|value| value.starts_with("refs/remotes/") && !value.contains('\u{fffd}'))
                .map(str::to_owned);
        }
        branches.push(Branch {
            name: name.into(),
            local_name: local_name.into(),
            remote,
            oid: oid.into(),
            committed_at: date.parse().ok(),
            occupied: !remote && used == "1" && current.as_deref() != Some(name),
        });
    }
    Ok(BranchCatalog {
        current,
        upstream,
        head,
        branches,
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
    let _guard = CheckoutWrite::acquire(root)?;
    if !valid_name(&change.name) {
        return Err("Choose a valid branch name.".into());
    }
    let live = read(root)?;
    if live.current != change.current || live.head != change.head {
        return Err("The checkout changed. Reopen the branch picker.".into());
    }
    let mut args = vec![
        "switch",
        "--no-guess",
        "--no-overwrite-ignore",
        "--no-recurse-submodules",
    ];
    let full_name;
    if change.kind == Kind::New {
        if change.target_oid.is_some()
            || live
                .branches
                .iter()
                .any(|branch| branch.local_name == change.name)
        {
            return Err("A branch with that name already exists.".into());
        }
        args.extend(["-c", change.name.as_str()]);
    } else {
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
        if remote {
            if !valid_name(&branch.local_name)
                || live
                    .branches
                    .iter()
                    .any(|other| !other.remote && other.name == branch.local_name)
            {
                return Err("Choose the existing local branch instead.".into());
            }
            full_name = format!("refs/remotes/{}", branch.name);
            args.extend(["--track", "-c", &branch.local_name, &full_name]);
        } else {
            args.extend(["--", &branch.name]);
        }
    }
    run_cli("git", &args, root).map(|_| ())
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
