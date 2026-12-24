//! What an action will do, shown before it runs.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::git::Repo;
use crate::git_client::push_target;
use crate::git_pick::mainline;
use crate::git_rebase::merges_in;
use crate::git_recovery::preview_undo;
use crate::path::{check_git_ref_arg, check_git_revision, plain_revision};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitActionPreview {
    pub title: String,
    pub summary: String,
    pub affected_commits: Vec<String>,
    pub warnings: Vec<String>,
    /// Undo can take the action back.
    pub creates_recovery_point: bool,
    /// Undo writes files, so unsaved edits have to be settled first.
    #[serde(default)]
    pub changes_files: bool,
    /// Why the action can't run right now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked: Option<String>,
    /// The commit this preview is about. The action takes it back and stops if things moved on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum GitPreviewRequest {
    Amend {
        #[serde(default)]
        stage_all: bool,
    },
    Merge {
        source: String,
        #[serde(default)]
        into: Option<String>,
        #[serde(default)]
        no_ff: bool,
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
    RemoveRemote {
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
        #[serde(default)]
        branch: Option<String>,
    },
    CherryPick {
        sha: String,
    },
    Revert {
        sha: String,
    },
    BisectStart {
        bad: String,
        good: String,
    },
    WorktreeAdd {
        path: String,
        branch: String,
        #[serde(default)]
        create_branch: bool,
    },
    WorktreeRemove {
        path: String,
        #[serde(default)]
        force: bool,
    },
    Undo {
        id: String,
    },
}

fn commits(number: usize) -> String {
    match number {
        1 => "1 commit".into(),
        // The list stops at 50.
        50.. => "50 or more commits".into(),
        _ => format!("{number} commits"),
    }
}

fn log(repo: &Repo, args: &[&str]) -> Vec<String> {
    repo.run()
        .args(["log", "--pretty=format:%h %s", "-n", "50"])
        .args(args)
        .arg("--")
        .run()
        .map(|out| out.lines())
        .unwrap_or_default()
}

/// Commits in `to` that `from` doesn't have.
fn between(repo: &Repo, from: &str, to: &str) -> Vec<String> {
    log(repo, &[&format!("{from}..{to}")])
}

fn is_pushed(repo: &Repo, rev: &str) -> bool {
    repo.ask([
        "for-each-ref",
        "--count=1",
        "--contains",
        rev,
        "refs/remotes",
    ])
    .is_some()
}

fn dirty(repo: &Repo) -> usize {
    repo.run()
        .args(["status", "--porcelain", "--untracked-files=no"])
        .run()
        .map_or(0, |out| out.lines().len())
}

const PUSHED: &str =
    "These commits are already on a remote. You will need a force push afterwards.";

/// Works out what an action will do, without doing it.
pub fn preview_history_action(
    root: &Path,
    request: &GitPreviewRequest,
) -> Result<GitActionPreview, String> {
    if let GitPreviewRequest::Undo { id } = request {
        return preview_undo(root, id);
    }
    let repo = Repo::read(root)?;
    let here = repo.branch().unwrap_or_else(|| "HEAD".into());
    let mut preview = GitActionPreview {
        creates_recovery_point: true,
        ..Default::default()
    };
    let mut changes_checkout = true;
    match request {
        GitPreviewRequest::Undo { .. } => unreachable!("answered above"),
        GitPreviewRequest::Amend { stage_all } => {
            let last = log(&repo, &["-1", "HEAD"]);
            let subject = last.first().ok_or("There is no commit to amend yet.")?;
            preview.title = "Amend last commit".into();
            preview.summary = if *stage_all {
                format!("Add all your changes to tracked files to {subject}.")
            } else {
                format!("Replace {subject} with your staged changes and message.")
            };
            if is_pushed(&repo, "HEAD") {
                preview.warnings.push(PUSHED.into());
            }
            preview.affected_commits = last;
        }
        GitPreviewRequest::Merge {
            source,
            into,
            no_ff,
            squash,
        } => {
            let source = check_git_ref_arg(source, "branch or commit")?;
            let target = match into {
                Some(name) => check_git_ref_arg(name, "branch name")?,
                None => here.clone(),
            };
            let tip = if into.is_some() {
                format!("refs/heads/{target}")
            } else {
                "HEAD".into()
            };
            let named = plain_revision(&source);
            preview.title = format!("Merge {named} into {target}");
            preview.affected_commits = between(&repo, &tip, &source);
            let number = commits(preview.affected_commits.len());
            preview.summary = if preview.affected_commits.is_empty() {
                format!("{target} already has every commit from {named}.")
            } else if *squash {
                format!("Stage the changes from {number} of {named} on {target}, ready for you to commit.")
            } else if repo
                .run()
                .args(["merge-base", "--is-ancestor", &tip, &source])
                .run()
                .is_ok()
                && !no_ff
            {
                format!(
                    "Move {target} forward by {number} from {named}. No merge commit is needed."
                )
            } else {
                format!("Bring {number} from {named} into {target} with a merge commit.")
            };
            if let Err(err) = repo
                .run()
                .args(["merge-tree", "--write-tree", "--name-only", &tip, &source])
                .run()
            {
                if err.exited_with(1) {
                    preview.warnings.push(
                        "Both sides changed the same lines. You will resolve conflicts.".into(),
                    );
                }
            }
            if into.is_some() && target != here {
                preview
                    .warnings
                    .push(format!("This switches from {here} to {target}."));
            }
        }
        GitPreviewRequest::Rebase { onto, branch } => {
            let onto = check_git_revision(onto)?;
            let name = match branch {
                Some(name) => check_git_ref_arg(name, "branch name")?,
                None => here.clone(),
            };
            let tip = if branch.is_some() {
                format!("refs/heads/{name}")
            } else {
                "HEAD".into()
            };
            let named = plain_revision(&onto);
            preview.title = format!("Rebase {name} onto {named}");
            preview.affected_commits = log(&repo, &["--no-merges", &format!("{onto}..{tip}")]);
            preview.summary = if preview.affected_commits.is_empty() {
                format!("{name} has no commits to replay onto {named}.")
            } else {
                format!(
                    "Replay {} of {name} on top of {named}. {named} stays as it is.",
                    commits(preview.affected_commits.len())
                )
            };
            let merges = merges_in(&repo, &onto, &tip);
            if merges > 0 {
                preview.warnings.push(format!(
                    "{} will be flattened.",
                    if merges == 1 {
                        "1 merge commit".into()
                    } else {
                        format!("{merges} merge commits")
                    }
                ));
            }
            if is_pushed(&repo, &tip) {
                preview.warnings.push(PUSHED.into());
            }
            if name != here && branch.is_some() {
                preview
                    .warnings
                    .push(format!("This switches from {here} to {name}."));
            }
        }
        GitPreviewRequest::DeleteBranch { name, force } => {
            changes_checkout = false;
            let branch = check_git_ref_arg(name, "branch name")?;
            preview.title = format!("Delete branch {branch}");
            preview.summary = format!("Remove {branch} from this computer. Remotes keep theirs.");
            preview.affected_commits = between(&repo, "HEAD", &format!("refs/heads/{branch}"));
            if !preview.affected_commits.is_empty() {
                preview.warnings.push(format!(
                    "{branch} has {} that {here} doesn't have.{}",
                    commits(preview.affected_commits.len()),
                    if *force {
                        ""
                    } else {
                        " Git refuses unless you force it."
                    }
                ));
            }
        }
        GitPreviewRequest::RenameBranch { old_name, new_name } => {
            changes_checkout = false;
            let old = check_git_ref_arg(old_name, "branch name")?;
            let new = check_git_ref_arg(new_name, "new branch name")?;
            preview.title = format!("Rename branch {old}");
            preview.summary = format!("Rename {old} to {new} on this computer.");
        }
        GitPreviewRequest::DeleteTag { name } => {
            changes_checkout = false;
            let tag = check_git_ref_arg(name, "tag name")?;
            preview.title = format!("Delete tag {tag}");
            preview.summary = format!("Remove tag {tag} from this computer. Remotes keep theirs.");
            preview.affected_commits = log(&repo, &["-1", &format!("refs/tags/{tag}")]);
        }
        GitPreviewRequest::RemoveRemote { name } => {
            changes_checkout = false;
            let remote = check_git_ref_arg(name, "remote name")?;
            let url = repo
                .ask(["remote", "get-url", &remote])
                .ok_or_else(|| format!("There is no remote named {remote}."))?;
            let branches = repo
                .run()
                .args(["for-each-ref", "--format=%(refname)"])
                .arg(format!("refs/remotes/{remote}/"))
                .run()
                .map_or(0, |out| out.lines().len());
            preview.title = format!("Remove remote {remote}");
            preview.summary = format!(
                "Forget {url} and its {branches} remote branch{} here. The remote itself isn't touched.",
                if branches == 1 { "" } else { "es" }
            );
        }
        GitPreviewRequest::DropStash { index } => {
            changes_checkout = false;
            let spec = format!("stash@{{{index}}}");
            preview.token = repo.oid(&spec);
            if preview.token.is_none() {
                return Err("That stash isn't in the list any more. Refresh it.".into());
            }
            preview.title = "Drop stash".into();
            preview.summary = "Remove this stash from the list without applying it.".into();
            preview.affected_commits = log(&repo, &["-1", &spec]);
        }
        GitPreviewRequest::ForcePush { remote, branch } => {
            changes_checkout = false;
            let target = push_target(&repo, remote.as_deref(), branch.as_deref())?;
            let place = format!("{}/{}", target.remote, target.branch);
            let local = format!("refs/heads/{}", target.local);
            preview.title = format!("Force push {} to {place}", target.local);
            if target.seen.is_empty() {
                preview.summary = format!("{place} doesn't exist yet, so this creates it.");
                preview.affected_commits = Vec::new();
            } else {
                preview.affected_commits = between(&repo, &local, &target.seen);
                preview.summary = if preview.affected_commits.is_empty() {
                    format!(
                        "Update {place} to match {}. No commits are replaced.",
                        target.local
                    )
                } else {
                    format!(
                        "Replace {} on {place} with your {}.",
                        commits(preview.affected_commits.len()),
                        target.local
                    )
                };
            }
            preview.warnings.push(
                "This stops if anyone pushed since you last fetched. Undo puts the earlier commits back."
                    .into(),
            );
            preview.token = Some(target.seen);
        }
        GitPreviewRequest::Reset { target, mode } => {
            let rev = check_git_revision(target)?;
            if repo.oid(&format!("{rev}^{{commit}}")).is_none() {
                return Err(format!("There is no branch or commit named {rev}."));
            }
            let named = plain_revision(&rev);
            preview.title = format!("Reset {here} to {named}");
            preview.affected_commits = between(&repo, &rev, "HEAD");
            preview.summary = match mode.as_str() {
                "soft" => format!("Move {here} to {named} and keep the difference staged."),
                "hard" => format!("Move {here} to {named} and make your files match it."),
                _ => format!("Move {here} to {named} and keep your files as they are."),
            };
            let files = dirty(&repo);
            if mode == "hard" && files > 0 {
                preview.warnings.push(format!(
                    "This throws away uncommitted changes in {files} file{}.",
                    if files == 1 { "" } else { "s" }
                ));
            }
            if !preview.affected_commits.is_empty() && is_pushed(&repo, "HEAD") {
                preview.warnings.push(PUSHED.into());
            }
        }
        GitPreviewRequest::CherryPick { sha } | GitPreviewRequest::Revert { sha } => {
            let rev = check_git_revision(sha)?;
            preview.affected_commits = log(&repo, &["-1", &rev]);
            let subject = preview
                .affected_commits
                .first()
                .cloned()
                .ok_or("That commit isn't here any more. Refresh history.")?;
            let revert = matches!(request, GitPreviewRequest::Revert { .. });
            if revert {
                preview.title = "Revert commit".into();
                preview.summary = format!("Add a commit to {here} that takes back {subject}.");
            } else {
                preview.title = "Cherry-pick commit".into();
                preview.summary = format!("Copy {subject} onto {here} as a new commit.");
                if repo
                    .run()
                    .args(["merge-base", "--is-ancestor", &rev, "HEAD"])
                    .run()
                    .is_ok()
                {
                    preview
                        .warnings
                        .push(format!("{here} already has this commit."));
                }
            }
            if mainline(&repo, &rev).is_some() {
                preview.warnings.push(
                    "This is a merge commit. Its changes are taken against its first parent."
                        .into(),
                );
            }
        }
        GitPreviewRequest::BisectStart { bad, good } => {
            let (bad, good) = (check_git_revision(bad)?, check_git_revision(good)?);
            for rev in [&bad, &good] {
                if repo.oid(&format!("{rev}^{{commit}}")).is_none() {
                    return Err(format!("There is no branch or commit named {rev}."));
                }
            }
            let number = repo
                .ask(["rev-list", "--count", &format!("{good}..{bad}")])
                .and_then(|text| text.parse::<u32>().ok())
                .unwrap_or(0);
            preview.creates_recovery_point = false;
            preview.title = "Start bisect".into();
            preview.summary = format!(
                "Search {number} commit{} between {good} and {bad}. Git opens one at a time, about {} in all, and {here} comes back when you end the bisect.",
                if number == 1 { "" } else { "s" },
                u32::BITS - number.leading_zeros(),
            );
            if number == 0 {
                preview.blocked = Some(format!(
                    "{bad} has no commits after {good}. Check which one is bad."
                ));
            }
            let files = dirty(&repo);
            if files > 0 {
                preview.warnings.push(
                    "You have uncommitted changes. They come along to each commit, and Git stops if one is in the way."
                        .into(),
                );
            }
        }
        GitPreviewRequest::WorktreeAdd {
            path,
            branch,
            create_branch,
        } => {
            changes_checkout = false;
            preview.creates_recovery_point = false;
            let branch = check_git_ref_arg(branch, "branch name")?;
            let folder = crate::git_advanced::worktree_path(root, path)?;
            preview.title = "Add worktree".into();
            preview.summary = if *create_branch {
                format!(
                    "Create {} with a new branch {branch} from {here}.",
                    folder.display()
                )
            } else {
                format!("Create {} with {branch} open in it.", folder.display())
            };
            let exists = repo.oid(&format!("refs/heads/{branch}")).is_some();
            if *create_branch && exists {
                preview.blocked = Some(format!("There is already a branch named {branch}."));
            } else if !create_branch
                && (here == branch || crate::git_recovery::occupied(&repo, &branch))
            {
                preview.blocked = Some(format!("{branch} is already open in another worktree."));
            } else if folder.read_dir().is_ok_and(|mut dir| dir.next().is_some()) {
                preview.blocked = Some(format!("{} isn't empty.", folder.display()));
            }
        }
        GitPreviewRequest::WorktreeRemove { path, force } => {
            changes_checkout = false;
            let folder = crate::git_advanced::worktree_path(root, path)?;
            preview.title = "Remove worktree".into();
            preview.summary = format!(
                "Delete {} from this computer. Its branch and commits stay.",
                folder.display()
            );
            let changed = repo
                .git
                .in_dir(&folder)
                .args(["status", "--porcelain"])
                .run()
                .map_or(0, |out| out.lines().len());
            if changed > 0 {
                preview.warnings.push(format!(
                    "It has {changed} uncommitted change{}.{}",
                    if changed == 1 { "" } else { "s" },
                    if *force {
                        " Undo can bring them back, except files Git ignores."
                    } else {
                        " Git refuses unless you force it."
                    }
                ));
            }
        }
    }
    if changes_checkout {
        if let Err(reason) = repo.ensure_idle() {
            preview.blocked = Some(reason);
        }
    }
    Ok(preview)
}
