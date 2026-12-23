use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::git::{nul_list, Repo, LONG};
use crate::git_ops::{base_tree, DIFF_FLAGS};
use crate::git_recovery::{
    self as recovery, record, record_on, GitRecoveryPoint, SavedStash, Undo,
};
use crate::path::{check_git_ref_arg, check_git_rel_path, check_git_revision};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStashEntry {
    pub index: u32,
    pub oid: String,
    pub message: String,
    pub date_iso: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitTagInfo {
    pub name: String,
    pub oid: String,
    pub target_oid: String,
    pub annotated: bool,
    pub message: String,
    pub date_iso: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRemoteInfo {
    pub name: String,
    pub fetch_url: String,
    pub push_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitMutationResult {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery_point: Option<GitRecoveryPoint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(default)]
    pub conflicted_files: Vec<String>,
    /// Git waits for the person to resolve something, then continue or stop.
    #[serde(default)]
    pub paused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitFileDiffDetail {
    pub path: String,
    /// Where the opened folder sits inside the repository.
    #[serde(default)]
    pub prefix: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub patch: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitFileChange {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_path: Option<String>,
    pub status: String,
    pub added: u32,
    pub removed: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitDetail {
    pub sha: String,
    pub short_sha: String,
    pub subject: String,
    pub author: String,
    pub date_iso: String,
    pub parent_ids: Vec<String>,
    pub decorations: String,
    pub body: String,
    pub patch: String,
    /// Where the opened folder sits inside the repository.
    #[serde(default)]
    pub prefix: String,
    pub files: Vec<GitCommitFileChange>,
}

fn check_remote_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.contains('\0')
        || trimmed.contains('\n')
        || trimmed.contains('\r')
    {
        return Err("Invalid remote URL.".into());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("ext::") || lower.starts_with("fd::") {
        return Err("That remote URL protocol isn't allowed.".into());
    }
    Ok(trimmed.to_owned())
}

pub fn git_stash_list(root: &Path) -> Result<Vec<GitStashEntry>, String> {
    let repo = Repo::read(root)?;
    let out = repo
        .run()
        .args(["stash", "list", "--pretty=format:%H%x00%gs%x00%aI"])
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(out
        .lines()
        .iter()
        .enumerate()
        .filter_map(|(index, line)| {
            let mut parts = line.split('\0');
            Some(GitStashEntry {
                index: index as u32,
                oid: parts.next()?.to_owned(),
                message: parts.next()?.to_owned(),
                date_iso: parts.next()?.to_owned(),
            })
        })
        .collect())
}

fn done(
    repo: &Repo,
    outcome: impl Into<String>,
    point: Option<GitRecoveryPoint>,
) -> GitMutationResult {
    GitMutationResult {
        sha: repo.head(),
        recovery_point: point,
        outcome: Some(outcome.into()),
        ..Default::default()
    }
}

pub fn git_stash_save(
    root: &Path,
    message: Option<&str>,
    include_untracked: bool,
) -> Result<GitMutationResult, String> {
    let repo = Repo::write_files(root)?;
    let before = repo.oid("refs/stash");
    let mut run = repo.run().timeout(LONG).args(["stash", "push"]);
    if include_untracked {
        run = run.arg("--include-untracked");
    }
    if let Some(msg) = message.map(str::trim).filter(|m| !m.is_empty()) {
        run = run.args(["-m", msg]);
    }
    run.run().map_err(|e| e.plain(None))?;
    if repo.oid("refs/stash") == before {
        return Err("There are no changes to stash.".into());
    }
    Ok(done(&repo, "Stashed your changes.", None))
}

/// Finds a stash by its place in the list, and checks it is still the one the person picked.
fn find_stash(repo: &Repo, index: u32, oid: Option<&str>) -> Result<(String, SavedStash), String> {
    let spec = format!("stash@{{{index}}}");
    let here = repo
        .oid(&spec)
        .ok_or("That stash isn't in the list any more. Refresh it.")?;
    if oid.is_some_and(|oid| oid != here) {
        return Err("The stash list changed. Refresh it and pick the stash again.".into());
    }
    let message = repo
        .ask(["log", "-g", "-1", "--format=%gs", &spec])
        .unwrap_or_else(|| "Stash".into());
    Ok((spec, SavedStash { oid: here, message }))
}

pub fn git_stash_apply(
    root: &Path,
    index: u32,
    oid: Option<&str>,
    pop: bool,
) -> Result<GitMutationResult, String> {
    let repo = Repo::write_files(root)?;
    let (spec, stash) = find_stash(&repo, index, oid)?;
    let verb = if pop { "Pop" } else { "Apply" };
    let mut result = record(
        &repo,
        &format!("{verb} stash: {}", stash.message),
        None,
        || {
            // Apply first, so a stash with conflicts stays in the list.
            let applied = repo
                .run()
                .timeout(LONG)
                .args(["stash", "apply", "--index", &stash.oid])
                .run()
                .or_else(|error| {
                    if repo.conflicts().is_empty() && error.stderr().contains("index") {
                        repo.run()
                            .timeout(LONG)
                            .args(["stash", "apply", &stash.oid])
                            .run()
                    } else {
                        Err(error)
                    }
                });
            if let Err(error) = applied {
                let conflicts = repo.conflicts();
                if conflicts.is_empty() {
                    return Err(error.plain(None));
                }
                return Ok(GitMutationResult {
                    conflicted_files: conflicts,
                    ..done(&repo, "conflicts", None)
                });
            }
            if pop {
                repo.run()
                    .args(["stash", "drop", "-q", &spec])
                    .run()
                    .map_err(|e| e.plain(None))?;
            }
            Ok(done(&repo, if pop { "pop" } else { "apply" }, None))
        },
    )?;
    if let (true, Some(point)) = (
        pop && result.conflicted_files.is_empty(),
        &result.recovery_point,
    ) {
        result.recovery_point = Some(recovery::with_stash(&repo, point.clone(), stash)?);
    }
    Ok(result)
}

pub fn git_stash_drop(
    root: &Path,
    index: u32,
    oid: Option<&str>,
) -> Result<GitMutationResult, String> {
    let repo = Repo::write(root)?;
    let (spec, stash) = find_stash(&repo, index, oid)?;
    let action = format!("Drop stash: {}", stash.message);
    remove(
        &repo,
        &action,
        Undo::DroppedStash { stash },
        &["stash", "drop", "-q", &spec],
        "dropped",
    )
}

/// Runs a command that removes something, with a point that can bring it back.
fn remove(
    repo: &Repo,
    action: &str,
    undo: Undo,
    args: &[&str],
    outcome: &str,
) -> Result<GitMutationResult, String> {
    let point = recovery::save(repo, action, undo)?;
    match repo.run().args(args).run() {
        Ok(_) => Ok(done(repo, outcome, Some(point))),
        Err(error) => {
            recovery::forget(repo, &point.id);
            Err(error.plain(None))
        }
    }
}

pub fn git_commit_amend(
    root: &Path,
    message: Option<&str>,
    stage_all: bool,
) -> Result<GitMutationResult, String> {
    let repo = Repo::write_files(root)?;
    repo.ensure_idle()?;
    record(&repo, "Amend last commit", None, || {
        let staged = repo.ask(["write-tree"]);
        if stage_all {
            repo.run()
                .timeout(LONG)
                .args(["add", "-u"])
                .run()
                .map_err(|e| e.plain(None))?;
        }
        let run = repo.run().with_hooks().args(["commit", "--amend"]);
        let run = match message.map(str::trim).filter(|m| !m.is_empty()) {
            Some(msg) => run.args(["-m", msg]),
            None => run.arg("--no-edit"),
        };
        if let Err(error) = run.run() {
            if let (true, Some(tree)) = (stage_all, &staged) {
                let _ = repo.run().args(["read-tree", tree]).run();
            }
            return Err(error.detail());
        }
        Ok(done(&repo, "amended", None))
    })
}

pub fn git_fetch(root: &Path, remote: Option<&str>, prune: bool) -> Result<(), String> {
    let repo = Repo::write(root)?;
    let mut run = repo.run().person_remote().arg("fetch");
    if prune {
        run = run.arg("--prune");
    }
    if let Some(rem) = remote.map(str::trim).filter(|s| !s.is_empty()) {
        run = run.arg(check_git_ref_arg(rem, "remote")?);
    } else {
        run = run.arg("--all");
    }
    run.run().map_err(|e| e.plain(remote))?;
    Ok(())
}

/// How to combine two branches.
#[derive(Debug, Clone, Copy, Default)]
pub struct MergeOptions<'a> {
    /// The branch that receives the merge. The open one when missing.
    pub into: Option<&'a str>,
    pub no_ff: bool,
    pub squash: bool,
}

pub fn git_merge(
    root: &Path,
    source: &str,
    options: MergeOptions<'_>,
) -> Result<GitMutationResult, String> {
    let repo = Repo::write_files(root)?;
    let src = check_git_ref_arg(source, "branch or commit")?;
    let into = options
        .into
        .map(|name| check_git_ref_arg(name, "branch name"))
        .transpose()?;
    // Pin the source, because opening another branch changes what HEAD means.
    let incoming = repo
        .oid(&format!("{src}^{{commit}}"))
        .ok_or_else(|| format!("There is no branch or commit named {src}."))?;
    let place = into.clone().or_else(|| repo.branch());
    let action = match &place {
        Some(name) => format!("Merge {src} into {name}"),
        None => format!("Merge {src}"),
    };
    let result = record_on(&repo, into.as_deref(), &action, || {
        let before = repo.head();
        let mut run = repo
            .run()
            .with_hooks()
            .env("GIT_EDITOR", "true")
            .arg("merge");
        if options.squash {
            run = run.arg("--squash");
        } else {
            if options.no_ff {
                run = run.arg("--no-ff");
            }
            // Name the branch rather than the pinned commit in the message.
            run = run.args(["-m", &action]);
        }
        if let Err(error) = run.arg(&incoming).run() {
            let unmerged = repo.conflicts();
            if unmerged.is_empty() {
                if repo.has("MERGE_HEAD") {
                    let _ = repo.run().args(["merge", "--abort"]).run();
                }
                return Err(error.detail_or_plain());
            }
            return Ok(GitMutationResult {
                conflicted_files: unmerged,
                paused: repo.has("MERGE_HEAD"),
                ..done(&repo, "conflicts", None)
            });
        }
        let head = repo.head();
        let outcome = if options.squash {
            "squashed"
        } else if head == before {
            "upToDate"
        } else if head.as_deref() == Some(incoming.as_str()) {
            "fastForward"
        } else {
            "merged"
        };
        Ok(done(&repo, outcome, None))
    })?;
    if result.outcome.as_deref() == Some("upToDate") {
        if let Some(point) = &result.recovery_point {
            recovery::forget(&repo, &point.id);
        }
        return Ok(GitMutationResult {
            recovery_point: None,
            ..result
        });
    }
    Ok(result)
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

pub fn git_branch_rename(
    root: &Path,
    old_name: &str,
    new_name: &str,
) -> Result<GitMutationResult, String> {
    let repo = Repo::write(root)?;
    let old = check_git_ref_arg(old_name, "branch name")?;
    let new = check_git_ref_arg(new_name, "new branch name")?;
    remove(
        &repo,
        &format!("Rename branch {old} to {new}"),
        Undo::RenamedBranch {
            from: old.clone(),
            to: new.clone(),
        },
        &["branch", "-m", "--", &old, &new],
        "renamed",
    )
}

/// The repository's own settings whose names pass a check.
fn settings(repo: &Repo, wanted: impl Fn(&str, &str) -> bool) -> Vec<(String, String)> {
    repo.run()
        .args(["config", "--local", "--list", "-z"])
        .run()
        .map(|out| nul_list(&out.raw()))
        .unwrap_or_default()
        .iter()
        .filter_map(|entry| entry.split_once('\n'))
        .filter(|(key, value)| wanted(key, value))
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

pub fn git_branch_delete(
    root: &Path,
    name: &str,
    force: bool,
) -> Result<GitMutationResult, String> {
    let repo = Repo::write(root)?;
    let branch = check_git_ref_arg(name, "branch name")?;
    let oid = repo
        .oid(&format!("refs/heads/{branch}"))
        .ok_or_else(|| format!("There is no branch named {branch}."))?;
    let section = format!("branch.{branch}.");
    let undo = Undo::DeletedBranch {
        name: branch.clone(),
        oid,
        settings: settings(&repo, |key, _| {
            key.strip_prefix(&section)
                .is_some_and(|rest| !rest.contains('.'))
        }),
    };
    remove(
        &repo,
        &format!("Delete branch {branch}"),
        undo,
        &["branch", if force { "-D" } else { "-d" }, "--", &branch],
        "deleted",
    )
}

pub fn git_tags_list(root: &Path) -> Result<Vec<GitTagInfo>, String> {
    let repo = Repo::read(root)?;
    let out = repo
        .run()
        .args([
            "for-each-ref",
            "--sort=-creatordate",
            "--format=%(refname:short)%09%(objectname)%09%(*objectname)%09%(objecttype)%09%(creatordate:iso-strict)%09%(contents:subject)",
            "refs/tags",
        ])
        .run()
        .map_err(|e| e.plain(None))?;
    let mut tags = Vec::new();
    for line in out.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 6 {
            continue;
        }
        let oid = parts[1].to_owned();
        let target_oid = if parts[2].is_empty() {
            oid.clone()
        } else {
            parts[2].to_owned()
        };
        tags.push(GitTagInfo {
            name: parts[0].to_owned(),
            oid,
            target_oid,
            annotated: parts[3] == "tag",
            date_iso: parts[4].to_owned(),
            message: parts[5].to_owned(),
        });
    }
    Ok(tags)
}

pub fn git_tag_create(
    root: &Path,
    name: &str,
    target: Option<&str>,
    message: Option<&str>,
) -> Result<(), String> {
    let repo = Repo::write(root)?;
    let tag = check_git_ref_arg(name, "tag name")?;
    let mut run = repo.run().arg("tag");
    if let Some(msg) = message.map(str::trim).filter(|m| !m.is_empty()) {
        run = run.args(["-a", &tag, "-m", msg]);
    } else {
        run = run.arg(&tag);
    }
    if let Some(rev) = target.map(str::trim).filter(|s| !s.is_empty()) {
        run = run.arg(check_git_revision(rev)?);
    }
    run.run().map_err(|e| e.plain(None))?;
    Ok(())
}

pub fn git_tag_delete(root: &Path, name: &str) -> Result<GitMutationResult, String> {
    let repo = Repo::write(root)?;
    let tag = check_git_ref_arg(name, "tag name")?;
    let oid = repo
        .oid(&format!("refs/tags/{tag}"))
        .ok_or_else(|| format!("There is no tag named {tag}."))?;
    let undo = Undo::DeletedTag {
        name: tag.clone(),
        oid,
    };
    remove(
        &repo,
        &format!("Delete tag {tag}"),
        undo,
        &["tag", "-d", &tag],
        "deleted",
    )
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

pub fn git_tag_push(
    root: &Path,
    name: &str,
    remote: Option<&str>,
) -> Result<GitMutationResult, String> {
    let repo = Repo::write(root)?;
    let tag = check_git_ref_arg(name, "tag name")?;
    let remote = match remote.map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) => check_git_ref_arg(name, "remote")?,
        None => usual_remote(&repo)?,
    };
    repo.run()
        .person_remote()
        .with_hooks()
        .args(["push", &remote, &format!("refs/tags/{tag}:refs/tags/{tag}")])
        .run()
        .map_err(|e| {
            if e.stderr().contains("already exists") {
                format!("{remote} already has a different tag named {tag}.")
            } else {
                e.plain(Some(&remote))
            }
        })?;
    Ok(done(&repo, format!("Pushed tag {tag} to {remote}."), None))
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
            entry.0 = crate::scrub::address(url);
        } else if kind == "(push)" {
            entry.1 = crate::scrub::address(url);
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

pub fn git_remote_add(root: &Path, name: &str, url: &str) -> Result<(), String> {
    let repo = Repo::write(root)?;
    let rem = check_git_ref_arg(name, "remote name")?;
    let safe_url = check_remote_url(url)?;
    repo.run()
        .args(["remote", "add", "--", &rem, &safe_url])
        .run()
        .map_err(|e| e.plain(Some(&rem)))?;
    Ok(())
}

pub fn git_remote_rename(root: &Path, old_name: &str, new_name: &str) -> Result<(), String> {
    let repo = Repo::write(root)?;
    let old = check_git_ref_arg(old_name, "remote name")?;
    let new = check_git_ref_arg(new_name, "new remote name")?;
    repo.run()
        .args(["remote", "rename", &old, &new])
        .run()
        .map_err(|e| e.plain(Some(&old)))?;
    Ok(())
}

pub fn git_remote_remove(root: &Path, name: &str) -> Result<GitMutationResult, String> {
    let repo = Repo::write(root)?;
    let rem = check_git_ref_arg(name, "remote name")?;
    let section = format!("remote.{rem}.");
    // Removing a remote also clears which branches tracked it.
    let all = settings(&repo, |key, _| {
        key.starts_with("branch.") || key.starts_with(&section)
    });
    let tracking: Vec<String> = all
        .iter()
        .filter(|(key, value)| key.ends_with(".remote") && *value == rem)
        .map(|(key, _)| key.trim_end_matches("remote").to_owned())
        .collect();
    let undo = Undo::RemovedRemote {
        name: rem.clone(),
        settings: all
            .into_iter()
            .filter(|(key, value)| {
                key.starts_with(&section)
                    || (key.ends_with(".pushremote") && *value == rem)
                    || tracking.iter().any(|branch| {
                        key.strip_prefix(branch.as_str())
                            .is_some_and(|rest| matches!(rest, "remote" | "merge"))
                    })
            })
            .collect(),
    };
    remove(
        &repo,
        &format!("Remove remote {rem}"),
        undo,
        &["remote", "remove", &rem],
        "removed",
    )
}

/// Where the open branch, or a named one, goes on a remote.
#[derive(Debug, Clone)]
pub(crate) struct PushTarget {
    pub local: String,
    pub remote: String,
    pub branch: String,
    /// The remote's commit as this checkout last saw it. Empty when it has never seen the branch.
    pub seen: String,
}

pub(crate) fn push_target(
    repo: &Repo,
    remote: Option<&str>,
    branch: Option<&str>,
) -> Result<PushTarget, String> {
    let picked = |value: Option<&str>, label: &str| -> Result<Option<String>, String> {
        value
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(|text| check_git_ref_arg(text, label))
            .transpose()
    };
    let local = match picked(branch, "branch")? {
        Some(name) => name,
        None => repo.branch().ok_or("Switch to a branch before pushing.")?,
    };
    let setting = |name: &str| repo.ask(["config", "--get", &format!("branch.{local}.{name}")]);
    let upstream = setting("remote");
    let remote = match picked(remote, "remote")? {
        Some(name) => name,
        None => match setting("pushRemote")
            .or_else(|| repo.ask(["config", "--get", "remote.pushDefault"]))
        {
            Some(name) => name,
            None => upstream.clone().map_or_else(|| usual_remote(repo), Ok)?,
        },
    };
    // The remote's branch can have another name, but only on the remote it tracks.
    let branch = (upstream.as_ref() == Some(&remote))
        .then(|| setting("merge"))
        .flatten()
        .and_then(|name| name.strip_prefix("refs/heads/").map(str::to_owned))
        .unwrap_or_else(|| local.clone());
    Ok(PushTarget {
        seen: repo
            .oid(&format!("refs/remotes/{remote}/{branch}"))
            .unwrap_or_default(),
        local,
        remote,
        branch,
    })
}

/// How to push.
#[derive(Debug, Clone, Copy, Default)]
pub struct PushOptions<'a> {
    pub remote: Option<&'a str>,
    pub branch: Option<&'a str>,
    /// Replace the remote's history. Needs `expected`.
    pub force: bool,
    /// The remote's commit the person saw in the preview. The push stops if it is another one.
    pub expected: Option<&'a str>,
    pub set_upstream: bool,
}

/// Pushes a branch, with the person's own hooks.
pub fn git_push(root: &Path, options: PushOptions<'_>) -> Result<GitMutationResult, String> {
    push_in(&Repo::write(root)?, options)
}

pub(crate) fn push_in(repo: &Repo, options: PushOptions<'_>) -> Result<GitMutationResult, String> {
    if options.force {
        return force_push(repo, &options);
    }
    if options.remote.is_none() && options.branch.is_none() && !options.set_upstream {
        // Follow the person's own push settings, and publish a branch that has no upstream yet.
        let pushed = repo.run().person_remote().with_hooks().arg("push").run();
        return match pushed {
            Ok(_) => Ok(done(repo, "pushed", None)),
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
                Ok(done(repo, "pushed", None))
            }
            Err(error) => Err(error.push_error("the remote")),
        };
    }
    let target = push_target(repo, options.remote, options.branch)?;
    let mut run = repo.run().person_remote().with_hooks().arg("push");
    if options.set_upstream {
        run = run.arg("--set-upstream");
    }
    run.args([
        &target.remote,
        &format!("refs/heads/{}:refs/heads/{}", target.local, target.branch),
    ])
    .run()
    .map_err(|e| e.push_error(&target.remote))?;
    Ok(done(repo, "pushed", None))
}

fn force_push(repo: &Repo, options: &PushOptions<'_>) -> Result<GitMutationResult, String> {
    let expected = options
        .expected
        .ok_or("Review what a force push replaces before running it.")?;
    if !expected.is_empty() {
        check_git_revision(expected)?;
    }
    let target = push_target(repo, options.remote, options.branch)?;
    let after = repo
        .oid(&format!("refs/heads/{}", target.local))
        .ok_or_else(|| format!("There is no branch named {}.", target.local))?;
    let point = recovery::save(
        repo,
        &format!("Force push {} to {}", target.branch, target.remote),
        Undo::ForcePush {
            remote: target.remote.clone(),
            branch: target.branch.clone(),
            before: expected.to_owned(),
            after: after.clone(),
        },
    )?;
    let mut run = repo
        .run()
        .person_remote()
        .with_hooks()
        .arg("push")
        .arg(format!(
            "--force-with-lease=refs/heads/{}:{expected}",
            target.branch
        ));
    if options.set_upstream {
        run = run.arg("--set-upstream");
    }
    let pushed = run
        .args([
            &target.remote,
            &format!("{after}:refs/heads/{}", target.branch),
        ])
        .run();
    if let Err(error) = pushed {
        recovery::forget(repo, &point.id);
        return Err(error.push_error(&target.remote));
    }
    Ok(done(repo, "forcePushed", Some(point)))
}

fn read_text(bytes: Vec<u8>) -> Option<String> {
    (bytes.len() <= 2 * 1024 * 1024 && !bytes.contains(&0))
        .then(|| String::from_utf8(bytes).ok())
        .flatten()
}

/// Both sides of one changed repository file.
pub fn git_file_diff(root: &Path, path: &str, staged: bool) -> Result<GitFileDiffDetail, String> {
    let repo = Repo::read(root)?;
    let rel = check_git_rel_path(path)?;
    let show = |rev: &str| {
        repo.run()
            .args(["show", "--no-textconv", &format!("{rev}:{rel}")])
            .run()
            .ok()
            .and_then(|out| read_text(out.stdout))
    };
    let before = show("HEAD");
    let after = if staged {
        show("")
    } else {
        crate::files::read_file(&repo.top, rel)
            .ok()
            .and_then(|file| file.text)
    };
    let mut run = repo
        .run()
        .args(["--literal-pathspecs", "diff"])
        .args(DIFF_FLAGS);
    if staged {
        run = run.arg("--cached");
    } else {
        run = run.arg(base_tree(&repo)?);
    }
    let patch = run
        .args(["--", rel])
        .run()
        .map(|o| o.raw())
        .map_err(|e| e.plain(None))?;
    Ok(GitFileDiffDetail {
        path: rel.to_owned(),
        prefix: repo.prefix,
        before,
        after,
        patch,
    })
}

pub fn git_commit_details(
    root: &Path,
    sha: &str,
    parent_number: Option<u32>,
) -> Result<GitCommitDetail, String> {
    let repo = Repo::read(root)?;
    let rev = check_git_revision(sha)?;
    let meta = repo
        .run()
        .args([
            "show",
            "-s",
            "--no-color",
            "--no-show-signature",
            "--decorate=full",
            "--decorate-refs-exclude=refs/misty-recovery/*",
            "--pretty=format:%H%x00%h%x00%s%x00%an%x00%aI%x00%P%x00%D%x00%b",
            &rev,
        ])
        .run()
        .map_err(|e| e.plain(None))?
        .raw();
    let parts: Vec<&str> = meta.split('\0').collect();
    if parts.len() < 8 {
        return Err("Commit not found.".into());
    }
    let patch = crate::git_ops::git_commit_diff(root, &rev, parent_number)?;
    // Compare with the same parent as the patch, and keep names with unusual characters whole.
    let number = parent_number.unwrap_or(1);
    let side = format!("{rev}^{number}");
    let list = |what: &[&str]| -> Vec<String> {
        let run = repo
            .run()
            .args(["diff-tree", "--no-commit-id", "-r", "-z"])
            .args(what);
        if repo.oid(&side).is_some() {
            run.args([&side, &rev])
        } else {
            run.args(["--root", &rev])
        }
        .run()
        .map(|out| out.raw().split('\0').map(str::to_owned).collect())
        .unwrap_or_default()
    };
    let mut counts: std::collections::HashMap<String, (u32, u32)> = Default::default();
    for line in list(&["--numstat"]) {
        let mut cols = line.splitn(3, '\t');
        if let (Some(add), Some(del), Some(path)) = (cols.next(), cols.next(), cols.next()) {
            counts.insert(
                path.to_owned(),
                (add.parse().unwrap_or(0), del.parse().unwrap_or(0)),
            );
        }
    }
    let mut files = Vec::new();
    let status = list(&["-M", "--name-status"]);
    let mut fields = status.into_iter().filter(|field| !field.is_empty());
    while let Some(code) = fields.next() {
        let Some(first) = fields.next() else { break };
        let (path, previous_path) = if code.starts_with(['R', 'C']) {
            match fields.next() {
                Some(path) => (path, Some(first)),
                None => break,
            }
        } else {
            (first, None)
        };
        let (added, removed) = counts.get(&path).copied().unwrap_or((0, 0));
        files.push(GitCommitFileChange {
            path,
            previous_path,
            status: code.chars().take(1).collect(),
            added,
            removed,
        });
    }

    Ok(GitCommitDetail {
        sha: parts[0].to_owned(),
        short_sha: parts[1].to_owned(),
        subject: parts[2].to_owned(),
        author: parts[3].to_owned(),
        date_iso: parts[4].to_owned(),
        parent_ids: parts[5].split_whitespace().map(str::to_owned).collect(),
        decorations: parts[6].to_owned(),
        body: parts[7].trim_end().to_owned(),
        patch,
        prefix: repo.prefix.clone(),
        files,
    })
}

#[cfg(test)]
#[path = "git_client_tests.rs"]
mod tests;
