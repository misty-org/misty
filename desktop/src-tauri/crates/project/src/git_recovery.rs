use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::git::{CheckoutGuard, Git};
use crate::path::{check_git_ref_arg, check_git_revision};

const MAX_RECOVERY_POINTS: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SavedRef {
    pub refname: String,
    pub oid: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRecoveryPoint {
    pub id: String,
    pub action: String,
    pub created_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub head_oid: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stash_oid: Option<String>,
    #[serde(default)]
    pub saved_refs: Vec<SavedRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitActionPreview {
    pub title: String,
    pub summary: String,
    pub affected_commits: Vec<String>,
    pub warnings: Vec<String>,
    pub creates_recovery_point: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum GitPreviewRequest {
    Amend {
        #[serde(default)]
        stage_all: bool,
    },
    Merge {
        source: String,
        #[serde(default)]
        squash: bool,
    },
    DeleteBranch {
        name: String,
        #[serde(default)]
        force: bool,
    },
    RenameBranch {
        old_name: String,
        new_name: String,
    },
    DeleteTag {
        name: String,
    },
    DropStash {
        index: u32,
    },
    ForcePush {
        remote: Option<String>,
        branch: Option<String>,
    },
    Reset {
        target: String,
        mode: String,
    },
    Rebase {
        onto: String,
    },
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn git_dir(git: &Git, root: &Path) -> Result<PathBuf, String> {
    let raw = git
        .in_dir(root)
        .args(["rev-parse", "--git-dir"])
        .run()
        .map_err(|e| e.plain(None))?
        .text();
    let path = PathBuf::from(&raw);
    if path.is_absolute() {
        Ok(path)
    } else {
        Ok(root.join(path))
    }
}

fn recovery_file(git: &Git, root: &Path) -> Result<PathBuf, String> {
    let dir = git_dir(git, root)?.join("misty-recovery");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't prepare recovery folder: {e}"))?;
    Ok(dir.join("points.json"))
}

fn load_points(path: &Path) -> Vec<GitRecoveryPoint> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

fn write_points(path: &Path, points: &[GitRecoveryPoint]) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(points)
        .map_err(|e| format!("Couldn't encode recovery points: {e}"))?;
    std::fs::write(path, data).map_err(|e| format!("Couldn't save recovery points: {e}"))
}

/// Captures a pinned recovery point before a history-changing Git operation.
///
/// Pins `HEAD`, any dirty working-tree snapshot (`git stash create`), and any explicitly named
/// refs under `refs/misty-recovery/<id>` so `git gc` will not prune them before Undo runs.
pub fn save_recovery_point(
    git: &Git,
    root: &Path,
    action: &str,
    extra_refs: &[String],
) -> Result<GitRecoveryPoint, String> {
    let head_oid = git
        .in_dir(root)
        .args(["rev-parse", "--verify", "HEAD"])
        .run()
        .map(|o| o.text())
        .unwrap_or_default();
    let branch = git
        .in_dir(root)
        .args(["symbolic-ref", "--short", "HEAD"])
        .run()
        .ok()
        .map(|o| o.text())
        .filter(|s| !s.is_empty());

    // `git stash create` produces a commit object capturing staged + unstaged tracked changes
    // without modifying the working tree or stash list.
    let stash_oid = git
        .in_dir(root)
        .args(["stash", "create", "misty-recovery"])
        .run()
        .ok()
        .map(|o| o.text())
        .filter(|s| !s.is_empty());

    let mut saved_refs = Vec::new();
    let mut all_refs: Vec<String> = extra_refs.to_vec();
    if let Some(ref br) = branch {
        let full = format!("refs/heads/{br}");
        if !all_refs.contains(&full) {
            all_refs.push(full);
        }
    }
    for refname in &all_refs {
        if let Ok(out) = git
            .in_dir(root)
            .args(["rev-parse", "--verify", refname])
            .run()
        {
            let oid = out.text();
            if !oid.is_empty() {
                saved_refs.push(SavedRef {
                    refname: refname.clone(),
                    oid,
                });
            }
        }
    }

    let id = uuid::Uuid::new_v4().simple().to_string();
    if !head_oid.is_empty() {
        let _ = git
            .in_dir(root)
            .args(["update-ref", &format!("refs/misty-recovery/{id}"), &head_oid])
            .run();
    }
    if let Some(ref stash) = stash_oid {
        let _ = git
            .in_dir(root)
            .args([
                "update-ref",
                &format!("refs/misty-recovery/{id}-stash"),
                stash,
            ])
            .run();
    }
    for (idx, saved) in saved_refs.iter().enumerate() {
        let _ = git
            .in_dir(root)
            .args([
                "update-ref",
                &format!("refs/misty-recovery/{id}-ref-{idx}"),
                &saved.oid,
            ])
            .run();
    }

    let point = GitRecoveryPoint {
        id,
        action: action.to_owned(),
        created_at_ms: now_ms(),
        branch,
        head_oid,
        stash_oid,
        saved_refs,
    };

    let file = recovery_file(git, root)?;
    let mut points = load_points(&file);
    points.insert(0, point.clone());
    if points.len() > MAX_RECOVERY_POINTS {
        for dropped in points.drain(MAX_RECOVERY_POINTS..) {
            cleanup_pinned_refs(git, root, &dropped);
        }
    }
    write_points(&file, &points)?;
    Ok(point)
}

fn cleanup_pinned_refs(git: &Git, root: &Path, point: &GitRecoveryPoint) {
    let _ = git
        .in_dir(root)
        .args(["update-ref", "-d", &format!("refs/misty-recovery/{}", point.id)])
        .run();
    let _ = git
        .in_dir(root)
        .args([
            "update-ref",
            "-d",
            &format!("refs/misty-recovery/{}-stash", point.id),
        ])
        .run();
    for idx in 0..point.saved_refs.len() {
        let _ = git
            .in_dir(root)
            .args([
                "update-ref",
                "-d",
                &format!("refs/misty-recovery/{}-ref-{idx}", point.id),
            ])
            .run();
    }
}

pub fn list_recovery_points(root: &Path) -> Result<Vec<GitRecoveryPoint>, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    let file = recovery_file(&git, root)?;
    Ok(load_points(&file))
}

/// Restores repository refs, HEAD, and any captured working-tree changes from a recovery point.
pub fn undo_recovery_point(root: &Path, id: &str) -> Result<GitRecoveryPoint, String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let file = recovery_file(&git, root)?;
    let points = load_points(&file);
    let point = points
        .iter()
        .find(|p| p.id == id)
        .cloned()
        .ok_or_else(|| "Recovery point not found.".to_string())?;

    // Abort any in-progress merge, rebase, cherry-pick, or revert before restoring.
    let _ = git.in_dir(root).args(["merge", "--abort"]).run();
    let _ = git.in_dir(root).args(["rebase", "--abort"]).run();
    let _ = git.in_dir(root).args(["cherry-pick", "--abort"]).run();
    let _ = git.in_dir(root).args(["revert", "--abort"]).run();

    // Restore all saved refs first (e.g. deleted branches, renamed branches, deleted tags, stash ref).
    for saved in &point.saved_refs {
        if saved.refname == "refs/stash" {
            // Re-store dropped stash commit into refs/stash via `git stash store`.
            let _ = git
                .in_dir(root)
                .args(["stash", "store", "-m", "Restored by Misty Undo", &saved.oid])
                .run();
        } else {
            git.in_dir(root)
                .args(["update-ref", &saved.refname, &saved.oid])
                .run()
                .map_err(|e| e.plain(None))?;
        }
    }

    // Re-attach the original branch (or detached HEAD) and reset cleanly to saved HEAD OID.
    if let Some(ref br) = point.branch {
        let full = format!("refs/heads/{br}");
        if !point.head_oid.is_empty() {
            git.in_dir(root)
                .args(["update-ref", &full, &point.head_oid])
                .run()
                .map_err(|e| e.plain(None))?;
        }
        git.in_dir(root)
            .args(["checkout", "-f", br])
            .run()
            .map_err(|e| e.plain(None))?;
        if !point.head_oid.is_empty() {
            git.in_dir(root)
                .args(["reset", "--hard", &point.head_oid])
                .run()
                .map_err(|e| e.plain(None))?;
        }
    } else if !point.head_oid.is_empty() {
        git.in_dir(root)
            .args(["checkout", "--detach", "-f", &point.head_oid])
            .run()
            .map_err(|e| e.plain(None))?;
    }

    // Restore dirty working tree snapshot if one was captured.
    if let Some(ref stash) = point.stash_oid {
        let applied = git
            .in_dir(root)
            .args(["stash", "apply", "--index", stash])
            .run()
            .or_else(|_| git.in_dir(root).args(["stash", "apply", stash]).run());
        if let Err(err) = applied {
            return Err(format!(
                "Restored Git history, but couldn't reapply uncommitted changes automatically: {}",
                err.plain(None)
            ));
        }
    }

    Ok(point)
}

/// Computes what a history-changing action will do before executing it.
pub fn preview_history_action(
    root: &Path,
    request: &GitPreviewRequest,
) -> Result<GitActionPreview, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    match request {
        GitPreviewRequest::Amend { stage_all } => {
            let head_line = git
                .in_dir(root)
                .args(["log", "-1", "--pretty=format:%h %s", "HEAD"])
                .run()
                .map_err(|e| e.plain(None))?
                .text();
            let mut warnings = Vec::new();
            let pushed = git
                .in_dir(root)
                .args(["branch", "-r", "--contains", "HEAD"])
                .run()
                .ok()
                .map(|o| !o.lines().is_empty())
                .unwrap_or(false);
            if pushed {
                warnings.push(
                    "This commit is already on a remote branch. Amending rewrites its SHA and will need a safe force push."
                        .into(),
                );
            }
            let summary = if *stage_all {
                format!("Stage all tracked changes and fold them into {head_line}.")
            } else {
                format!("Rewrite the latest commit ({head_line}) with your staged changes and message.")
            };
            Ok(GitActionPreview {
                title: "Amend last commit".into(),
                summary,
                affected_commits: vec![head_line],
                warnings,
                creates_recovery_point: true,
            })
        }
        GitPreviewRequest::Merge { source, squash } => {
            let src = check_git_ref_arg(source, "branch or commit")?;
            let current = git
                .in_dir(root)
                .args(["symbolic-ref", "--short", "HEAD"])
                .run()
                .ok()
                .map(|o| o.text())
                .unwrap_or_else(|| "HEAD".into());
            let incoming = git
                .in_dir(root)
                .args(["log", "--pretty=format:%h %s", "-n", "20", &format!("HEAD..{src}")])
                .run()
                .map(|o| o.lines())
                .unwrap_or_default();
            let mut warnings = Vec::new();
            // Non-destructive conflict probe via `git merge-tree --write-tree` (Git 2.38+).
            if let Err(err) = git
                .in_dir(root)
                .args(["merge-tree", "--write-tree", "HEAD", &src])
                .run()
            {
                if err.stderr().is_empty() || err.stderr().contains("CONFLICT") {
                    warnings.push(
                        "This merge has overlapping changes that will need conflict resolution."
                            .into(),
                    );
                }
            }
            let summary = if incoming.is_empty() {
                format!("{current} already includes all commits from {src}.")
            } else if *squash {
                format!(
                    "Squash {} commit{} from {src} into staged changes on {current}.",
                    incoming.len(),
                    if incoming.len() == 1 { "" } else { "s" }
                )
            } else {
                format!(
                    "Merge {} commit{} from {src} into {current}.",
                    incoming.len(),
                    if incoming.len() == 1 { "" } else { "s" }
                )
            };
            Ok(GitActionPreview {
                title: format!("Merge {src} into {current}"),
                summary,
                affected_commits: incoming,
                warnings,
                creates_recovery_point: true,
            })
        }
        GitPreviewRequest::DeleteBranch { name, force } => {
            let branch = check_git_ref_arg(name, "branch name")?;
            let unmerged = git
                .in_dir(root)
                .args(["log", "--pretty=format:%h %s", "-n", "20", &format!("HEAD..{branch}")])
                .run()
                .map(|o| o.lines())
                .unwrap_or_default();
            let mut warnings = Vec::new();
            if !unmerged.is_empty() {
                warnings.push(format!(
                    "{branch} has {} commit{} not merged into HEAD.",
                    unmerged.len(),
                    if unmerged.len() == 1 { "" } else { "s" }
                ));
            }
            if *force && !unmerged.is_empty() {
                warnings.push("Force delete will remove the branch pointer, though Misty's recovery point keeps the commits reachable for Undo.".into());
            }
            Ok(GitActionPreview {
                title: format!("Delete branch {branch}"),
                summary: format!("Remove local branch {branch}."),
                affected_commits: unmerged,
                warnings,
                creates_recovery_point: true,
            })
        }
        GitPreviewRequest::RenameBranch { old_name, new_name } => {
            let old = check_git_ref_arg(old_name, "branch name")?;
            let new = check_git_ref_arg(new_name, "new branch name")?;
            Ok(GitActionPreview {
                title: format!("Rename branch {old}"),
                summary: format!("Rename local branch {old} to {new}."),
                affected_commits: Vec::new(),
                warnings: Vec::new(),
                creates_recovery_point: true,
            })
        }
        GitPreviewRequest::DeleteTag { name } => {
            let tag = check_git_ref_arg(name, "tag name")?;
            let target = git
                .in_dir(root)
                .args(["log", "-1", "--pretty=format:%h %s", &format!("refs/tags/{tag}")])
                .run()
                .map(|o| vec![o.text()])
                .unwrap_or_default();
            Ok(GitActionPreview {
                title: format!("Delete tag {tag}"),
                summary: format!("Remove local tag {tag}."),
                affected_commits: target,
                warnings: Vec::new(),
                creates_recovery_point: true,
            })
        }
        GitPreviewRequest::DropStash { index } => {
            let spec = format!("stash@{{{index}}}");
            let entry = git
                .in_dir(root)
                .args(["log", "-1", "--pretty=format:%h %s", &spec])
                .run()
                .map(|o| vec![o.text()])
                .unwrap_or_default();
            Ok(GitActionPreview {
                title: format!("Drop {spec}"),
                summary: format!("Remove {spec} from the stash list."),
                affected_commits: entry,
                warnings: vec!["Dropping removes the stash entry; Misty saves a recovery point so Undo can restore it.".into()],
                creates_recovery_point: true,
            })
        }
        GitPreviewRequest::ForcePush { remote, branch } => {
            let rem = remote.as_deref().unwrap_or("origin");
            let br = match branch.as_deref() {
                Some(b) if !b.trim().is_empty() => check_git_ref_arg(b, "branch")?,
                _ => git
                    .in_dir(root)
                    .args(["symbolic-ref", "--short", "HEAD"])
                    .run()
                    .map_err(|e| e.plain(None))?
                    .text(),
            };
            let remote_ref = format!("{rem}/{br}");
            let local_only = git
                .in_dir(root)
                .args(["log", "--pretty=format:%h %s", "-n", "20", &format!("{remote_ref}..HEAD")])
                .run()
                .map(|o| o.lines())
                .unwrap_or_default();
            let remote_only = git
                .in_dir(root)
                .args(["log", "--pretty=format:%h %s", "-n", "20", &format!("HEAD..{remote_ref}")])
                .run()
                .map(|o| o.lines())
                .unwrap_or_default();
            let mut warnings = vec![
                "Uses --force-with-lease, which refuses if someone else pushed newer commits to the remote."
                    .into(),
            ];
            if !remote_only.is_empty() {
                warnings.push(format!(
                    "{} commit{} currently on {remote_ref} will be replaced by your local branch history.",
                    remote_only.len(),
                    if remote_only.len() == 1 { "" } else { "s" }
                ));
            }
            Ok(GitActionPreview {
                title: format!("Safe force push {br} to {rem}"),
                summary: format!(
                    "Update {rem}/{br} to match local {br} using --force-with-lease."
                ),
                affected_commits: local_only,
                warnings,
                creates_recovery_point: true,
            })
        }
        GitPreviewRequest::Reset { target, mode } => {
            let rev = check_git_revision(target)?;
            let dropped = git
                .in_dir(root)
                .args(["log", "--pretty=format:%h %s", "-n", "20", &format!("{rev}..HEAD")])
                .run()
                .map(|o| o.lines())
                .unwrap_or_default();
            let mut warnings = Vec::new();
            if mode == "hard" {
                warnings.push(
                    "Hard reset discards uncommitted tracked changes in your working tree (Misty saves a recovery point first)."
                        .into(),
                );
            }
            Ok(GitActionPreview {
                title: format!("Reset ({mode}) to {rev}"),
                summary: format!("Move current branch to {rev} using --{mode}."),
                affected_commits: dropped,
                warnings,
                creates_recovery_point: true,
            })
        }
        GitPreviewRequest::Rebase { onto } => {
            let target = check_git_revision(onto)?;
            let replayed = git
                .in_dir(root)
                .args(["log", "--pretty=format:%h %s", "-n", "20", &format!("{target}..HEAD")])
                .run()
                .map(|o| o.lines())
                .unwrap_or_default();
            Ok(GitActionPreview {
                title: format!("Rebase onto {target}"),
                summary: format!(
                    "Replay {} commit{} onto {target}.",
                    replayed.len(),
                    if replayed.len() == 1 { "" } else { "s" }
                ),
                affected_commits: replayed,
                warnings: vec![
                    "Rebasing creates new commit SHAs. Already-pushed branches will need a safe force push."
                        .into(),
                ],
                creates_recovery_point: true,
            })
        }
    }
}
