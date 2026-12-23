use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::git::{CheckoutGuard, Git};
use crate::git_recovery::{save_recovery_point, GitRecoveryPoint};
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

#[derive(Debug, Clone, Serialize, Deserialize)]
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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitFileDiffDetail {
    pub path: String,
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
    let git = Git::find().map_err(|e| e.plain(None))?;
    let out = git
        .in_dir(root)
        .args(["stash", "list", "--pretty=format:%gd%x00%H%x00%gs%x00%aI"])
        .run()
        .map_err(|e| e.plain(None))?;
    let mut entries = Vec::new();
    for line in out.lines() {
        let parts: Vec<&str> = line.split('\0').collect();
        if parts.len() < 4 {
            continue;
        }
        let index = parts[0]
            .strip_prefix("stash@{")
            .and_then(|s| s.strip_suffix('}'))
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(entries.len() as u32);
        entries.push(GitStashEntry {
            index,
            oid: parts[1].to_owned(),
            message: parts[2].to_owned(),
            date_iso: parts[3].to_owned(),
        });
    }
    Ok(entries)
}

pub fn git_stash_save(
    root: &Path,
    message: Option<&str>,
    include_untracked: bool,
) -> Result<GitMutationResult, String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let mut run = git.in_dir(root).args(["stash", "push"]);
    if include_untracked {
        run = run.arg("--include-untracked");
    }
    if let Some(msg) = message.map(str::trim).filter(|m| !m.is_empty()) {
        run = run.args(["-m", msg]);
    }
    let out = run.run().map_err(|e| e.plain(None))?;
    Ok(GitMutationResult {
        sha: None,
        recovery_point: None,
        outcome: Some(out.text()),
        conflicted_files: Vec::new(),
    })
}

pub fn git_stash_apply(
    root: &Path,
    index: u32,
    pop: bool,
) -> Result<GitMutationResult, String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let spec = format!("stash@{{{index}}}");
    let recovery = if pop {
        let stash_oid = git
            .in_dir(root)
            .args(["rev-parse", "--verify", &spec])
            .run()
            .map_err(|e| e.plain(None))?
            .text();
        let mut pt = save_recovery_point(&git, root, &format!("Pop {spec}"), &[])?;
        pt.saved_refs.push(crate::git_recovery::SavedRef {
            refname: "refs/stash".into(),
            oid: stash_oid.clone(),
        });
        let _ = git
            .in_dir(root)
            .args([
                "update-ref",
                &format!("refs/misty-recovery/{}-stash-entry", pt.id),
                &stash_oid,
            ])
            .run();
        Some(pt)
    } else {
        None
    };
    let verb = if pop { "pop" } else { "apply" };
    git.in_dir(root)
        .args(["stash", verb, &spec])
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(GitMutationResult {
        sha: None,
        recovery_point: recovery,
        outcome: Some(verb.into()),
        conflicted_files: Vec::new(),
    })
}

pub fn git_stash_drop(root: &Path, index: u32) -> Result<GitMutationResult, String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let spec = format!("stash@{{{index}}}");
    let stash_oid = git
        .in_dir(root)
        .args(["rev-parse", "--verify", &spec])
        .run()
        .map_err(|e| e.plain(None))?
        .text();

    // Save recovery point with exact stash commit pinned so Undo restores it via `git stash store`.
    let recovery_dir = git
        .in_dir(root)
        .args(["rev-parse", "--git-dir"])
        .run()
        .map_err(|e| e.plain(None))?
        .text();
    let mut point = save_recovery_point(&git, root, &format!("Drop {spec}"), &[])?;
    point.saved_refs.push(crate::git_recovery::SavedRef {
        refname: "refs/stash".into(),
        oid: stash_oid.clone(),
    });
    let _ = git
        .in_dir(root)
        .args([
            "update-ref",
            &format!("refs/misty-recovery/{}-ref-stash", point.id),
            &stash_oid,
        ])
        .run();
    // Persist the updated saved_refs into points.json.
    let points_path = {
        let dir = std::path::PathBuf::from(&recovery_dir);
        let abs = if dir.is_absolute() { dir } else { root.join(dir) };
        abs.join("misty-recovery").join("points.json")
    };
    if let Ok(bytes) = std::fs::read(&points_path) {
        if let Ok(mut list) = serde_json::from_slice::<Vec<GitRecoveryPoint>>(&bytes) {
            if let Some(first) = list.iter_mut().find(|p| p.id == point.id) {
                first.saved_refs = point.saved_refs.clone();
            }
            if let Ok(encoded) = serde_json::to_vec_pretty(&list) {
                let _ = std::fs::write(&points_path, encoded);
            }
        }
    }

    git.in_dir(root)
        .args(["stash", "drop", &spec])
        .run()
        .map_err(|e| e.plain(None))?;

    Ok(GitMutationResult {
        sha: Some(stash_oid),
        recovery_point: Some(point),
        outcome: Some("dropped".into()),
        conflicted_files: Vec::new(),
    })
}

pub fn git_commit_amend(
    root: &Path,
    message: Option<&str>,
    stage_all: bool,
) -> Result<GitMutationResult, String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let point = save_recovery_point(&git, root, "Amend last commit", &[])?;
    if stage_all {
        git.in_dir(root)
            .args(["add", "-u"])
            .run()
            .map_err(|e| e.plain(None))?;
    }
    let mut run = git.in_dir(root).with_hooks().args(["commit", "--amend"]);
    if let Some(msg) = message.map(str::trim).filter(|m| !m.is_empty()) {
        run = run.args(["-m", msg]);
    } else {
        run = run.arg("--no-edit");
    }
    run.run().map_err(|e| e.plain(None))?;
    let sha = git
        .in_dir(root)
        .args(["rev-parse", "HEAD"])
        .run()
        .map(|o| o.text())
        .ok();
    Ok(GitMutationResult {
        sha,
        recovery_point: Some(point),
        outcome: Some("amended".into()),
        conflicted_files: Vec::new(),
    })
}

pub fn git_fetch(root: &Path, remote: Option<&str>, prune: bool) -> Result<(), String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let mut run = git.in_dir(root).network().arg("fetch");
    if prune {
        run = run.arg("--prune");
    }
    if let Some(rem) = remote.map(str::trim).filter(|s| !s.is_empty()) {
        let checked = check_git_ref_arg(rem, "remote")?;
        run = run.arg(checked);
    } else {
        run = run.arg("--all");
    }
    run.run().map_err(|e| e.plain(remote))?;
    Ok(())
}

pub fn git_merge(
    root: &Path,
    source: &str,
    no_ff: bool,
    squash: bool,
) -> Result<GitMutationResult, String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let src = check_git_ref_arg(source, "branch or commit")?;
    let point = save_recovery_point(&git, root, &format!("Merge {src}"), &[])?;
    let mut run = git.in_dir(root).arg("merge");
    if squash {
        run = run.arg("--squash");
    } else if no_ff {
        run = run.arg("--no-ff");
    }
    run = run.arg(&src);
    match run.run() {
        Ok(out) => {
            let text = out.text();
            let sha = git
                .in_dir(root)
                .args(["rev-parse", "HEAD"])
                .run()
                .map(|o| o.text())
                .ok();
            let outcome = if text.contains("Fast-forward") {
                "fastForward"
            } else if squash {
                "squashed"
            } else {
                "merged"
            };
            Ok(GitMutationResult {
                sha,
                recovery_point: Some(point),
                outcome: Some(outcome.into()),
                conflicted_files: Vec::new(),
            })
        }
        Err(err) => {
            // Check whether merge stopped due to conflicts.
            let unmerged = git
                .in_dir(root)
                .args(["diff", "--name-only", "--diff-filter=U"])
                .run()
                .map(|o| o.lines())
                .unwrap_or_default();
            if !unmerged.is_empty() {
                Ok(GitMutationResult {
                    sha: None,
                    recovery_point: Some(point),
                    outcome: Some("conflicts".into()),
                    conflicted_files: unmerged,
                })
            } else {
                Err(err.plain(None))
            }
        }
    }
}

pub fn git_merge_abort(root: &Path) -> Result<(), String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    git.in_dir(root)
        .args(["merge", "--abort"])
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(())
}

pub fn git_branch_create(
    root: &Path,
    name: &str,
    start_point: Option<&str>,
    checkout: bool,
) -> Result<(), String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let branch = check_git_ref_arg(name, "branch name")?;
    let start = match start_point.map(str::trim).filter(|s| !s.is_empty()) {
        Some(rev) => Some(check_git_revision(rev)?),
        None => None,
    };
    if checkout {
        let mut run = git.in_dir(root).args(["switch", "-c", &branch]);
        if let Some(ref s) = start {
            run = run.arg(s);
        }
        run.run().map_err(|e| e.plain(None))?;
    } else {
        let mut run = git.in_dir(root).args(["branch", &branch]);
        if let Some(ref s) = start {
            run = run.arg(s);
        }
        run.run().map_err(|e| e.plain(None))?;
    }
    Ok(())
}

pub fn git_branch_rename(
    root: &Path,
    old_name: &str,
    new_name: &str,
) -> Result<GitMutationResult, String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let old = check_git_ref_arg(old_name, "branch name")?;
    let new = check_git_ref_arg(new_name, "new branch name")?;
    let point = save_recovery_point(
        &git,
        root,
        &format!("Rename branch {old} to {new}"),
        &[format!("refs/heads/{old}")],
    )?;
    git.in_dir(root)
        .args(["branch", "-m", &old, &new])
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(GitMutationResult {
        sha: None,
        recovery_point: Some(point),
        outcome: Some("renamed".into()),
        conflicted_files: Vec::new(),
    })
}

pub fn git_branch_delete(
    root: &Path,
    name: &str,
    force: bool,
) -> Result<GitMutationResult, String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let branch = check_git_ref_arg(name, "branch name")?;
    let full = format!("refs/heads/{branch}");
    let point = save_recovery_point(&git, root, &format!("Delete branch {branch}"), &[full])?;
    let flag = if force { "-D" } else { "-d" };
    git.in_dir(root)
        .args(["branch", flag, &branch])
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(GitMutationResult {
        sha: None,
        recovery_point: Some(point),
        outcome: Some("deleted".into()),
        conflicted_files: Vec::new(),
    })
}

pub fn git_tags_list(root: &Path) -> Result<Vec<GitTagInfo>, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    let out = git
        .in_dir(root)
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
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let tag = check_git_ref_arg(name, "tag name")?;
    let mut run = git.in_dir(root).arg("tag");
    if let Some(msg) = message.map(str::trim).filter(|m| !m.is_empty()) {
        run = run.args(["-a", &tag, "-m", msg]);
    } else {
        run = run.arg(&tag);
    }
    if let Some(rev) = target.map(str::trim).filter(|s| !s.is_empty()) {
        let checked = check_git_revision(rev)?;
        run = run.arg(checked);
    }
    run.run().map_err(|e| e.plain(None))?;
    Ok(())
}

pub fn git_tag_delete(root: &Path, name: &str) -> Result<GitMutationResult, String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let tag = check_git_ref_arg(name, "tag name")?;
    let full = format!("refs/tags/{tag}");
    let point = save_recovery_point(&git, root, &format!("Delete tag {tag}"), &[full])?;
    git.in_dir(root)
        .args(["tag", "-d", &tag])
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(GitMutationResult {
        sha: None,
        recovery_point: Some(point),
        outcome: Some("deleted".into()),
        conflicted_files: Vec::new(),
    })
}

pub fn git_remotes_list(root: &Path) -> Result<Vec<GitRemoteInfo>, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    let out = git
        .in_dir(root)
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
            entry.0 = url.to_owned();
        } else if kind == "(push)" {
            entry.1 = url.to_owned();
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
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let rem = check_git_ref_arg(name, "remote name")?;
    let safe_url = check_remote_url(url)?;
    git.in_dir(root)
        .args(["remote", "add", &rem, &safe_url])
        .run()
        .map_err(|e| e.plain(Some(&rem)))?;
    Ok(())
}

pub fn git_remote_rename(root: &Path, old_name: &str, new_name: &str) -> Result<(), String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let old = check_git_ref_arg(old_name, "remote name")?;
    let new = check_git_ref_arg(new_name, "new remote name")?;
    git.in_dir(root)
        .args(["remote", "rename", &old, &new])
        .run()
        .map_err(|e| e.plain(Some(&old)))?;
    Ok(())
}

pub fn git_remote_remove(root: &Path, name: &str) -> Result<(), String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let rem = check_git_ref_arg(name, "remote name")?;
    git.in_dir(root)
        .args(["remote", "remove", &rem])
        .run()
        .map_err(|e| e.plain(Some(&rem)))?;
    Ok(())
}

/// Pushes to a remote. When `force_with_lease` is true, always uses Git's safe `--force-with-lease`
/// (refusing if someone else has pushed) and saves a recovery point first.
pub fn git_push_safe(
    root: &Path,
    remote: Option<&str>,
    branch: Option<&str>,
    force_with_lease: bool,
    set_upstream: bool,
) -> Result<GitMutationResult, String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let rem = match remote.map(str::trim).filter(|s| !s.is_empty()) {
        Some(r) => Some(check_git_ref_arg(r, "remote")?),
        None => None,
    };
    let br = match branch.map(str::trim).filter(|s| !s.is_empty()) {
        Some(b) => Some(check_git_ref_arg(b, "branch")?),
        None => None,
    };
    let point = if force_with_lease {
        Some(save_recovery_point(
            &git,
            root,
            &format!(
                "Safe force push {}",
                br.as_deref().unwrap_or("current branch")
            ),
            &[],
        )?)
    } else {
        None
    };

    let mut run = git.in_dir(root).network().arg("push");
    if force_with_lease {
        run = run.arg("--force-with-lease");
    }
    if set_upstream {
        run = run.arg("--set-upstream");
    }
    if let Some(ref r) = rem {
        run = run.arg(r);
        if let Some(ref b) = br {
            run = run.arg(b);
        }
    }
    run.run().map_err(|e| e.plain(rem.as_deref()))?;
    Ok(GitMutationResult {
        sha: None,
        recovery_point: point,
        outcome: Some(if force_with_lease { "forcePushed" } else { "pushed" }.into()),
        conflicted_files: Vec::new(),
    })
}

pub fn git_file_diff(root: &Path, path: &str, staged: bool) -> Result<GitFileDiffDetail, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    let rel = check_git_rel_path(path)?;
    let before = git
        .in_dir(root)
        .args(["show", &format!("HEAD:{rel}")])
        .run()
        .ok()
        .map(|o| o.raw());
    let after = if staged {
        git.in_dir(root)
            .args(["show", &format!(":{rel}")])
            .run()
            .ok()
            .map(|o| o.raw())
    } else {
        crate::files::read_file(root, rel).ok().and_then(|f| f.text)
    };
    let mut args = vec![
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "--unified=3",
    ];
    if staged {
        args.push("--cached");
    } else {
        args.push("HEAD");
    }
    args.push("--");
    args.push(rel);
    let patch = git
        .in_dir(root)
        .args(args)
        .run()
        .map(|o| o.raw())
        .unwrap_or_default();
    Ok(GitFileDiffDetail {
        path: rel.to_owned(),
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
    let git = Git::find().map_err(|e| e.plain(None))?;
    let rev = check_git_revision(sha)?;
    let meta = git
        .in_dir(root)
        .args([
            "show",
            "-s",
            "--no-color",
            "--no-show-signature",
            "--decorate=full",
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
    let numstat = git
        .in_dir(root)
        .args(["diff-tree", "--no-commit-id", "--numstat", "-r", "--root", &rev])
        .run()
        .map(|o| o.lines())
        .unwrap_or_default();
    let status_out = git
        .in_dir(root)
        .args([
            "diff-tree",
            "--no-commit-id",
            "--name-status",
            "-r",
            "--root",
            "-M",
            &rev,
        ])
        .run()
        .map(|o| o.lines())
        .unwrap_or_default();

    let mut counts: std::collections::HashMap<String, (u32, u32)> = Default::default();
    for line in numstat {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() >= 3 {
            let add = cols[0].parse().unwrap_or(0);
            let del = cols[1].parse().unwrap_or(0);
            counts.insert(cols[cols.len() - 1].to_owned(), (add, del));
        }
    }

    let mut files = Vec::new();
    for line in status_out {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 2 {
            continue;
        }
        let code = cols[0].chars().next().unwrap_or('M').to_string();
        let (path, previous_path) = if cols.len() >= 3 {
            (cols[2].to_owned(), Some(cols[1].to_owned()))
        } else {
            (cols[1].to_owned(), None)
        };
        let (added, removed) = counts.get(&path).copied().unwrap_or((0, 0));
        files.push(GitCommitFileChange {
            path,
            previous_path,
            status: code,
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
        parent_ids: parts[5]
            .split_whitespace()
            .map(str::to_owned)
            .collect(),
        decorations: parts[6].to_owned(),
        body: parts[7].trim_end().to_owned(),
        patch,
        files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git_ops::{git_branches, git_commits, git_stage, git_switch_branch};
    use crate::git_recovery::{
        list_recovery_points, preview_history_action, undo_recovery_point, GitPreviewRequest,
    };

    fn init_repo(dir: &Path) {
        let git = Git::find().unwrap();
        git.in_dir(dir).args(["init", "-b", "main"]).run().unwrap();
        git.in_dir(dir)
            .args(["config", "user.name", "Test User"])
            .run()
            .unwrap();
        git.in_dir(dir)
            .args(["config", "user.email", "test@example.com"])
            .run()
            .unwrap();
        std::fs::write(dir.join("file.txt"), "line 1\n").unwrap();
        git.in_dir(dir).args(["add", "."]).run().unwrap();
        git.in_dir(dir)
            .args(["commit", "-m", "Initial commit"])
            .run()
            .unwrap();
    }

    #[test]
    fn amend_saves_recovery_point_and_undo_restores_exact_commit() {
        let dir = tempfile::tempdir().unwrap();
        init_repo(dir.path());
        let git = Git::find().unwrap();
        let before_sha = git.in_dir(dir.path()).args(["rev-parse", "HEAD"]).run().unwrap().text();

        std::fs::write(dir.path().join("file.txt"), "line 1\nline 2\n").unwrap();
        let preview = preview_history_action(dir.path(), &GitPreviewRequest::Amend { stage_all: true }).unwrap();
        assert!(preview.creates_recovery_point);

        let amended = git_commit_amend(dir.path(), Some("Amended commit"), true).unwrap();
        let after_sha = amended.sha.unwrap();
        assert_ne!(before_sha, after_sha);
        let point = amended.recovery_point.unwrap();

        undo_recovery_point(dir.path(), &point.id).unwrap();
        let restored_sha = git.in_dir(dir.path()).args(["rev-parse", "HEAD"]).run().unwrap().text();
        assert_eq!(restored_sha, before_sha);
        // Dirty edits before amend were also restored by recovery snapshot.
        assert_eq!(
            std::fs::read_to_string(dir.path().join("file.txt")).unwrap(),
            "line 1\nline 2\n"
        );
    }

    #[test]
    fn branch_delete_and_rename_undo_via_recovery_point() {
        let dir = tempfile::tempdir().unwrap();
        init_repo(dir.path());
        let git = Git::find().unwrap();
        git_branch_create(dir.path(), "feature/work", None, true).unwrap();
        std::fs::write(dir.path().join("feat.txt"), "feat\n").unwrap();
        git_stage(dir.path(), &["feat.txt".into()]).unwrap();
        git.in_dir(dir.path()).args(["commit", "-m", "Unmerged work"]).run().unwrap();
        let feat_sha = git.in_dir(dir.path()).args(["rev-parse", "HEAD"]).run().unwrap().text();

        git_switch_branch(dir.path(), "main", false).unwrap();
        let preview = preview_history_action(
            dir.path(),
            &GitPreviewRequest::DeleteBranch {
                name: "feature/work".into(),
                force: true,
            },
        )
        .unwrap();
        assert!(!preview.warnings.is_empty());

        let deleted = git_branch_delete(dir.path(), "feature/work", true).unwrap();
        assert!(!git_branches(dir.path())
            .unwrap()
            .branches
            .iter()
            .any(|b| b.name == "feature/work"));

        undo_recovery_point(dir.path(), &deleted.recovery_point.unwrap().id).unwrap();
        let restored = git_branches(dir.path()).unwrap();
        let feat_branch = restored.branches.iter().find(|b| b.name == "feature/work").unwrap();
        assert_eq!(feat_branch.oid, feat_sha);

        let renamed = git_branch_rename(dir.path(), "feature/work", "feature/renamed").unwrap();
        assert!(git_branches(dir.path())
            .unwrap()
            .branches
            .iter()
            .any(|b| b.name == "feature/renamed"));
        undo_recovery_point(dir.path(), &renamed.recovery_point.unwrap().id).unwrap();
        assert!(git_branches(dir.path())
            .unwrap()
            .branches
            .iter()
            .any(|b| b.name == "feature/work"));
    }

    #[test]
    fn merge_conflict_and_clean_merge_undo_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        init_repo(dir.path());
        let git = Git::find().unwrap();
        git_branch_create(dir.path(), "side", None, true).unwrap();
        std::fs::write(dir.path().join("side.txt"), "from side\n").unwrap();
        git_stage(dir.path(), &["side.txt".into()]).unwrap();
        git.in_dir(dir.path()).args(["commit", "-m", "Side work"]).run().unwrap();

        git_switch_branch(dir.path(), "main", false).unwrap();
        let main_before = git.in_dir(dir.path()).args(["rev-parse", "HEAD"]).run().unwrap().text();
        let merged = git_merge(dir.path(), "side", true, false).unwrap();
        assert_eq!(merged.outcome.as_deref(), Some("merged"));
        assert!(dir.path().join("side.txt").exists());

        undo_recovery_point(dir.path(), &merged.recovery_point.unwrap().id).unwrap();
        let main_after = git.in_dir(dir.path()).args(["rev-parse", "HEAD"]).run().unwrap().text();
        assert_eq!(main_after, main_before);
        assert!(!dir.path().join("side.txt").exists());

        // Now create a genuine merge conflict and confirm Undo restores cleanly out of conflict state.
        std::fs::write(dir.path().join("file.txt"), "main change\n").unwrap();
        git_stage(dir.path(), &["file.txt".into()]).unwrap();
        git.in_dir(dir.path()).args(["commit", "-m", "Main change"]).run().unwrap();
        let main_before_conflict = git.in_dir(dir.path()).args(["rev-parse", "HEAD"]).run().unwrap().text();

        git_switch_branch(dir.path(), "side", false).unwrap();
        std::fs::write(dir.path().join("file.txt"), "side change\n").unwrap();
        git_stage(dir.path(), &["file.txt".into()]).unwrap();
        git.in_dir(dir.path()).args(["commit", "-m", "Side change"]).run().unwrap();

        git_switch_branch(dir.path(), "main", false).unwrap();
        let conflict = git_merge(dir.path(), "side", false, false).unwrap();
        assert_eq!(conflict.outcome.as_deref(), Some("conflicts"));
        assert_eq!(conflict.conflicted_files, vec!["file.txt"]);

        undo_recovery_point(dir.path(), &conflict.recovery_point.unwrap().id).unwrap();
        assert_eq!(
            git.in_dir(dir.path()).args(["rev-parse", "HEAD"]).run().unwrap().text(),
            main_before_conflict
        );
        assert_eq!(std::fs::read_to_string(dir.path().join("file.txt")).unwrap(), "main change\n");
    }

    #[test]
    fn stash_save_drop_and_undo_plus_tags_and_remotes() {
        let dir = tempfile::tempdir().unwrap();
        init_repo(dir.path());
        std::fs::write(dir.path().join("file.txt"), "stashed edit\n").unwrap();
        git_stash_save(dir.path(), Some("WIP edit"), false).unwrap();
        assert_eq!(git_stash_list(dir.path()).unwrap().len(), 1);

        let dropped = git_stash_drop(dir.path(), 0).unwrap();
        assert_eq!(git_stash_list(dir.path()).unwrap().len(), 0);
        undo_recovery_point(dir.path(), &dropped.recovery_point.unwrap().id).unwrap();
        assert_eq!(git_stash_list(dir.path()).unwrap().len(), 1);

        git_tag_create(dir.path(), "v1.0.0", None, Some("First release")).unwrap();
        assert_eq!(git_tags_list(dir.path()).unwrap().len(), 1);
        let tag_del = git_tag_delete(dir.path(), "v1.0.0").unwrap();
        assert_eq!(git_tags_list(dir.path()).unwrap().len(), 0);
        undo_recovery_point(dir.path(), &tag_del.recovery_point.unwrap().id).unwrap();
        assert_eq!(git_tags_list(dir.path()).unwrap().len(), 1);

        git_remote_add(dir.path(), "upstream", "https://example.com/repo.git").unwrap();
        assert_eq!(git_remotes_list(dir.path()).unwrap().len(), 1);
        git_remote_rename(dir.path(), "upstream", "origin").unwrap();
        assert_eq!(git_remotes_list(dir.path()).unwrap()[0].name, "origin");
        git_remote_remove(dir.path(), "origin").unwrap();
        assert!(git_remotes_list(dir.path()).unwrap().is_empty());

        assert!(!list_recovery_points(dir.path()).unwrap().is_empty());
        assert!(!git_commits(dir.path(), 20, 0, true, None).unwrap().is_empty());
    }

    #[test]
    fn force_push_uses_force_with_lease_and_refuses_when_someone_else_pushed() {
        let bare = tempfile::tempdir().unwrap();
        let clone_a = tempfile::tempdir().unwrap();
        let clone_b = tempfile::tempdir().unwrap();
        let git = Git::find().unwrap();
        git.in_dir(bare.path()).args(["init", "--bare"]).run().unwrap();

        init_repo(clone_a.path());
        git_remote_add(clone_a.path(), "origin", bare.path().to_str().unwrap()).unwrap();
        git_push_safe(clone_a.path(), Some("origin"), Some("main"), false, true).unwrap();

        // Clone B pushes a new commit to origin/main.
        git.in_dir(clone_b.path()).args(["init", "-b", "main"]).run().unwrap();
        git.in_dir(clone_b.path()).args(["config", "user.name", "Other"]).run().unwrap();
        git.in_dir(clone_b.path()).args(["config", "user.email", "o@example.com"]).run().unwrap();
        git_remote_add(clone_b.path(), "origin", bare.path().to_str().unwrap()).unwrap();
        git_fetch(clone_b.path(), Some("origin"), false).unwrap();
        git.in_dir(clone_b.path()).args(["reset", "--hard", "origin/main"]).run().unwrap();
        std::fs::write(clone_b.path().join("other.txt"), "teammate\n").unwrap();
        git_stage(clone_b.path(), &["other.txt".into()]).unwrap();
        git.in_dir(clone_b.path()).args(["commit", "-m", "Teammate commit"]).run().unwrap();
        git_push_safe(clone_b.path(), Some("origin"), Some("main"), false, false).unwrap();

        // Clone A amends its local commit (without fetching B's push) and attempts safe force push.
        std::fs::write(clone_a.path().join("file.txt"), "local amend\n").unwrap();
        git_commit_amend(clone_a.path(), Some("Local amend"), true).unwrap();

        // MUST REFUSE because --force-with-lease detects B's unseen push!
        let refused = git_push_safe(clone_a.path(), Some("origin"), Some("main"), true, false);
        assert!(refused.is_err());

        // After fetching (acknowledging remote state), safe force push succeeds.
        git_fetch(clone_a.path(), Some("origin"), false).unwrap();
        git_push_safe(clone_a.path(), Some("origin"), Some("main"), true, false).unwrap();
    }
}
