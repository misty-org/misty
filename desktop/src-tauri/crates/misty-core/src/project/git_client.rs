//! New branches, the list of remotes, and pushing.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::project::git::Repo;
use crate::project::path::{check_git_ref_arg, check_git_revision};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRemoteInfo {
    pub name: String,
    pub fetch_url: String,
    pub push_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitSubmoduleInfo {
    pub path: String,
    pub abs_path: String,
    pub commit: String,
    pub describe: Option<String>,
    pub status: String,
}

/// Lists Git submodules recursively inside `root`.
pub fn git_submodules_list(root: &Path) -> Result<Vec<GitSubmoduleInfo>, String> {
    let repo = Repo::read(root)?;
    let out = match repo
        .run()
        .args(["submodule", "status", "--recursive"])
        .run()
    {
        Ok(out) => out,
        Err(_) => return Ok(Vec::new()),
    };
    let mut list = Vec::new();
    for raw in out.lines() {
        let raw = raw.trim_end_matches('\r');
        if raw.len() < 42 {
            continue;
        }
        let prefix = raw.as_bytes()[0];
        let status = match prefix {
            b'-' => "uninitialized",
            b'+' => "modified",
            b'U' => "conflict",
            _ => "clean",
        }
        .to_owned();
        let rest = &raw[1..];
        let Some((commit, after_commit)) = rest.split_once(' ') else {
            continue;
        };
        if commit.len() < 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let (rel_path, describe) = if prefix != b'-' && after_commit.ends_with(')') {
            if let Some(open_idx) = after_commit.rfind(" (") {
                let path_part = &after_commit[..open_idx];
                let desc_part = &after_commit[open_idx + 2..after_commit.len() - 1];
                if !path_part.is_empty() {
                    (
                        path_part,
                        (!desc_part.is_empty()).then(|| desc_part.to_owned()),
                    )
                } else {
                    (after_commit, None)
                }
            } else {
                (after_commit, None)
            }
        } else {
            (after_commit, None)
        };
        if rel_path.is_empty()
            || Path::new(rel_path).is_absolute()
            || Path::new(rel_path)
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            continue;
        }
        let abs = root.join(rel_path);
        list.push(GitSubmoduleInfo {
            path: rel_path.to_owned(),
            abs_path: abs.to_string_lossy().into_owned(),
            commit: commit.to_owned(),
            describe,
            status,
        });
    }
    Ok(list)
}

pub fn git_branch_create(
    root: &Path,
    name: &str,
    start_point: Option<&str>,
    checkout: bool,
) -> Result<(), String> {
    let branch = check_git_ref_arg(name, "branch name")?;
    let start = start_point
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(check_git_revision)
        .transpose()?;
    // A start point named in full is the remote's branch itself, so follow it.
    let track = start
        .as_ref()
        .is_some_and(|rev| rev.starts_with("refs/remotes/"));
    let (repo, run_args): (Repo, &[&str]) = if checkout {
        (
            Repo::write_files(root)?,
            &[
                "switch",
                "--no-guess",
                "--no-overwrite-ignore",
                "--no-recurse-submodules",
            ],
        )
    } else {
        (Repo::write(root)?, &["branch"])
    };
    repo.run()
        .with_hooks()
        .args(run_args)
        .args(track.then_some("--track"))
        .args(checkout.then_some("-c"))
        .arg(&branch)
        .args(start.as_ref())
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(())
}

/// The remote to use when the person didn't pick one.
fn usual_remote(repo: &Repo) -> Result<String, String> {
    if let Some(name) = repo.ask(["config", "--get", "remote.pushDefault"]) {
        return Ok(name);
    }
    let names = repo
        .run()
        .arg("remote")
        .run()
        .map_err(|e| e.plain(None))?
        .lines();
    match names.as_slice() {
        [] => Err("Add a remote first.".into()),
        [only] => Ok(only.clone()),
        _ if names.iter().any(|name| name == "origin") => Ok("origin".into()),
        _ => Err("Choose which remote to use.".into()),
    }
}

/// The remotes, without a name or password someone put in an address.
pub fn git_remotes_list(root: &Path) -> Result<Vec<GitRemoteInfo>, String> {
    let repo = Repo::read(root)?;
    let out = repo
        .run()
        .args(["remote", "-v"])
        .run()
        .map_err(|e| e.plain(None))?;
    let mut map: std::collections::BTreeMap<String, (String, String)> = Default::default();
    for line in out.lines() {
        let mut parts = line.split_whitespace();
        let Some(name) = parts.next() else { continue };
        let Some(url) = parts.next() else { continue };
        let kind = parts.next().unwrap_or("");
        let entry = map.entry(name.to_owned()).or_default();
        if kind == "(fetch)" {
            entry.0 = crate::project::scrub::address(url);
        } else if kind == "(push)" {
            entry.1 = crate::project::scrub::address(url);
        }
    }
    Ok(map
        .into_iter()
        .map(|(name, (fetch_url, push_url))| GitRemoteInfo {
            name,
            fetch_url,
            push_url,
        })
        .collect())
}

/// Brings one branch of `origin` up to date here. No file and no branch of the person's own changes.
pub fn git_fetch_branch(root: &Path, branch: &str) -> Result<(), String> {
    let branch = check_git_ref_arg(branch, "Branch")?;
    Repo::write(root)?
        .run()
        .person_remote()
        .args(["fetch", "--no-tags", "--no-recurse-submodules", "origin"])
        .arg(format!("+refs/heads/{branch}:refs/remotes/origin/{branch}"))
        .run()
        .map(drop)
        .map_err(|error| error.plain(Some("origin")))
}

/// Pushes the open branch, with the person's own hooks.
pub fn git_push(root: &Path, set_upstream: bool) -> Result<(), String> {
    push_in(&Repo::write(root)?, set_upstream)
}

pub(crate) fn push_in(repo: &Repo, set_upstream: bool) -> Result<(), String> {
    if set_upstream {
        return publish(repo);
    }
    // Follow the person's own push settings, and publish a branch that has no upstream yet.
    match repo.run().person_remote().with_hooks().arg("push").run() {
        Ok(_) => Ok(()),
        Err(error)
            if error.stderr().contains("has no upstream branch")
                || error.stderr().contains("no upstream configured") =>
        {
            let remote = usual_remote(repo)?;
            repo.run()
                .person_remote()
                .with_hooks()
                .args(["push", "-u", &remote, "HEAD"])
                .run()
                .map_err(|e| e.push_error(&remote))?;
            Ok(())
        }
        Err(error) => Err(error.push_error("the remote")),
    }
}

/// Pushes the open branch and has it follow the remote's branch from then on.
fn publish(repo: &Repo) -> Result<(), String> {
    let local = repo.branch().ok_or("Switch to a branch before pushing.")?;
    let setting = |name: &str| repo.ask(["config", "--get", &format!("branch.{local}.{name}")]);
    let upstream = setting("remote");
    let remote = match setting("pushRemote")
        .or_else(|| repo.ask(["config", "--get", "remote.pushDefault"]))
    {
        Some(name) => name,
        None => upstream.clone().map_or_else(|| usual_remote(repo), Ok)?,
    };
    // The remote's branch can have another name, but only on the remote it tracks.
    let branch = (upstream.as_ref() == Some(&remote))
        .then(|| setting("merge"))
        .flatten()
        .and_then(|name| name.strip_prefix("refs/heads/").map(str::to_owned))
        .unwrap_or_else(|| local.clone());
    repo.run()
        .person_remote()
        .with_hooks()
        .args([
            "push",
            "--set-upstream",
            &remote,
            &format!("refs/heads/{local}:refs/heads/{branch}"),
        ])
        .run()
        .map_err(|e| e.push_error(&remote))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::test_repo::TestRepo;

    #[test]
    fn a_first_push_publishes_the_branch_and_never_replaces_the_remotes_work() {
        let bare = tempfile::tempdir().unwrap();
        let remote = bare.path().to_str().unwrap();
        let mine = TestRepo::new();
        mine.git(&["init", "-q", "--bare", "-b", "main", remote]);
        assert!(git_push(mine.path(), false).is_err());
        mine.git(&["remote", "add", "origin", remote]);
        assert_eq!(git_remotes_list(mine.path()).unwrap()[0].name, "origin");
        git_push(mine.path(), false).unwrap();
        assert_eq!(
            mine.git(&["rev-parse", "@{upstream}"]),
            mine.git(&["rev-parse", "HEAD"])
        );

        git_branch_create(mine.path(), "feature/work", None, true).unwrap();
        mine.commit("work.txt", "w\n", "work");
        git_push(mine.path(), true).unwrap();
        assert_eq!(
            mine.git(&["rev-parse", "origin/feature/work"]),
            mine.git(&["rev-parse", "HEAD"])
        );
        mine.git(&["commit", "-q", "--amend", "-m", "amended"]);
        assert!(git_push(mine.path(), false).is_err());
        assert!(git_push(mine.path(), true).is_err());
    }
}
