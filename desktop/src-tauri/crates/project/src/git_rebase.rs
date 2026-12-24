//! Interactive rebase, rebasing one branch onto another, and reset.
//!
//! Git runs the rebase itself, from a list of steps Misty writes, so it can pause, continue in
//! Terminal, skip and stop the way Git always does.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::git::{Failure, Output, Repo, LONG};
use crate::git_client::GitMutationResult;
use crate::git_recovery::{self as recovery, record, record_on};
use crate::git_snapshot::{self as snapshot, name_files};
use crate::path::{check_git_ref_arg, check_git_revision, plain_revision};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RebaseAction {
    Pick,
    Reword,
    Edit,
    Squash,
    Fixup,
    Drop,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitRebaseStep {
    pub sha: String,
    pub short_sha: String,
    pub subject: String,
    #[serde(default)]
    pub author: String,
    /// The whole message, to start a reword from.
    #[serde(default)]
    pub message: String,
    pub action: RebaseAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_message: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRebaseStatus {
    pub active: bool,
    pub onto: Option<String>,
    pub original_branch: Option<String>,
    pub remaining: usize,
    pub recovery_id: Option<String>,
    pub paused_reason: Option<String>,
    #[serde(default)]
    pub conflicted_files: Vec<String>,
}

/// Lists the commits of `branch` that aren't in `onto`, oldest first, ready to edit. Git flattens
/// merges, so merge commits are not steps.
pub fn git_rebase_plan(
    root: &Path,
    onto: &str,
    branch: Option<&str>,
) -> Result<Vec<GitRebaseStep>, String> {
    plan(&Repo::read(root)?, onto, branch)
}

fn plan(repo: &Repo, onto: &str, branch: Option<&str>) -> Result<Vec<GitRebaseStep>, String> {
    let onto = check_git_revision(onto)?;
    let tip = match branch {
        Some(name) => format!("refs/heads/{}", check_git_ref_arg(name, "branch name")?),
        None => "HEAD".into(),
    };
    let out = repo
        .run()
        .args([
            "log",
            "--reverse",
            "--topo-order",
            "--no-merges",
            "-z",
            "--format=%H%x1f%h%x1f%s%x1f%an%x1f%B",
            &format!("{onto}..{tip}"),
            "--",
        ])
        .run()
        .map_err(|e| e.plain(None))?
        .raw();
    Ok(out
        .split('\0')
        .filter_map(|record| {
            let mut fields = record.split('\u{1f}');
            Some(GitRebaseStep {
                sha: fields.next().filter(|sha| !sha.is_empty())?.to_owned(),
                short_sha: fields.next()?.to_owned(),
                subject: fields.next()?.to_owned(),
                author: fields.next()?.to_owned(),
                message: fields.next()?.trim_end().to_owned(),
                action: RebaseAction::Pick,
                new_message: None,
            })
        })
        .collect())
}

fn state_file(repo: &Repo, name: &str) -> Option<String> {
    ["rebase-merge", "rebase-apply"]
        .iter()
        .find_map(|dir| std::fs::read_to_string(repo.git_dir.join(dir).join(name)).ok())
        .map(|text| text.trim_end().to_owned())
        .filter(|text| !text.is_empty())
}

fn steps_left(repo: &Repo) -> usize {
    state_file(repo, "git-rebase-todo").map_or(0, |todo| {
        todo.lines()
            .filter(|line| {
                let word = line.split_whitespace().next().unwrap_or("#");
                !word.starts_with('#') && !matches!(word, "exec" | "x" | "break" | "b" | "noop")
            })
            .count()
    })
}

pub fn git_rebase_status(root: &Path) -> Result<GitRebaseStatus, String> {
    let repo = Repo::read(root)?;
    if repo.unfinished() != Some("rebase") {
        return Ok(GitRebaseStatus::default());
    }
    let conflicts = repo.conflicts();
    let reason = if conflicts.is_empty() {
        state_file(&repo, "misty-reason")
            .unwrap_or_else(|| "The rebase is paused. Continue when you're ready.".into())
    } else {
        format!(
            "Resolve and stage {}.",
            name_files(conflicts.iter().map(String::as_str))
        )
    };
    Ok(GitRebaseStatus {
        active: true,
        onto: state_file(&repo, "onto"),
        original_branch: state_file(&repo, "head-name")
            .and_then(|name| name.strip_prefix("refs/heads/").map(str::to_owned)),
        remaining: steps_left(&repo),
        recovery_id: recovery::waiting(&repo).map(|point| point.id),
        paused_reason: Some(reason),
        conflicted_files: conflicts,
    })
}

/// Where new commit messages wait until Git reaches their commit.
fn messages_dir(repo: &Repo) -> Result<PathBuf, String> {
    Ok(snapshot::recovery_dir(repo)?.join("rebase-messages"))
}

fn shell_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    let text = if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    };
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Runs one Git rebase command and says where it left off.
fn drive(
    repo: &Repo,
    args: &[&str],
    todo: Option<&Path>,
    finished: impl FnOnce() -> String,
) -> Result<GitMutationResult, String> {
    let messages = messages_dir(repo)?;
    // Git calls the editor for each reworded commit. The last finished step names the commit.
    let editor = format!(
        "misty() {{ s=$(tail -n 1 {done} 2>/dev/null | cut -d ' ' -f 2); [ -n \"$s\" ] || return 0; for m in {dir}/\"$s\"*; do [ -f \"$m\" ] && cat \"$m\" > \"$1\"; done; return 0; }}; misty",
        done = shell_path(&repo.git_dir.join("rebase-merge").join("done")),
        dir = shell_path(&messages),
    );
    let mut run = repo
        .run()
        .with_hooks()
        .env("GIT_EDITOR", editor)
        .env(
            "GIT_SEQUENCE_EDITOR",
            todo.map_or("true".into(), |todo| {
                format!("misty() {{ cat {} > \"$1\"; }}; misty", shell_path(todo))
            }),
        )
        .args(["-c", "rebase.updateRefs=false"])
        .args(["-c", "rebase.missingCommitsCheck=ignore"]);
    if messages.join("keep-hash-lines").exists() {
        // Git drops lines that start with "#" from an edited message, so mark notes another way.
        run = run.args(["-c", "core.commentChar=\u{1}"]);
    }
    let result: Result<Output, Failure> = run.args(args).run();
    if repo.unfinished() == Some("rebase") {
        let conflicts = repo.conflicts();
        let step = state_file(repo, "done")
            .and_then(|done| done.lines().last().map(str::to_owned))
            .unwrap_or_default();
        let sha: String = step
            .split_whitespace()
            .nth(1)
            .unwrap_or_default()
            .chars()
            .take(7)
            .collect();
        let outcome = match (&result, conflicts.is_empty()) {
            (_, false) => format!(
                "The rebase is paused at {sha}. Resolve and stage {}.",
                name_files(conflicts.iter().map(String::as_str))
            ),
            (Ok(_), true) => format!("The rebase is paused so you can edit {sha}."),
            (Err(error), true) => format!("The rebase stopped at {sha}. {}", error.plain(None)),
        };
        // Git clears this folder when the rebase ends, and the reason with it.
        let _ = std::fs::write(repo.git_dir.join("rebase-merge/misty-reason"), &outcome);
        return Ok(GitMutationResult {
            sha: repo.head(),
            outcome: Some(outcome),
            conflicted_files: conflicts,
            paused: true,
            ..Default::default()
        });
    }
    let _ = std::fs::remove_dir_all(&messages);
    result.map_err(|e| e.plain(None))?;
    Ok(GitMutationResult {
        sha: repo.head(),
        outcome: Some(finished()),
        ..Default::default()
    })
}

fn write_steps(repo: &Repo, steps: &[GitRebaseStep]) -> Result<PathBuf, String> {
    let failed = |e: std::io::Error| format!("Couldn't prepare the rebase: {e}");
    let messages = messages_dir(repo)?;
    let _ = std::fs::remove_dir_all(&messages);
    std::fs::create_dir_all(&messages).map_err(failed)?;
    let mut todo = String::new();
    for step in steps {
        let message = step
            .new_message
            .as_deref()
            .map(str::trim)
            .filter(|text| step.action == RebaseAction::Reword && !text.is_empty());
        let word = match step.action {
            RebaseAction::Reword if message.is_none() => "pick",
            RebaseAction::Pick => "pick",
            RebaseAction::Reword => "reword",
            RebaseAction::Edit => "edit",
            RebaseAction::Squash => "squash",
            RebaseAction::Fixup => "fixup",
            RebaseAction::Drop => "drop",
        };
        if let Some(text) = message {
            std::fs::write(messages.join(&step.sha), format!("{text}\n")).map_err(failed)?;
            if text.lines().any(|line| line.starts_with('#')) {
                std::fs::write(messages.join("keep-hash-lines"), "").map_err(failed)?;
            }
        }
        todo.push_str(&format!("{word} {}\n", step.sha));
    }
    let path = snapshot::recovery_dir(repo)?.join("rebase-steps");
    std::fs::write(&path, todo).map_err(failed)?;
    Ok(path)
}

/// Replays `branch`, or the open one, onto another branch or commit.
pub fn git_rebase_start(
    root: &Path,
    onto: &str,
    branch: Option<&str>,
    steps: Vec<GitRebaseStep>,
) -> Result<GitMutationResult, String> {
    let repo = Repo::write_files(root)?;
    let onto = check_git_revision(onto)?;
    let branch = branch
        .map(|name| check_git_ref_arg(name, "branch name"))
        .transpose()?;
    // Pin the target, because opening another branch changes what HEAD means.
    let target = repo
        .oid(&format!("{onto}^{{commit}}"))
        .ok_or_else(|| format!("There is no branch or commit named {onto}."))?;
    let onto = plain_revision(&onto);
    let ready = plan(&repo, &target, branch.as_deref())?;
    if ready.is_empty() {
        return Err(format!(
            "{} has no commits to replay onto {onto}.",
            branch.as_deref().unwrap_or("This branch")
        ));
    }
    let steps = if steps.is_empty() {
        ready.clone()
    } else {
        steps
    };
    // Every commit needs a step, so one that arrived after the list was read is never dropped.
    let listed: HashSet<&str> = steps.iter().map(|step| step.sha.as_str()).collect();
    let wanted: HashSet<&str> = ready.iter().map(|step| step.sha.as_str()).collect();
    if listed != wanted || steps.len() != ready.len() {
        return Err("The branch changed. Load its commits again.".into());
    }
    if let Some(first) = steps.iter().find(|step| step.action != RebaseAction::Drop) {
        if matches!(first.action, RebaseAction::Squash | RebaseAction::Fixup) {
            return Err(format!(
                "{} has no earlier commit to fold into. Pick it or move it down.",
                first.short_sha
            ));
        }
    }
    let kept = steps
        .iter()
        .filter(|step| {
            !matches!(
                step.action,
                RebaseAction::Drop | RebaseAction::Squash | RebaseAction::Fixup
            )
        })
        .count();
    let name = branch.clone().or_else(|| repo.branch());
    let action = match &name {
        Some(name) => format!("Rebase {name} onto {onto}"),
        None => format!("Rebase onto {onto}"),
    };
    let todo = write_steps(&repo, &steps)?;
    record_on(&repo, branch.as_deref(), &action, || {
        drive(
            &repo,
            &[
                "rebase",
                "--interactive",
                "--empty=drop",
                "--no-autosquash",
                "--no-autostash",
                &target,
            ],
            Some(&todo),
            || {
                let made = repo
                    .ask(["rev-list", "--count", &format!("{target}..HEAD")])
                    .and_then(|text| text.parse::<usize>().ok())
                    .unwrap_or(kept);
                let mut text =
                    format!("Rebased {} onto {onto}.", name.as_deref().unwrap_or("HEAD"));
                if made < kept {
                    let number = kept - made;
                    text.push_str(&format!(
                        " Left out {number} commit{} whose changes are already there.",
                        if number == 1 { "" } else { "s" }
                    ));
                }
                text
            },
        )
    })
}

fn resume(root: &Path, verb: &str) -> Result<GitMutationResult, String> {
    let repo = Repo::write_files(root)?;
    if repo.unfinished() != Some("rebase") {
        return Err("There is no rebase in progress.".into());
    }
    let conflicts = repo.conflicts();
    if verb == "--continue" && !conflicts.is_empty() {
        return Err(format!(
            "Resolve and stage {} first.",
            name_files(conflicts.iter().map(String::as_str))
        ));
    }
    let open = recovery::waiting(&repo);
    let mut result = drive(&repo, &["rebase", verb], None, || {
        "The rebase is done.".into()
    })?;
    result.recovery_point = recovery::settle(&repo).or(open);
    Ok(result)
}

pub fn git_rebase_continue(root: &Path) -> Result<GitMutationResult, String> {
    resume(root, "--continue")
}

pub fn git_rebase_skip(root: &Path) -> Result<GitMutationResult, String> {
    resume(root, "--skip")
}

pub fn git_rebase_abort(root: &Path) -> Result<GitMutationResult, String> {
    crate::git_pick::git_stop(root, Some("rebase"))
}

/// Moves the open branch to another commit, and with `hard` its files too.
pub fn git_reset(root: &Path, target: &str, mode: &str) -> Result<GitMutationResult, String> {
    let rev = check_git_revision(target)?;
    let flag = match mode {
        "soft" => "--soft",
        "mixed" => "--mixed",
        "hard" => "--hard",
        _ => return Err("Reset is soft, mixed or hard.".into()),
    };
    let repo = Repo::write_files(root)?;
    repo.ensure_idle()?;
    if mode == "hard" {
        let hidden = snapshot::hidden_in_the_way(&repo, &snapshot::take(&repo)?, &rev)?;
        if !hidden.is_empty() {
            return Err(format!(
                "Move {} first. Git ignores it here, and this would overwrite it.",
                name_files(hidden.iter().map(String::as_str))
            ));
        }
    }
    let named = plain_revision(&rev);
    record(&repo, &format!("Reset ({mode}) to {named}"), None, || {
        repo.run()
            .timeout(LONG)
            .args(["reset", "-q", flag, &rev, "--"])
            .run()
            .map_err(|e| e.plain(None))?;
        Ok(GitMutationResult {
            sha: repo.head(),
            outcome: Some(format!("Reset ({mode}) to {named}.")),
            ..Default::default()
        })
    })
}

/// How many merge commits a rebase would flatten.
pub(crate) fn merges_in(repo: &Repo, onto: &str, tip: &str) -> usize {
    repo.ask(["rev-list", "--count", "--merges", &format!("{onto}..{tip}")])
        .and_then(|text| text.parse().ok())
        .unwrap_or(0)
}

#[cfg(test)]
#[path = "git_rebase_tests.rs"]
mod tests;
