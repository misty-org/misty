//! Interactive rebase, branch-onto-branch rebase, and reset with pinned recovery points.
//!
//! Never interpolates user input into a shell; executes interactive rebase steps deterministically
//! via fixed `git` argument arrays with pause/continue/skip/abort state persistence.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::git::{CheckoutGuard, Git};
use crate::git_client::GitMutationResult;
use crate::git_recovery::{save_recovery_point, undo_recovery_point, GitRecoveryPoint};
use crate::path::check_git_revision;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitRebaseStep {
    pub sha: String,
    pub short_sha: String,
    pub subject: String,
    #[serde(default)]
    pub author: String,
    pub action: String, // "pick" | "reword" | "edit" | "squash" | "fixup" | "drop"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRebaseStatus {
    pub active: bool,
    pub onto: Option<String>,
    pub original_branch: Option<String>,
    pub remaining: usize,
    pub recovery_id: Option<String>,
    pub paused_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RebaseStateFile {
    onto: String,
    original_branch: Option<String>,
    recovery_id: String,
    remaining: Vec<GitRebaseStep>,
    paused_reason: String,
}

pub(crate) fn git_dir_path(git: &Git, root: &Path) -> Result<PathBuf, String> {
    let raw = git
        .in_dir(root)
        .args(["rev-parse", "--git-dir"])
        .run()
        .map_err(|e| e.plain(None))?
        .text();
    let p = PathBuf::from(&raw);
    Ok(if p.is_absolute() { p } else { root.join(p) })
}

fn rebase_state_path(git: &Git, root: &Path) -> Result<PathBuf, String> {
    let dir = git_dir_path(git, root)?.join("misty-recovery");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't prepare rebase state dir: {e}"))?;
    Ok(dir.join("rebase-state.json"))
}

fn load_rebase_state(path: &Path) -> Option<RebaseStateFile> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn save_rebase_state(path: &Path, state: &RebaseStateFile) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(state)
        .map_err(|e| format!("Couldn't encode rebase state: {e}"))?;
    std::fs::write(path, bytes).map_err(|e| format!("Couldn't save rebase state: {e}"))
}

fn clear_rebase_state(path: &Path) {
    let _ = std::fs::remove_file(path);
}

fn valid_rebase_action(action: &str) -> bool {
    matches!(action, "pick" | "reword" | "edit" | "squash" | "fixup" | "drop")
}

pub(crate) fn mutation_ok(
    git: &Git,
    root: &Path,
    outcome: String,
    recovery_point: Option<GitRecoveryPoint>,
) -> GitMutationResult {
    let sha = git
        .in_dir(root)
        .args(["rev-parse", "--verify", "HEAD"])
        .run()
        .ok()
        .map(|o| o.text())
        .filter(|s| !s.is_empty());
    GitMutationResult {
        sha,
        recovery_point,
        outcome: Some(outcome),
        conflicted_files: Vec::new(),
    }
}

fn conflicted_paths(git: &Git, root: &Path) -> Vec<String> {
    git.in_dir(root)
        .args(["diff", "--name-only", "--diff-filter=U"])
        .run()
        .map(|o| {
            o.text()
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Lists commits in `onto..HEAD` in oldest-first order ready for interactive rebase editing.
pub fn git_rebase_plan(root: &Path, onto: &str) -> Result<Vec<GitRebaseStep>, String> {
    check_git_revision(onto)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let range = format!("{onto}..HEAD");
    let out = git
        .in_dir(root)
        .args([
            "log",
            "--reverse",
            "--format=%H%x1f%h%x1f%s%x1f%an%x1e",
            &range,
        ])
        .run()
        .map_err(|e| e.plain(None))?
        .text();
    let mut steps = Vec::new();
    for rec in out.split('\x1e') {
        let trimmed = rec.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('\x1f').collect();
        if parts.len() < 4 {
            continue;
        }
        steps.push(GitRebaseStep {
            sha: parts[0].to_owned(),
            short_sha: parts[1].to_owned(),
            subject: parts[2].to_owned(),
            author: parts[3].to_owned(),
            action: "pick".into(),
            new_message: None,
        });
    }
    Ok(steps)
}

pub fn git_rebase_status(root: &Path) -> Result<GitRebaseStatus, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    let state_path = rebase_state_path(&git, root)?;
    if let Some(state) = load_rebase_state(&state_path) {
        return Ok(GitRebaseStatus {
            active: true,
            onto: Some(state.onto),
            original_branch: state.original_branch,
            remaining: state.remaining.len(),
            recovery_id: Some(state.recovery_id),
            paused_reason: Some(state.paused_reason),
        });
    }
    let gdir = git_dir_path(&git, root)?;
    let native = gdir.join("rebase-merge").exists() || gdir.join("rebase-apply").exists();
    Ok(GitRebaseStatus {
        active: native,
        onto: None,
        original_branch: None,
        remaining: 0,
        recovery_id: None,
        paused_reason: if native {
            Some("Git rebase is paused on conflicts.".into())
        } else {
            None
        },
    })
}

fn commit_message_of(git: &Git, root: &Path, rev: &str) -> String {
    git.in_dir(root)
        .args(["log", "-1", "--format=%B", rev])
        .run()
        .map(|o| o.text())
        .unwrap_or_default()
}

fn finish_rebase_ref(git: &Git, root: &Path, original_branch: Option<&str>) -> Result<(), String> {
    if let Some(branch) = original_branch {
        let new_head = git
            .in_dir(root)
            .args(["rev-parse", "--verify", "HEAD"])
            .run()
            .map_err(|e| e.plain(None))?
            .text();
        git.in_dir(root)
            .args(["checkout", "-B", branch, &new_head])
            .run()
            .map_err(|e| e.plain(None))?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_rebase_steps(
    git: &Git,
    root: &Path,
    state_path: &Path,
    onto: &str,
    original_branch: Option<String>,
    recovery_point: Option<GitRecoveryPoint>,
    recovery_id: String,
    steps: &[GitRebaseStep],
) -> Result<GitMutationResult, String> {
    for (idx, step) in steps.iter().enumerate() {
        let rest = steps[idx + 1..].to_vec();
        match step.action.as_str() {
            "drop" => continue,
            "pick" | "reword" | "edit" => {
                let res = git
                    .in_dir(root)
                    .args(["cherry-pick", "--allow-empty", &step.sha])
                    .run();
                if let Err(err) = res {
                    save_rebase_state(
                        state_path,
                        &RebaseStateFile {
                            onto: onto.to_owned(),
                            original_branch,
                            recovery_id,
                            remaining: rest,
                            paused_reason: format!(
                                "Conflict while applying {}: {}",
                                step.short_sha,
                                err.plain(None)
                            ),
                        },
                    )?;
                    return Ok(GitMutationResult {
                        sha: None,
                        recovery_point,
                        outcome: Some(format!(
                            "Rebase paused on conflicts while applying {}.",
                            step.short_sha
                        )),
                        conflicted_files: conflicted_paths(git, root),
                    });
                }
                if step.action == "reword" {
                    let msg = step
                        .new_message
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&step.subject);
                    git.in_dir(root)
                        .args(["commit", "--amend", "--allow-empty", "-m", msg])
                        .run()
                        .map_err(|e| e.plain(None))?;
                }
                if step.action == "edit" {
                    save_rebase_state(
                        state_path,
                        &RebaseStateFile {
                            onto: onto.to_owned(),
                            original_branch,
                            recovery_id,
                            remaining: rest,
                            paused_reason: format!("Paused to edit commit {}.", step.short_sha),
                        },
                    )?;
                    return Ok(mutation_ok(
                        git,
                        root,
                        format!("Rebase paused at {} for editing.", step.short_sha),
                        recovery_point,
                    ));
                }
            }
            "squash" | "fixup" => {
                let prev_msg = commit_message_of(git, root, "HEAD");
                let step_msg = commit_message_of(git, root, &step.sha);
                let res = git
                    .in_dir(root)
                    .args(["cherry-pick", "--no-commit", &step.sha])
                    .run();
                if let Err(err) = res {
                    save_rebase_state(
                        state_path,
                        &RebaseStateFile {
                            onto: onto.to_owned(),
                            original_branch,
                            recovery_id,
                            remaining: rest,
                            paused_reason: format!(
                                "Conflict while folding {}: {}",
                                step.short_sha,
                                err.plain(None)
                            ),
                        },
                    )?;
                    return Ok(GitMutationResult {
                        sha: None,
                        recovery_point,
                        outcome: Some(format!(
                            "Rebase paused on conflicts while folding {}.",
                            step.short_sha
                        )),
                        conflicted_files: conflicted_paths(git, root),
                    });
                }
                if step.action == "fixup" {
                    git.in_dir(root)
                        .args(["commit", "--amend", "--no-edit", "--allow-empty"])
                        .run()
                        .map_err(|e| e.plain(None))?;
                } else {
                    let combined = if prev_msg.is_empty() {
                        step_msg
                    } else if step_msg.is_empty() {
                        prev_msg
                    } else {
                        format!("{prev_msg}\n\n{step_msg}")
                    };
                    git.in_dir(root)
                        .args(["commit", "--amend", "--allow-empty", "-m", &combined])
                        .run()
                        .map_err(|e| e.plain(None))?;
                }
            }
            other => return Err(format!("Unsupported rebase action: {other}")),
        }
    }

    finish_rebase_ref(git, root, original_branch.as_deref())?;
    clear_rebase_state(state_path);
    Ok(mutation_ok(
        git,
        root,
        format!("Rebased cleanly onto {onto}."),
        recovery_point,
    ))
}

/// Runs an interactive or branch-onto-branch rebase, saving a recovery point before mutating refs.
pub fn git_rebase_start(
    root: &Path,
    onto: &str,
    steps: Vec<GitRebaseStep>,
) -> Result<GitMutationResult, String> {
    check_git_revision(onto)?;
    for step in &steps {
        check_git_revision(&step.sha)?;
        if !valid_rebase_action(&step.action) {
            return Err(format!("Invalid rebase action: {}", step.action));
        }
    }
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let state_path = rebase_state_path(&git, root)?;
    if load_rebase_state(&state_path).is_some() {
        return Err("A rebase is already in progress. Continue, skip, or abort it first.".into());
    }

    let plan = if steps.is_empty() {
        git_rebase_plan(root, onto)?
    } else {
        steps
    };

    let original_branch = git
        .in_dir(root)
        .args(["symbolic-ref", "--short", "HEAD"])
        .run()
        .ok()
        .map(|o| o.text())
        .filter(|s| !s.is_empty());

    let recovery = save_recovery_point(&git, root, &format!("Rebase onto {onto}"), &[])?;
    let recovery_id = recovery.id.clone();

    git.in_dir(root)
        .args(["checkout", "--detach", onto])
        .run()
        .map_err(|e| e.plain(None))?;

    run_rebase_steps(
        &git,
        root,
        &state_path,
        onto,
        original_branch,
        Some(recovery),
        recovery_id,
        &plan,
    )
}

pub fn git_rebase_continue(root: &Path) -> Result<GitMutationResult, String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let state_path = rebase_state_path(&git, root)?;
    if let Some(state) = load_rebase_state(&state_path) {
        let gdir = git_dir_path(&git, root)?;
        if gdir.join("CHERRY_PICK_HEAD").exists() {
            git.in_dir(root)
                .args(["cherry-pick", "--continue"])
                .env("GIT_EDITOR", "true")
                .run()
                .map_err(|e| e.plain(None))?;
        }
        return run_rebase_steps(
            &git,
            root,
            &state_path,
            &state.onto,
            state.original_branch,
            None,
            state.recovery_id,
            &state.remaining,
        );
    }
    git.in_dir(root)
        .args(["rebase", "--continue"])
        .env("GIT_EDITOR", "true")
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(mutation_ok(&git, root, "Continued rebase.".into(), None))
}

pub fn git_rebase_skip(root: &Path) -> Result<GitMutationResult, String> {
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let state_path = rebase_state_path(&git, root)?;
    if let Some(state) = load_rebase_state(&state_path) {
        let gdir = git_dir_path(&git, root)?;
        if gdir.join("CHERRY_PICK_HEAD").exists() {
            let _ = git.in_dir(root).args(["cherry-pick", "--abort"]).run();
        }
        return run_rebase_steps(
            &git,
            root,
            &state_path,
            &state.onto,
            state.original_branch,
            None,
            state.recovery_id,
            &state.remaining,
        );
    }
    git.in_dir(root)
        .args(["rebase", "--skip"])
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(mutation_ok(
        &git,
        root,
        "Skipped commit and continued rebase.".into(),
        None,
    ))
}

pub fn git_rebase_abort(root: &Path) -> Result<GitMutationResult, String> {
    let git = Git::find().map_err(|e| e.plain(None))?;
    let state_path = rebase_state_path(&git, root)?;
    if let Some(state) = load_rebase_state(&state_path) {
        let _ = git.in_dir(root).args(["cherry-pick", "--abort"]).run();
        clear_rebase_state(&state_path);
        let restored = undo_recovery_point(root, &state.recovery_id)?;
        return Ok(mutation_ok(
            &git,
            root,
            "Aborted rebase and restored previous branch state.".into(),
            Some(restored),
        ));
    }
    let _guard = CheckoutGuard::acquire(root)?;
    git.in_dir(root)
        .args(["rebase", "--abort"])
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(mutation_ok(&git, root, "Aborted rebase.".into(), None))
}

/// Resets HEAD (`soft`, `mixed`, or `hard`) after saving a pinned recovery point.
pub fn git_reset(root: &Path, target: &str, mode: &str) -> Result<GitMutationResult, String> {
    check_git_revision(target)?;
    let flag = match mode {
        "soft" => "--soft",
        "mixed" => "--mixed",
        "hard" => "--hard",
        other => return Err(format!("Reset mode must be soft, mixed, or hard (got {other}).")),
    };
    let _guard = CheckoutGuard::acquire(root)?;
    let git = Git::find().map_err(|e| e.plain(None))?;
    let recovery = save_recovery_point(&git, root, &format!("Reset ({mode}) to {target}"), &[])?;
    git.in_dir(root)
        .args(["reset", flag, target])
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(mutation_ok(
        &git,
        root,
        format!("Reset ({mode}) to {target}."),
        Some(recovery),
    ))
}
