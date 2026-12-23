//! Recovery points and Undo.
//!
//! Each history-changing action records how things were before it and how it left them. Undo takes
//! back only that difference. Work done since then stays: Undo refuses when it would touch files
//! that changed again, and asks before it moves a branch past newer commits. Undo saves a recovery
//! point of its own first, so it can be undone too.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::git::{Repo, LONG};
use crate::git_client::GitMutationResult;
use crate::git_preview::GitActionPreview;
use crate::git_snapshot::{self as snapshot, name_files, Snapshot};

const MAX_RECOVERY_POINTS: usize = 50;

/// A stash entry an action took off the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedStash {
    pub oid: String,
    pub message: String,
}

/// What Undo has to put back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Undo {
    /// An action on the checked-out branch and its files.
    History {
        before: Snapshot,
        /// Missing while the action waits for the person to resolve conflicts.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<Snapshot>,
        /// The branch that was open before the action switched to this one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        return_to: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stash: Option<SavedStash>,
    },
    DeletedBranch {
        name: String,
        oid: String,
        /// The branch's own settings, such as what it tracks.
        settings: Vec<(String, String)>,
    },
    RenamedBranch {
        from: String,
        to: String,
    },
    DeletedTag {
        name: String,
        oid: String,
    },
    RemovedRemote {
        name: String,
        /// The remote's settings, and those of branches that tracked it.
        settings: Vec<(String, String)>,
    },
    DroppedStash {
        stash: SavedStash,
    },
    ForcePush {
        remote: String,
        branch: String,
        /// The remote's commit before the push. Empty when the branch was new there.
        before: String,
        after: String,
    },
    RemovedWorktree {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        branch: Option<String>,
        before: Snapshot,
    },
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
    pub undo: Undo,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn points_file(repo: &Repo) -> Result<PathBuf, String> {
    Ok(snapshot::recovery_dir(repo)?.join("points.json"))
}

fn load(repo: &Repo) -> Result<Vec<GitRecoveryPoint>, String> {
    let bytes = match std::fs::read(points_file(repo)?) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(format!("Couldn't read recovery points: {err}")),
    };
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&bytes).unwrap_or_default();
    // A point this version can't read shouldn't hide the others.
    Ok(rows
        .into_iter()
        .filter_map(|row| serde_json::from_value(row).ok())
        .collect())
}

fn store(repo: &Repo, points: &[GitRecoveryPoint]) -> Result<(), String> {
    let path = points_file(repo)?;
    let data = serde_json::to_vec_pretty(points)
        .map_err(|e| format!("Couldn't encode recovery points: {e}"))?;
    let next = path.with_extension("json.new");
    std::fs::write(&next, data)
        .and_then(|()| std::fs::rename(&next, &path))
        .map_err(|e| format!("Couldn't save recovery points: {e}"))
}

impl GitRecoveryPoint {
    /// Every object this point needs, so Git never cleans one up.
    fn needs(&self) -> Vec<&str> {
        let mut oids = Vec::new();
        match &self.undo {
            Undo::History {
                before,
                after,
                stash,
                ..
            } => {
                oids.extend(before.oids());
                oids.extend(after.iter().flat_map(Snapshot::oids));
                oids.extend(stash.iter().map(|stash| stash.oid.as_str()));
            }
            Undo::DeletedBranch { oid, .. } | Undo::DeletedTag { oid, .. } => oids.push(oid),
            Undo::DroppedStash { stash } => oids.push(&stash.oid),
            Undo::ForcePush { before, after, .. } => oids.extend([before.as_str(), after]),
            Undo::RemovedWorktree { before, .. } => oids.extend(before.oids()),
            Undo::RenamedBranch { .. } | Undo::RemovedRemote { .. } => {}
        }
        oids.retain(|oid| !oid.is_empty());
        oids.sort_unstable();
        oids.dedup();
        oids
    }
}

/// Keeps a point's objects reachable, or lets go of them.
fn pin(repo: &Repo, point: &GitRecoveryPoint, keep: bool) -> Result<(), String> {
    let verb = if keep { "update" } else { "delete" };
    let orders: String = point
        .needs()
        .into_iter()
        .map(|oid| {
            let object = if keep {
                format!(" {oid}")
            } else {
                String::new()
            };
            format!("{verb} refs/misty-recovery/{}/{oid}{object}\n", point.id)
        })
        .collect();
    if orders.is_empty() {
        return Ok(());
    }
    repo.run()
        .args(["update-ref", "--stdin"])
        .input(orders.into_bytes())
        .run()
        .map(|_| ())
        .map_err(|e| format!("Misty couldn't save a recovery point. {}", e.plain(None)))
}

/// Saves a point before an action. The action must not start when this fails.
pub(crate) fn save(repo: &Repo, action: &str, undo: Undo) -> Result<GitRecoveryPoint, String> {
    save_on(repo, action, repo.branch(), undo)
}

fn save_on(
    repo: &Repo,
    action: &str,
    branch: Option<String>,
    undo: Undo,
) -> Result<GitRecoveryPoint, String> {
    let point = GitRecoveryPoint {
        id: uuid::Uuid::new_v4().simple().to_string(),
        action: action.to_owned(),
        created_at_ms: now_ms(),
        branch,
        head_oid: match &undo {
            Undo::History { before, .. } => before.head.clone(),
            _ => repo.head().unwrap_or_default(),
        },
        undo,
    };
    pin(repo, &point, true)?;
    let mut points = load(repo)?;
    points.insert(0, point.clone());
    let old = points.split_off(points.len().min(MAX_RECOVERY_POINTS));
    store(repo, &points)?;
    for point in &old {
        let _ = pin(repo, point, false);
    }
    Ok(point)
}

/// Lets go of a point whose action changed nothing or was taken back.
pub(crate) fn forget(repo: &Repo, id: &str) {
    let Ok(mut points) = load(repo) else { return };
    let Some(at) = points.iter().position(|point| point.id == id) else {
        return;
    };
    let gone = points.remove(at);
    if store(repo, &points).is_ok() {
        let _ = pin(repo, &gone, false);
    }
}

/// Lets go of every point of a checkout that `work` deletes.
pub(crate) fn forget_all(
    repo: &Repo,
    work: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let points = load(repo).unwrap_or_default();
    work()?;
    // The checkout is gone, so work from the repository it shared.
    let Some(common) = repo.git_dir.parent().and_then(Path::parent) else {
        return Ok(());
    };
    for point in &points {
        let orders: String = point
            .needs()
            .into_iter()
            .map(|oid| format!("delete refs/misty-recovery/{}/{oid}\n", point.id))
            .collect();
        let _ = repo
            .git
            .in_dir(common)
            .args(["update-ref", "--stdin"])
            .input(orders.into_bytes())
            .run();
    }
    Ok(())
}

/// Saves the checkout before an action on the open branch.
pub(crate) fn begin(
    repo: &Repo,
    action: &str,
    return_to: Option<String>,
) -> Result<GitRecoveryPoint, String> {
    save(
        repo,
        action,
        Undo::History {
            before: snapshot::take(repo)?,
            after: None,
            return_to,
            stash: None,
        },
    )
}

/// Records how an action left the checkout.
pub(crate) fn finish(repo: &Repo, mut point: GitRecoveryPoint) -> Result<GitRecoveryPoint, String> {
    if let Undo::History { after, .. } = &mut point.undo {
        *after = Some(snapshot::take(repo)?);
    }
    update(repo, &point)?;
    Ok(point)
}

/// Adds the stash entry an action took off the list, so Undo puts it back too.
pub(crate) fn with_stash(
    repo: &Repo,
    mut point: GitRecoveryPoint,
    saved: SavedStash,
) -> Result<GitRecoveryPoint, String> {
    if let Undo::History { stash, .. } = &mut point.undo {
        *stash = Some(saved);
    }
    update(repo, &point)?;
    Ok(point)
}

fn update(repo: &Repo, point: &GitRecoveryPoint) -> Result<(), String> {
    pin(repo, point, true)?;
    let mut points = load(repo)?;
    if let Some(saved) = points.iter_mut().find(|saved| saved.id == point.id) {
        *saved = point.clone();
    }
    store(repo, &points)
}

/// The point of the action that is waiting for the person, if there is one.
pub(crate) fn waiting(repo: &Repo) -> Option<GitRecoveryPoint> {
    load(repo)
        .ok()?
        .into_iter()
        .find(|point| matches!(point.undo, Undo::History { after: None, .. }))
}

/// Closes the waiting point once Git is done with the action.
pub(crate) fn settle(repo: &Repo) -> Option<GitRecoveryPoint> {
    if repo.unfinished().is_some() {
        return None;
    }
    finish(repo, waiting(repo)?).ok()
}

/// Opens the branch an action is for, and says which one was open before.
pub(crate) fn open_branch(repo: &Repo, branch: Option<&str>) -> Result<Option<String>, String> {
    repo.ensure_idle()?;
    let here = repo.branch();
    let Some(name) = branch.filter(|name| here.as_deref() != Some(*name)) else {
        return Ok(None);
    };
    repo.run()
        .timeout(LONG)
        .args(["switch", "--no-guess", "--no-overwrite-ignore", name])
        .run()
        .map_err(|e| e.plain(None))?;
    Ok(here)
}

/// Runs an action on `branch`, opening it first when another one is open. An action that never
/// starts leaves the person on the branch they had.
pub(crate) fn record_on(
    repo: &Repo,
    branch: Option<&str>,
    action: &str,
    work: impl FnOnce() -> Result<GitMutationResult, String>,
) -> Result<GitMutationResult, String> {
    let return_to = open_branch(repo, branch)?;
    let result = record(repo, action, return_to.clone(), work);
    if let (Err(_), Some(name)) = (&result, &return_to) {
        let _ = repo
            .run()
            .timeout(LONG)
            .args(["switch", "--no-guess", name])
            .run();
    }
    result
}

/// Runs an action on the open branch between two copies of the checkout.
pub(crate) fn record(
    repo: &Repo,
    action: &str,
    return_to: Option<String>,
    work: impl FnOnce() -> Result<GitMutationResult, String>,
) -> Result<GitMutationResult, String> {
    let point = begin(repo, action, return_to)?;
    match work() {
        Ok(mut result) => {
            // An unfinished action is closed when it continues, stops or is undone.
            let point = if repo.unfinished().is_some() {
                point
            } else {
                finish(repo, point)?
            };
            result.recovery_point = Some(point);
            Ok(result)
        }
        Err(error) => {
            // Keep the point if the failed action left something behind.
            match (snapshot::take(repo), &point.undo) {
                (Ok(now), Undo::History { before, .. }) if now == *before => {
                    forget(repo, &point.id);
                }
                _ => {
                    let _ = finish(repo, point);
                }
            }
            Err(error)
        }
    }
}

pub fn list_recovery_points(root: &Path) -> Result<Vec<GitRecoveryPoint>, String> {
    load(&Repo::read(root)?)
}

/// What Undo is about to do, or why it can't.
enum Plan {
    /// Stop the action Git is in the middle of.
    Stop(&'static str),
    /// Move a branch that isn't checked out.
    MoveBranch { name: String, tip: String },
    /// Put back files, the staging area and the open branch.
    Checkout {
        restore: snapshot::Restore,
        tip: String,
    },
    /// Put the stash back in the list and leave the files alone.
    StashOnly,
    /// Everything else is one Git command.
    Simple,
}

struct Planned {
    plan: Plan,
    summary: String,
    /// Newer commits that leave the branch. They stay in the recovery point Undo saves.
    newer: Vec<String>,
    /// The branch's current commit, which the person confirms when there are newer commits.
    token: Option<String>,
}

fn titles(repo: &Repo, range: &str) -> Vec<String> {
    repo.run()
        .args(["log", "--pretty=format:%h %s", "-n", "50", range, "--"])
        .run()
        .map(|out| out.lines())
        .unwrap_or_default()
}

fn count(number: usize, one: &str) -> String {
    format!("{number} {one}{}", if number == 1 { "" } else { "s" })
}

fn simple(summary: String) -> Result<Planned, String> {
    Ok(Planned {
        plan: Plan::Simple,
        summary,
        newer: Vec::new(),
        token: None,
    })
}

fn plan(repo: &Repo, point: &GitRecoveryPoint) -> Result<Planned, String> {
    match &point.undo {
        Undo::DeletedBranch { name, oid, .. } => match repo.oid(&format!("refs/heads/{name}")) {
            Some(here) if here == *oid => Err(format!("{name} is already back.")),
            Some(_) => Err(format!(
                "There is another branch named {name} now. Rename it first."
            )),
            None => simple(format!(
                "Bring back branch {name} at {}.",
                &oid[..oid.len().min(7)]
            )),
        },
        Undo::RenamedBranch { from, to } => {
            if repo.oid(&format!("refs/heads/{to}")).is_none() {
                return Err(format!("There is no branch named {to} any more."));
            }
            if repo.oid(&format!("refs/heads/{from}")).is_some() {
                return Err(format!("There is another branch named {from} now."));
            }
            simple(format!(
                "Rename {to} back to {from}. Its newer commits stay."
            ))
        }
        Undo::DeletedTag { name, oid } => match repo.oid(&format!("refs/tags/{name}")) {
            Some(here) if here == *oid => Err(format!("{name} is already back.")),
            Some(_) => Err(format!("There is another tag named {name} now.")),
            None => simple(format!("Bring back tag {name}.")),
        },
        Undo::RemovedRemote { name, .. } => {
            if repo.ask(["remote", "get-url", name]).is_some() {
                return Err(format!("There is a remote named {name} now."));
            }
            simple(format!(
                "Add {name} again with its settings. Fetch afterwards to see its branches."
            ))
        }
        Undo::DroppedStash { stash } => {
            if stash_is_listed(repo, &stash.oid) {
                return Err("That stash is already back in the list.".into());
            }
            simple("Put the stash back in the list. Your files stay as they are.".into())
        }
        Undo::ForcePush {
            remote,
            branch,
            before,
            ..
        } => {
            if before.is_empty() {
                return Err(format!(
                    "{branch} was new on {remote}, so there is nothing to put back. Delete it there if you don’t want it."
                ));
            }
            simple(format!(
                "Push the earlier commits back to {remote}/{branch}. This stops if someone has pushed there since. Your local branch stays as it is."
            ))
        }
        Undo::RemovedWorktree { path, branch, .. } => {
            if Path::new(path).exists() {
                return Err(format!("There is something at {path} now. Move it first."));
            }
            if let Some(name) = branch {
                if occupied(repo, name) {
                    return Err(format!("{name} is open in another worktree now."));
                }
            }
            simple(format!(
                "Create the worktree at {path} again, with the changes that weren’t committed."
            ))
        }
        Undo::History { before, after, .. } => plan_history(repo, point, before, after.as_ref()),
    }
}

fn plan_history(
    repo: &Repo,
    point: &GitRecoveryPoint,
    before: &Snapshot,
    after: Option<&Snapshot>,
) -> Result<Planned, String> {
    if let Some(what) = repo.unfinished() {
        let mine = after.is_none()
            && waiting(repo).is_some_and(|open| open.id == point.id)
            && (what == "rebase" || repo.head().as_deref() == Some(before.head.as_str()));
        if !mine {
            return Err(format!("Finish or stop the {what} in progress first."));
        }
        return Ok(Planned {
            plan: Plan::Stop(what),
            summary: format!("Stop the {what} and go back to where you started."),
            newer: Vec::new(),
            token: None,
        });
    }

    let open = repo.branch();
    if open != point.branch {
        // Nothing in this checkout belongs to that branch now, so only move the branch.
        let Some(name) = &point.branch else {
            return Err("This was done outside a branch. Check out that commit first.".into());
        };
        let switch = || format!("Switch to {name} first, then undo.");
        let tip = repo
            .oid(&format!("refs/heads/{name}"))
            .ok_or_else(|| format!("There is no branch named {name} any more."))?;
        if tip == before.head {
            return Err(format!("{name} is already back where it was."));
        }
        let after = after.ok_or_else(switch)?;
        if occupied(repo, name) {
            return Err(format!(
                "{name} is open in another worktree. Undo it there."
            ));
        }
        if before.files.is_some() || before.index.is_some() {
            return Err(switch());
        }
        return Ok(Planned {
            newer: titles(repo, &format!("{}..{tip}", after.head)),
            token: (tip != after.head).then(|| tip.clone()),
            summary: format!(
                "Move {name} back to {}. Your files stay as they are.",
                &before.head[..7]
            ),
            plan: Plan::MoveBranch {
                name: name.clone(),
                tip,
            },
        });
    }

    let now = snapshot::take(repo)?;
    // An action that was finished in Terminal has no copy of how it ended.
    let ended;
    let after = match after {
        Some(after) => after,
        None => {
            ended = Snapshot {
                head: if repo.oid("HEAD^").as_deref() == Some(before.head.as_str()) {
                    now.head.clone()
                } else {
                    before.head.clone()
                },
                ..Default::default()
            };
            &ended
        }
    };
    let moved = now.head != after.head;
    if now == *before && !matches!(&point.undo, Undo::History { stash: Some(_), .. }) {
        return Err("Everything is already back where it was.".into());
    }
    // With newer commits, go back from the newest one. Uncommitted edits still count as new.
    let committed = Snapshot {
        head: now.head.clone(),
        ..Default::default()
    };
    let restore = snapshot::plan(repo, &now, if moved { &committed } else { after }, before)?;
    if let Undo::History { stash: Some(_), .. } = &point.undo {
        if moved || !restore.changed_since.is_empty() {
            return Ok(Planned {
                plan: Plan::StashOnly,
                summary: "Put the stash back in the list. Your files changed since then, so they stay as they are."
                    .into(),
                newer: Vec::new(),
                token: None,
            });
        }
    }
    if !restore.changed_since.is_empty() {
        return Err(format!(
            "You changed {} since then. Commit or stash that first.",
            name_files(restore.changed_since.iter().map(String::as_str))
        ));
    }
    let mut summary = if now.head == before.head {
        String::from("Your branch stays where it is.")
    } else {
        format!(
            "Move {} back to {}.",
            open.as_deref().unwrap_or("HEAD"),
            &before.head[..7]
        )
    };
    let (written, deleted) = restore.written_and_deleted();
    if written.is_empty() && deleted.is_empty() {
        summary.push_str(" Your files stay as they are.");
    }
    for (verb, files) in [("Restore", written), ("Delete", deleted)] {
        if !files.is_empty() {
            summary.push_str(&format!(
                " {verb} {}: {}.",
                count(files.len(), "file"),
                name_files(files.iter().map(String::as_str))
            ));
        }
    }
    Ok(Planned {
        newer: if moved {
            titles(repo, &format!("{}..{}", after.head, now.head))
        } else {
            Vec::new()
        },
        token: moved.then(|| now.head.clone()),
        summary,
        plan: Plan::Checkout {
            restore,
            tip: now.head,
        },
    })
}

fn stash_is_listed(repo: &Repo, oid: &str) -> bool {
    repo.run()
        .args(["stash", "list", "--format=%H"])
        .run()
        .is_ok_and(|out| out.lines().iter().any(|line| line == oid))
}

/// Whether a branch is checked out in another worktree.
pub(crate) fn occupied(repo: &Repo, branch: &str) -> bool {
    repo.branch().as_deref() != Some(branch)
        && repo
            .ask([
                "for-each-ref",
                "--format=%(worktreepath)",
                &format!("refs/heads/{branch}"),
            ])
            .is_some()
}

fn find(repo: &Repo, id: &str) -> Result<GitRecoveryPoint, String> {
    load(repo)?
        .into_iter()
        .find(|point| point.id == id)
        .ok_or_else(|| "That recovery point is gone.".into())
}

/// Says what Undo will do before it runs.
pub(crate) fn preview_undo(root: &Path, id: &str) -> Result<GitActionPreview, String> {
    let repo = Repo::read(root)?;
    let point = find(&repo, id)?;
    let title = format!("Undo: {}", point.action);
    Ok(match plan(&repo, &point) {
        Ok(planned) => GitActionPreview {
            title,
            summary: planned.summary,
            warnings: if planned.token.is_some() {
                vec![format!(
                    "The branch has {} since then. Misty saves a recovery point first, so you can bring them back.",
                    if planned.newer.is_empty() {
                        "changed".to_owned()
                    } else {
                        count(planned.newer.len(), "newer commit")
                    }
                )]
            } else {
                Vec::new()
            },
            affected_commits: planned.newer,
            creates_recovery_point: true,
            changes_files: match &planned.plan {
                Plan::Stop(_) => true,
                Plan::Checkout { restore, .. } => restore.paths().next().is_some(),
                _ => false,
            },
            token: planned.token,
            ..Default::default()
        },
        Err(reason) => GitActionPreview {
            title,
            blocked: Some(reason),
            ..Default::default()
        },
    })
}

/// Takes back one action. `seen` is the branch's commit from the preview, needed when it has newer
/// commits. The result's recovery point undoes the Undo.
pub fn undo_recovery_point(
    root: &Path,
    id: &str,
    seen: Option<&str>,
) -> Result<GitMutationResult, String> {
    let repo = Repo::write_files(root)?;
    let point = find(&repo, id)?;
    let planned = plan(&repo, &point)?;
    if let Some(token) = &planned.token {
        if seen != Some(token.as_str()) {
            return Err(
                "The branch has newer commits since then. Review them before undoing this.".into(),
            );
        }
    }
    let action = format!("Undo: {}", point.action);
    let done = |outcome: &str| GitMutationResult {
        sha: repo.head(),
        outcome: Some(outcome.to_owned()),
        ..Default::default()
    };
    let result = match (planned.plan, &point.undo) {
        (Plan::Stop(what), _) => return stop(&repo, what),
        (
            Plan::StashOnly,
            Undo::History {
                stash: Some(stash), ..
            },
        )
        | (Plan::Simple, Undo::DroppedStash { stash }) => {
            restore_stash(&repo, stash)?;
            done("The stash is back in the list.")
        }
        (Plan::MoveBranch { name, tip }, Undo::History { before, .. }) => {
            let at = |head: &str| Snapshot {
                head: head.to_owned(),
                ..Default::default()
            };
            let saved = save_on(
                &repo,
                &action,
                Some(name.clone()),
                Undo::History {
                    before: at(&tip),
                    after: Some(at(&before.head)),
                    return_to: None,
                    stash: None,
                },
            )?;
            repo.run()
                .args(["update-ref", "-m", &action])
                .args([&format!("refs/heads/{name}"), &before.head, &tip])
                .run()
                .map_err(|e| e.plain(None))?;
            GitMutationResult {
                recovery_point: Some(saved),
                ..done(&format!("Moved {name} back."))
            }
        }
        (
            Plan::Checkout { restore, tip },
            Undo::History {
                before,
                return_to,
                stash,
                ..
            },
        ) => record(&repo, &action, None, || {
            snapshot::apply(&repo, &restore)?;
            if tip != before.head {
                repo.run()
                    .args(["update-ref", "-m", &action, "HEAD", &before.head, &tip])
                    .run()
                    .map_err(|e| e.plain(None))?;
            }
            for leftover in ["SQUASH_MSG", "MERGE_MSG"] {
                let _ = std::fs::remove_file(repo.git_dir.join(leftover));
            }
            if let Some(stash) = stash {
                restore_stash(&repo, stash)?;
            }
            Ok(done(
                return_to
                    .as_deref()
                    .map_or("Your branch and files are back.", |_| {
                        "Your branch is back."
                    }),
            ))
        })?,
        (
            Plan::Simple,
            Undo::DeletedBranch {
                name,
                oid,
                settings,
            },
        ) => {
            repo.run()
                .args(["branch", "--no-track", "--", name, oid])
                .run()
                .map_err(|e| e.plain(None))?;
            for (key, value) in settings {
                let _ = repo.run().args(["config", "--local", key, value]).run();
            }
            done(&format!("Branch {name} is back."))
        }
        (Plan::Simple, Undo::RenamedBranch { from, to }) => {
            repo.run()
                .args(["branch", "-m", "--", to, from])
                .run()
                .map_err(|e| e.plain(None))?;
            done(&format!("The branch is called {from} again."))
        }
        (Plan::Simple, Undo::RemovedRemote { name, settings }) => {
            for (key, value) in settings {
                repo.run()
                    .args(["config", "--local", "--add", key, value])
                    .run()
                    .map_err(|e| e.plain(None))?;
            }
            done(&format!("{name} is back."))
        }
        (Plan::Simple, Undo::DeletedTag { name, oid }) => {
            let empty = "0".repeat(oid.len());
            repo.run()
                .args(["update-ref", &format!("refs/tags/{name}"), oid, &empty])
                .run()
                .map_err(|e| e.plain(None))?;
            done(&format!("Tag {name} is back."))
        }
        (
            Plan::Simple,
            Undo::ForcePush {
                remote,
                branch,
                before,
                after,
            },
        ) => {
            repo.run()
                .person_remote()
                .with_hooks()
                .arg("push")
                .arg(format!("--force-with-lease=refs/heads/{branch}:{after}"))
                .args([remote.as_str(), &format!("{before}:refs/heads/{branch}")])
                .run()
                .map_err(|e| {
                    if e.stderr().contains("stale info") {
                        format!("Someone has pushed to {remote}/{branch} since then, so Misty left it alone.")
                    } else {
                        e.plain(Some(remote))
                    }
                })?;
            done(&format!("{remote}/{branch} has its earlier commits again."))
        }
        (
            Plan::Simple,
            Undo::RemovedWorktree {
                path,
                branch,
                before,
            },
        ) => {
            restore_worktree(&repo, path, branch.as_deref(), before)?;
            done("The worktree is back.")
        }
        _ => return Err("Misty can't undo this action.".into()),
    };
    // Bringing the branch back also brings back where the person was.
    if let Undo::History {
        return_to: Some(name),
        ..
    } = &point.undo
    {
        let _ = repo
            .run()
            .timeout(LONG)
            .args(["switch", "--no-guess", name])
            .run();
    }
    forget(&repo, id);
    Ok(result)
}

fn restore_stash(repo: &Repo, stash: &SavedStash) -> Result<(), String> {
    if stash_is_listed(repo, &stash.oid) {
        return Ok(());
    }
    repo.run()
        .args(["stash", "store", "-m", &stash.message, &stash.oid])
        .run()
        .map(|_| ())
        .map_err(|e| e.plain(None))
}

fn restore_worktree(
    repo: &Repo,
    path: &str,
    branch: Option<&str>,
    before: &Snapshot,
) -> Result<(), String> {
    let run = repo.run().timeout(LONG).args(["worktree", "add"]);
    let run = match branch {
        Some(name) if repo.oid(&format!("refs/heads/{name}")).is_some() => {
            run.args(["--", path, name])
        }
        Some(name) => run.args(["-b", name, "--", path, &before.head]),
        None => run.args(["--detach", "--", path, &before.head]),
    };
    run.run().map_err(|e| e.plain(None))?;
    let restored = Repo::write_files(Path::new(path))?;
    let now = snapshot::take(&restored)?;
    let start = Snapshot {
        head: before.head.clone(),
        ..Default::default()
    };
    snapshot::apply(&restored, &snapshot::plan(&restored, &now, &start, before)?)
}

/// Stops the action in progress and goes back to where it started. What the person had done to
/// resolve it stays in a recovery point.
pub(crate) fn stop(repo: &Repo, what: &str) -> Result<GitMutationResult, String> {
    let open = waiting(repo);
    let return_to = open.as_ref().and_then(|point| match &point.undo {
        Undo::History { return_to, .. } => return_to.clone(),
        _ => None,
    });
    let before = snapshot::take(repo)?;
    repo.run()
        .timeout(LONG)
        .args([what, "--abort"])
        .run()
        .map_err(|e| e.plain(None))?;
    if let Some(name) = return_to {
        let _ = repo
            .run()
            .timeout(LONG)
            .args(["switch", "--no-guess", &name])
            .run();
    }
    if let Some(point) = open {
        forget(repo, &point.id);
    }
    // A rebase stops on another commit, so its unfinished files come back as a branch.
    let now = snapshot::take(repo)?;
    let kept = if let (Some(tree), true) = (&before.files, before.head != now.head) {
        let commit = repo
            .run()
            .args(["commit-tree", tree, "-p", &before.head])
            .args(["-m", &format!("Unfinished {what}")])
            .run()
            .map_err(|e| e.plain(None))?
            .text();
        Some(save(
            repo,
            &format!("Stop {what}"),
            Undo::DeletedBranch {
                name: format!("recovered/{what}-{}", &commit[..7]),
                oid: commit,
                settings: Vec::new(),
            },
        )?)
    } else if before.files.is_some() {
        let point = save(
            repo,
            &format!("Stop {what}"),
            Undo::History {
                before,
                after: Some(now),
                return_to: None,
                stash: None,
            },
        )?;
        Some(point)
    } else {
        None
    };
    Ok(GitMutationResult {
        sha: repo.head(),
        recovery_point: kept,
        outcome: Some(format!("Stopped the {what}.")),
        ..Default::default()
    })
}

#[cfg(test)]
#[path = "git_recovery_tests.rs"]
mod tests;
