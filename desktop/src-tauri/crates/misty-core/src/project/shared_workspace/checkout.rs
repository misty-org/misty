//! The Git side of a shared turn, in the order the plan sets: the person's own edits are saved under their name, the
//! shared branch is caught up with, and after the agent worked its changes are checked for secrets, saved and
//! pushed. Nothing here ever forces a push, touches another branch, or drops files.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{now_ms, secrets, Place, SharedWorkspace};
use crate::project::git::{name_files, nul_list, CheckoutGuard, Failure, Repo, LONG};
use crate::project::git_address::remote_key;
use crate::project::git_remote::git_clone;
use crate::project::scrub;

const PUSH_TRIES: usize = 4;
const LOCK_WAIT: Duration = Duration::from_secs(120);
/// Larger files are treated as binary, so a huge one never fills the memory.
const BIG_FILE: &str = "core.bigFileThreshold=8m";

/// Why a turn can't go on. The files stay as they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// The project isn't here, or not in a state to work in.
    Missing(String),
    Pull(String),
    Push(String),
    /// Names of files only, never what is in them.
    Secret(Vec<String>),
    SetupChanged,
}

impl Stopped {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Missing(_) => "checkout_missing",
            Self::Pull(_) => "pull_failed",
            Self::Push(_) => "push_failed",
            Self::Secret(_) => "secret_found",
            Self::SetupChanged => "setup_changed",
        }
    }

    /// One plain sentence for everyone in the workspace.
    pub fn words(&self) -> String {
        match self {
            Self::Missing(why) | Self::Pull(why) | Self::Push(why) => why.clone(),
            Self::Secret(files) => format!(
                "Something that looks like a key or password is in {}. Nothing was pushed.",
                name_files(files.iter().map(String::as_str))
            ),
            Self::SetupChanged => {
                "The setup steps or agent settings changed, so they have to be approved again."
                    .into()
            }
        }
    }

    pub fn reason(&self) -> String {
        format!("{}: {}", self.code(), self.words())
    }
}

/// What this computer has of the project, and why it can't be used yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectHere {
    pub folder: Option<PathBuf>,
    pub problem: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saved {
    /// The newest commit of the shared branch, once it was pushed.
    pub commit: Option<String>,
    pub files: usize,
}

type Stop = fn(String) -> Stopped;

/// One line for the person, without a sign-in in it.
fn words(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    scrub::words(&flat).chars().take(400).collect()
}

fn remote_name(workspace: &SharedWorkspace) -> String {
    remote_key(&workspace.repo_url).unwrap_or_else(|| "the repository".into())
}

fn shared_ref(workspace: &SharedWorkspace) -> String {
    format!("refs/remotes/origin/{}", workspace.branch)
}

fn same_remote(found: &str, wanted: &str) -> bool {
    match (remote_key(found), remote_key(wanted)) {
        (Some(found), Some(wanted)) => found.eq_ignore_ascii_case(&wanted),
        _ => found == wanted,
    }
}

fn git_name_problem(repo: &Repo) -> Option<String> {
    let known = |key: &str| repo.ask(["config", "--get", key]).is_some();
    (!known("user.name") || !known("user.email")).then(|| {
        "Git doesn\u{2019}t know your name on this computer. Run `git config --global user.name \"Your Name\"` and \
`git config --global user.email you@example.com` once in Terminal."
            .to_owned()
    })
}

fn problem_with(repo: &Repo, workspace: &SharedWorkspace) -> Option<String> {
    let url = repo
        .ask(["remote", "get-url", "origin"])
        .unwrap_or_default();
    if !same_remote(&url, &workspace.repo_url) {
        return Some(
            "The project here belongs to another repository. Remove it and get it again.".into(),
        );
    }
    if repo.branch().as_deref() != Some(workspace.branch.as_str()) {
        return Some(format!(
            "The project here isn\u{2019}t on the shared branch {} anymore. Switch back to it.",
            workspace.branch
        ));
    }
    if let Some(what) = repo.unfinished() {
        return Some(format!(
            "Finish or stop the {what} in progress in the project first."
        ));
    }
    git_name_problem(repo)
}

/// Looks at the project here without changing anything.
pub fn look(place: &Place, workspace: &SharedWorkspace) -> ProjectHere {
    let Some(folder) = place.checkout() else {
        return ProjectHere::default();
    };
    let problem = match Repo::read(&folder) {
        Ok(repo) => problem_with(&repo, workspace),
        Err(why) => Some(why),
    };
    ProjectHere {
        folder: Some(folder),
        problem,
    }
}

/// Gets the project with the person's own access to it, on the shared branch. The branch is made from the base
/// branch when nobody made it yet. Also finds out now whether they can push, rather than after their first turn.
pub fn get(place: &Place, workspace: &SharedWorkspace) -> Result<PathBuf, String> {
    workspace.checked()?;
    get_from(place, workspace)
}

pub(super) fn get_from(place: &Place, workspace: &SharedWorkspace) -> Result<PathBuf, String> {
    let target = place.checkout_for(workspace);
    if let Some(root) = place
        .checkout()
        .or_else(|| target.is_dir().then(|| target.clone()))
    {
        let guard = CheckoutGuard::wait(&root, LOCK_WAIT)?;
        guard.share(|| -> Result<(), String> {
            let repo = Repo::write_files(&root)?;
            if let Some(problem) = problem_with(&repo, workspace) {
                return Err(problem);
            }
            can_push(&repo, workspace)
        })?;
        place.remember(workspace, &root)?;
        return Ok(root);
    }
    let failed = |error: std::io::Error| {
        format!("Misty couldn\u{2019}t make a folder for the project: {error}")
    };
    std::fs::create_dir_all(place.dir()).map_err(failed)?;
    clear_leftovers(place.dir());
    let copy = git_clone(
        place.dir(),
        &workspace.repo_url,
        Some(&format!("{UNFINISHED}{}", now_ms())),
    )
    .map_err(|why| words(&why))?;
    if let Err(why) = start_branch(&copy, workspace) {
        let _ = std::fs::remove_dir_all(&copy);
        return Err(why);
    }
    place.remember(workspace, &target)?;
    std::fs::rename(&copy, &target).map_err(failed)?;
    Ok(target)
}

const UNFINISHED: &str = "getting-";

/// Copies that were cut off, such as by a restart. Nobody could have worked in them.
fn clear_leftovers(folder: &Path) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(UNFINISHED) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn start_branch(root: &Path, workspace: &SharedWorkspace) -> Result<(), String> {
    let repo = Repo::write_files(root)?;
    let shared = shared_ref(workspace);
    fetch(&repo, workspace, Stopped::Pull).map_err(|stopped| stopped.words())?;
    let there = repo.oid(&shared).is_some();
    let start = if there {
        shared.clone()
    } else {
        format!("refs/remotes/origin/{}", workspace.base_branch)
    };
    if repo.oid(&start).is_none() {
        return Err(format!(
            "The branch {} isn\u{2019}t in the repository.",
            workspace.base_branch
        ));
    }
    repo.run()
        .timeout(LONG)
        .args([
            "checkout",
            "--quiet",
            "--no-track",
            "-B",
            &workspace.branch,
            &start,
        ])
        .run()
        .map_err(|failure| words(&failure.plain(None)))?;
    if there {
        can_push(&repo, workspace)?;
    } else {
        push_once(&repo, workspace, false)
            .map_err(|failure| words(&failure.push_error(&remote_name(workspace))))?;
    }
    follow_remote(&repo, workspace);
    Ok(())
}

/// So the project's own Git view shows what is ahead and behind.
fn follow_remote(repo: &Repo, workspace: &SharedWorkspace) {
    let to = format!("--set-upstream-to=origin/{}", workspace.branch);
    let _ = repo.run().args(["branch", &to, &workspace.branch]).run();
}

fn can_push(repo: &Repo, workspace: &SharedWorkspace) -> Result<(), String> {
    match push_once(repo, workspace, true) {
        Err(failure) if !someone_was_first(&failure) => {
            Err(words(&failure.push_error(&remote_name(workspace))))
        }
        _ => Ok(()),
    }
}

/// The only push there is: this branch to the same branch, without force, and none of the repository's hooks.
fn push_once(repo: &Repo, workspace: &SharedWorkspace, dry: bool) -> Result<(), Failure> {
    let to = format!("HEAD:refs/heads/{}", workspace.branch);
    let mut run = repo.run().person_remote().timeout(LONG).args([
        "push",
        "--no-verify",
        "--no-follow-tags",
        "--recurse-submodules=no",
    ]);
    if dry {
        run = run.arg("--dry-run");
    }
    run.args(["origin", &to]).run().map(drop)
}

fn someone_was_first(failure: &Failure) -> bool {
    let said = failure.stderr().to_ascii_lowercase();
    [
        "fetch first",
        "non-fast-forward",
        "cannot lock ref",
        "failed to update ref",
        "reference already exists",
    ]
    .iter()
    .any(|sign| said.contains(sign))
}

fn fetch(repo: &Repo, workspace: &SharedWorkspace, stop: Stop) -> Result<(), Stopped> {
    let shared = shared_ref(workspace);
    let before = repo.oid(&shared);
    let rewritten = || {
        stop(format!(
            "Someone rewrote the history of {}. Misty doesn\u{2019}t replace the work here by itself.",
            workspace.branch
        ))
    };
    // Without a plus, so a branch someone rewrote is refused rather than followed.
    // Use `--no-progress` instead of `--quiet` so Git still reports `[rejected]` /
    // `(non-fast-forward)` on stderr when a remote branch was force-pushed.
    let refs = format!("refs/heads/{}:{shared}", workspace.branch);
    let fetched = repo
        .run()
        .person_remote()
        .timeout(LONG)
        .args([
            "fetch",
            "--no-progress",
            "--no-tags",
            "--no-recurse-submodules",
            "origin",
            &refs,
        ])
        .run();
    let Err(failure) = fetched else {
        // The person's own Git settings may allow what the line above refuses.
        return match before {
            Some(before) if !contains(repo, &before, &shared) => {
                let _ = repo.run().args(["update-ref", &shared, &before]).run();
                Err(rewritten())
            }
            _ => Ok(()),
        };
    };
    let said = failure.stderr().to_ascii_lowercase();
    if said.contains("couldn't find remote ref") {
        return if before.is_none() {
            Ok(())
        } else {
            Err(stop(format!(
                "The shared branch {} is gone from the repository.",
                workspace.branch
            )))
        };
    }
    if said.contains("non-fast-forward") || said.contains("[rejected]") {
        return Err(rewritten());
    }
    Err(stop(words(&failure.plain(Some(&remote_name(workspace))))))
}

fn contains(repo: &Repo, older: &str, newer: &str) -> bool {
    repo.run()
        .args(["merge-base", "--is-ancestor", older, newer])
        .ok()
}

/// Brings the branch up to what everyone else pushed. The person's own commits that aren't pushed yet go on top.
fn catch_up(repo: &Repo, workspace: &SharedWorkspace, stop: Stop) -> Result<(), Stopped> {
    fetch(repo, workspace, stop)?;
    let shared = shared_ref(workspace);
    if repo.oid(&shared).is_none() || contains(repo, &shared, "HEAD") {
        return Ok(());
    }
    if contains(repo, "HEAD", &shared) {
        return repo
            .run()
            .timeout(LONG)
            .args([
                "merge",
                "--ff-only",
                "--no-overwrite-ignore",
                "--quiet",
                &shared,
            ])
            .run()
            .map(drop)
            .map_err(|failure| stop(words(&failure.plain(None))));
    }
    let rebased = repo
        .run()
        .timeout(LONG)
        .args([
            "-c",
            "commit.gpgSign=false",
            "rebase",
            "--quiet",
            "--no-autostash",
            "--no-verify",
            &shared,
        ])
        .run();
    let Err(failure) = rebased else { return Ok(()) };
    let conflicts = repo.conflicts();
    if repo.unfinished().is_some() {
        let _ = repo.run().timeout(LONG).args(["rebase", "--abort"]).run();
    }
    Err(stop(if conflicts.is_empty() {
        words(&failure.plain(None))
    } else {
        format!(
            "Your changes and a teammate\u{2019}s touch the same lines in {}. Your files are as you left them.",
            name_files(conflicts.iter().map(String::as_str))
        )
    }))
}

fn listed(repo: &Repo, args: &[&str], stop: Stop) -> Result<Vec<String>, Stopped> {
    repo.run()
        .timeout(LONG)
        .args(args)
        .run()
        // Between commits `log` may add a line break.
        .map(|out| {
            nul_list(&out.raw())
                .into_iter()
                .map(|name| name.trim_start_matches('\n').to_owned())
                .filter(|name| !name.is_empty())
                .collect()
        })
        .map_err(|failure| stop(words(&failure.plain(None))))
}

fn patch(repo: &Repo, args: &[&str], stop: Stop) -> Result<String, Stopped> {
    repo.run()
        .timeout(LONG)
        .args(["-c", BIG_FILE])
        .args(args)
        .args([
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--no-renames",
            "--unified=0",
            "--src-prefix=a/",
            "--dst-prefix=b/",
        ])
        .run()
        .map(|out| out.raw())
        .map_err(|failure| stop(words(&failure.plain(None))))
}

/// Refuses any newly staged or outgoing-added paths that match `.gitignore` rules (for example
/// when an agent ran `git add -f <ignored>` or committed an ignored file itself).
fn check_ignored(repo: &Repo, added: &[String], stop: Stop) -> Result<(), Stopped> {
    let mut unique: Vec<&str> = Vec::new();
    for path in added {
        let trimmed = path.trim();
        if !trimmed.is_empty() && !unique.contains(&trimmed) {
            unique.push(trimmed);
        }
    }
    if unique.is_empty() {
        return Ok(());
    }
    let mut stdin = unique.join("\0");
    stdin.push('\0');
    match repo
        .run()
        .timeout(LONG)
        .args(["check-ignore", "--no-index", "--stdin", "-z"])
        .input(stdin)
        .run()
    {
        Ok(out) => {
            let mut ignored: Vec<String> = Vec::new();
            for path in nul_list(&out.raw()) {
                let path = path.trim_start_matches('\n').to_owned();
                if !path.is_empty() && !ignored.contains(&path) {
                    ignored.push(path);
                }
            }
            if ignored.is_empty() {
                Ok(())
            } else {
                Err(stop(format!(
                    "Ignored files ({}) cannot be committed or pushed to the shared branch. Nothing was pushed.",
                    name_files(ignored.iter().map(String::as_str))
                )))
            }
        }
        Err(failure) if failure.exited_with(1) => Ok(()),
        Err(failure) => Err(stop(words(&failure.plain(None)))),
    }
}

/// Saves every change that isn't ignored, unless a secret or force-staged ignored file is among
/// them. Then nothing is saved and the files stay. Answers how many files were saved.
fn commit(repo: &Repo, message: &str, stop: Stop) -> Result<usize, Stopped> {
    let run = |args: &[&str]| repo.run().timeout(LONG).args(args).run();
    run(&["add", "--all", "--", "."]).map_err(|failure| stop(words(&failure.plain(None))))?;
    let all = listed(
        repo,
        &["diff", "--cached", "--name-only", "--no-renames", "-z"],
        stop,
    )?;
    if all.is_empty() {
        return Ok(0);
    }
    let added = listed(
        repo,
        &[
            "diff",
            "--cached",
            "--name-only",
            "--no-renames",
            "--diff-filter=A",
            "-z",
        ],
        stop,
    )?;
    if let Err(err) = check_ignored(repo, &added, stop) {
        let _ = run(&["reset", "--quiet"]);
        return Err(err);
    }
    let kept = listed(
        repo,
        &[
            "diff",
            "--cached",
            "--name-only",
            "--no-renames",
            "--diff-filter=d",
            "-z",
        ],
        stop,
    )?;
    let found = secrets::found(&kept, &patch(repo, &["diff", "--cached"], stop)?);
    if !found.is_empty() {
        let _ = run(&["reset", "--quiet"]);
        return Err(Stopped::Secret(found));
    }
    let message = if message.is_empty() {
        format!("Edit {}", name_files(all.iter().map(String::as_str)))
    } else {
        message.to_owned()
    };
    repo.run()
        .timeout(LONG)
        .args([
            "commit",
            "--quiet",
            "--no-verify",
            "--no-gpg-sign",
            "--file=-",
        ])
        .input(message)
        .run()
        .map_err(|failure| stop(words(&failure.plain(None))))?;
    Ok(all.len())
}

/// Commits the agent made by itself never went through `commit`, so everything that would leave is looked at again.
fn check_outgoing(repo: &Repo, range: &str) -> Result<(), Stopped> {
    let added = listed(
        repo,
        &[
            "log",
            "--format=",
            "--name-only",
            "--no-renames",
            "--diff-merges=first-parent",
            "--diff-filter=A",
            "-z",
            range,
        ],
        Stopped::Push,
    )?;
    check_ignored(repo, &added, Stopped::Push)?;
    let names = listed(
        repo,
        &[
            "log",
            "--format=",
            "--name-only",
            "--no-renames",
            "--diff-merges=first-parent",
            "--diff-filter=d",
            "-z",
            range,
        ],
        Stopped::Push,
    )?;
    let text = patch(
        repo,
        &[
            "log",
            "--format=",
            "--patch",
            "--diff-merges=first-parent",
            range,
        ],
        Stopped::Push,
    )?;
    let found = secrets::found(&names, &text);
    if found.is_empty() {
        Ok(())
    } else {
        Err(Stopped::Secret(found))
    }
}

fn outgoing(repo: &Repo, workspace: &SharedWorkspace) -> String {
    let shared = shared_ref(workspace);
    if repo.oid(&shared).is_some() {
        format!("{shared}..HEAD")
    } else {
        format!("refs/remotes/origin/{}..HEAD", workspace.base_branch)
    }
}

/// Pushes what is saved. When someone pushed in between, their work comes in first and it is tried again.
fn send(repo: &Repo, workspace: &SharedWorkspace) -> Result<Option<String>, Stopped> {
    if repo.branch().as_deref() != Some(workspace.branch.as_str()) {
        return Err(Stopped::Push(format!(
            "The project isn\u{2019}t on the shared branch {} anymore.",
            workspace.branch
        )));
    }
    check_outgoing(repo, &outgoing(repo, workspace))?;
    let shared = shared_ref(workspace);
    for tried in 1.. {
        if repo.oid(&shared).is_some() && contains(repo, "HEAD", &shared) {
            break;
        }
        let Err(failure) = push_once(repo, workspace, false) else {
            break;
        };
        if tried >= PUSH_TRIES || !someone_was_first(&failure) {
            return Err(Stopped::Push(words(
                &failure.push_error(&remote_name(workspace)),
            )));
        }
        catch_up(repo, workspace, Stopped::Push)?;
    }
    Ok(repo.head())
}

/// Works in the checkout while no other Misty program changes it.
fn in_checkout<T>(
    place: &Place,
    workspace: &SharedWorkspace,
    stop: Stop,
    work: impl FnOnce(&Repo) -> Result<T, Stopped>,
) -> Result<T, Stopped> {
    let Some(root) = place.checkout() else {
        return Err(Stopped::Missing(
            "The project isn\u{2019}t on this computer yet.".into(),
        ));
    };
    let guard = CheckoutGuard::wait(&root, LOCK_WAIT).map_err(stop)?;
    guard.share(|| {
        let repo = Repo::write_files(&root).map_err(stop)?;
        if let Some(problem) = problem_with(&repo, workspace) {
            return Err(Stopped::Missing(problem));
        }
        work(&repo)
    })
}

/// Before the agent starts: saves what the person typed under their own name, then catches up with everyone else.
pub fn begin_turn(place: &Place, workspace: &SharedWorkspace) -> Result<PathBuf, Stopped> {
    workspace.checked_branches().map_err(Stopped::Missing)?;
    in_checkout(place, workspace, Stopped::Pull, |repo| {
        commit(repo, "", Stopped::Pull)?;
        catch_up(repo, workspace, Stopped::Pull)?;
        Ok(repo.top.clone())
    })
}

/// After the agent stopped, however it ended: saves what it did and pushes it to the shared branch.
pub fn finish_turn(
    place: &Place,
    workspace: &SharedWorkspace,
    message: &str,
) -> Result<Saved, Stopped> {
    workspace.checked_branches().map_err(Stopped::Missing)?;
    in_checkout(place, workspace, Stopped::Push, |repo| {
        let files = commit(repo, message, Stopped::Push)?;
        Ok(Saved {
            commit: send(repo, workspace)?,
            files,
        })
    })
    .map_err(|stopped| match stopped {
        // The agent left the checkout in this state, so the work can't be sent.
        Stopped::Missing(why) => Stopped::Push(why),
        other => other,
    })
}

/// The newest commit here, to tell whether a turn made one.
pub fn head(place: &Place) -> Option<String> {
    Repo::read(&place.checkout()?).ok()?.head()
}

/// Sends what the person typed without waiting for their turn.
pub fn save_edits(place: &Place, workspace: &SharedWorkspace) -> Result<Saved, Stopped> {
    workspace.checked_branches().map_err(Stopped::Missing)?;
    in_checkout(place, workspace, Stopped::Push, |repo| {
        let files = commit(repo, "", Stopped::Push)?;
        catch_up(repo, workspace, Stopped::Pull)?;
        Ok(Saved {
            commit: send(repo, workspace)?,
            files,
        })
    })
}

/// Work that is only on this computer, in words, so it is never deleted by accident.
pub fn unsent(place: &Place, workspace_branch: &str) -> Option<String> {
    let root = place.checkout()?;
    let Ok(repo) = Repo::read(&root) else {
        return Some("Misty can\u{2019}t tell whether everything in the project was sent.".into());
    };
    let edited = repo
        .run()
        .args(["status", "--porcelain", "-z", "--untracked-files=all"])
        .run()
        .map_or(true, |out| !out.stdout.is_empty());
    if edited {
        return Some(
            "The project has changes that weren\u{2019}t sent to the shared branch.".into(),
        );
    }
    let ahead = repo.ask([
        "rev-list".to_owned(),
        "--count".to_owned(),
        "HEAD".to_owned(),
        "--not".to_owned(),
        "--remotes=origin".to_owned(),
    ]);
    let on_branch =
        repo.branch().as_deref() == Some(workspace_branch) || workspace_branch.is_empty();
    (ahead.as_deref() != Some("0") || !on_branch).then(|| {
        "The project has commits that weren\u{2019}t sent to the shared branch.".to_owned()
    })
}

/// What the commit of a turn says: the start of what was asked, and whose agent did it.
pub fn turn_message(asked: &str, who: &str, agent: &str, workspace: &str) -> String {
    let flat = asked.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut subject: String = flat.chars().take(72).collect();
    if flat.chars().count() > 72 {
        subject.push('\u{2026}');
    }
    let subject = scrub::words(&subject);
    let subject = subject.trim_start_matches('#').trim();
    format!(
        "{}\n\nDone by {agent} for {who} in the shared workspace {workspace}.\n",
        if subject.is_empty() {
            "Shared turn"
        } else {
            subject
        }
    )
}

#[cfg(test)]
#[path = "checkout_tests.rs"]
mod tests;
