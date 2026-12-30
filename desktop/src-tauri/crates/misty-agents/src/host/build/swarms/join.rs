//! The Git side of a swarm: a branch and a worktree for each part, one branch where the finished ones come together, and
//! the checks there. Only branches this file made are written to. Nothing is pushed, nothing is forced, and the owner's
//! own branch is only read.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use misty_core::project::git::{self, Failure, Repo, LONG};
use misty_core::project::{git_ops, repo_scripts};
use misty_core::protocol::{Reply, WorktreeRequest};

use super::store::{Part, Swarm};
use super::{short, RemoteControl};
use crate::host::build::{machines, Caller};
use crate::host::projects::git::Worktrees;

/// Every branch a swarm makes starts with this, so nothing else is ever written to.
pub(super) const BRANCHES: &str = "swarm/";
const CHECK_SECONDS: u64 = 30 * 60;
const KEPT_OUTPUT: usize = 6_000;

/// Where a swarm starts from.
pub(super) struct Start {
    pub folder: String,
    pub base: String,
    pub base_branch: String,
    /// The owner has changes there that aren't committed, so the swarm doesn't have them.
    pub unsaved: bool,
}

/// Reads the repository a chat works in. `folder` can be a worktree of it.
pub(super) fn start_of(folder: &Path) -> Result<Start, String> {
    let (top, common) =
        crate::host::projects::git::repository(folder).map_err(|error| error.to_string())?;
    let repo = Repo::read(&top)?;
    let base = repo
        .head()
        .ok_or("This repository has no commit yet. Make the first one, then start the swarm.")?;
    let unsaved = !git_ops::git_status(&top)?.entries.is_empty();
    let main = main_folder(&common).unwrap_or_else(|| top.clone());
    Ok(Start {
        folder: main.to_string_lossy().into_owned(),
        base,
        base_branch: repo.branch().unwrap_or_default(),
        unsaved,
    })
}

/// The repository's own folder, also when a chat works in a worktree of it.
fn main_folder(common: &Path) -> Option<PathBuf> {
    (common.file_name()? == ".git").then(|| common.parent().map(Path::to_path_buf))?
}

fn is_ours(branch: &str) -> Result<(), String> {
    if branch.starts_with(BRANCHES) && branch.len() > BRANCHES.len() {
        Ok(())
    } else {
        Err("Misty only writes to branches the swarm made.".into())
    }
}

/// Makes a worktree with a branch of its own, or finds the one made before a restart.
fn worktree(folder: &Path, branch: &str, base: &str, name: &str) -> Result<PathBuf, String> {
    is_ours(branch)?;
    let path = folder.join(".worktrees").join(name);
    if path.is_dir() {
        let there = Repo::read(&path)?;
        if there.branch().as_deref() == Some(branch) {
            return Ok(path);
        }
        return Err(format!(
            "{} is already used for something else.",
            path.display()
        ));
    }
    let repo = Repo::read(folder)?;
    let has_branch = repo.oid(&format!("refs/heads/{branch}")).is_some();
    let made = Worktrees::default()
        .handle(WorktreeRequest::Add {
            repo: folder.to_path_buf(),
            branch: Some(branch.to_owned()),
            new_branch: !has_branch,
            base: (!has_branch).then(|| base.to_owned()),
            path: Some(path),
        })
        .map_err(|error| error.to_string())?;
    match made {
        Reply::Worktree(made) => Ok(made.path),
        _ => Err("Git didn't make the worktree.".into()),
    }
}

fn folder_name(branch: &str) -> String {
    branch.replace('/', "-")
}

/// The worktree of the swarm's own branch. Made when it is first needed.
pub(super) fn own_checkout(swarm: &Swarm) -> Result<PathBuf, String> {
    worktree(
        Path::new(&swarm.folder),
        &swarm.branch,
        &swarm.base,
        &folder_name(&swarm.branch),
    )
}

pub(super) struct Made {
    pub checkout: String,
    pub base: String,
    /// What the repository's setup couldn't do, for the chat to know.
    pub note: String,
}

/// Makes a part's worktree from what the swarm's branch holds by now. With `own_computers`, what stands in it can come
/// from a small computer, so nothing of the repository runs here: neither its setup nor its hooks.
pub(super) fn make_checkout(
    swarm: &Swarm,
    branch: &str,
    own_computers: bool,
) -> Result<Made, String> {
    if repo_scripts::read_agent_worktree_policy() == repo_scripts::AgentWorktreePolicy::Never {
        return Err(
            "You turned off worktrees for agents in Hub, under Git, and a swarm needs them.".into(),
        );
    }
    let own = own_checkout(swarm)?;
    if own_computers {
        git::note_own_computer(&own, true)?;
    }
    let base = Repo::read(&own)?
        .head()
        .ok_or("The swarm's branch has no commit.")?;
    let folder = Path::new(&swarm.folder);
    let name = folder_name(branch);
    let is_new = !folder.join(".worktrees").join(&name).is_dir();
    let checkout = worktree(folder, branch, &base, &name)?;
    if own_computers {
        git::note_own_computer(&checkout, true)?;
    }
    let note = if is_new && !own_computers {
        repo_scripts::apply_worktree_create_hooks(folder, &checkout)
            .err()
            .map(|why| {
                format!(
                    "The repository's setup didn't run here: {}",
                    short(&why, 600)
                )
            })
            .unwrap_or_default()
    } else {
        String::new()
    };
    let base = Repo::read(&checkout)?.head().unwrap_or(base);
    Ok(Made {
        checkout: checkout.to_string_lossy().into_owned(),
        base,
        note,
    })
}

/// What stands in a part's checkout when it reports. An error is for the chat itself, so it can put it right.
pub(super) fn head_of(part: &Part) -> Result<String, String> {
    let checkout = Path::new(&part.checkout);
    let repo = Repo::read(checkout)?;
    if repo.branch().as_deref() != Some(part.branch.as_str()) {
        return Err(format!(
            "Your checkout isn't on its own branch any more. Go back to {} first.",
            part.branch
        ));
    }
    if let Some(what) = repo.unfinished() {
        return Err(format!("Finish the {what} in your checkout first."));
    }
    let left: Vec<String> = git_ops::git_status(checkout)?
        .entries
        .into_iter()
        .map(|entry| entry.path)
        .take(20)
        .collect();
    if !left.is_empty() {
        return Err(format!(
            "Commit your work first, or put these in .gitignore: {}",
            left.join(", ")
        ));
    }
    repo.head()
        .ok_or_else(|| "Your branch has no commit.".to_owned())
}

/// Commits what a chat on a computer of its own left in its checkout. There is no Git in that computer, so the chat
/// can't do it itself. The repository's hooks don't run, because the chat could have changed them.
pub(super) fn commit_rest(part: &Part) -> Result<(), String> {
    let checkout = Path::new(&part.checkout);
    let repo = Repo::write_files(checkout)?;
    is_ours(&part.branch)?;
    if repo.branch().as_deref() != Some(part.branch.as_str()) {
        return Err(format!(
            "The checkout isn't on its own branch {} any more, so nothing was committed.",
            part.branch
        ));
    }
    let said = |error: Failure| error.plain(None);
    repo.run()
        .timeout(LONG)
        .args(["add", "-A"])
        .run()
        .map_err(said)?;
    let merges = repo.unfinished().is_some();
    if merges {
        let checked = repo.run().args(["diff", "--cached", "--check"]).run();
        if let Err(failure) = checked {
            let marks: Vec<&str> = failure
                .stdout()
                .lines()
                .filter(|line| line.contains("leftover conflict marker"))
                .take(10)
                .collect();
            if !marks.is_empty() {
                return Err(format!(
                    "These conflicts aren't solved yet:\n{}",
                    marks.join("\n")
                ));
            }
        }
    } else if repo.run().args(["diff", "--cached", "--quiet"]).ok() {
        return Ok(());
    }
    let (chosen, _) = git_ops::git_commit_author(checkout)?;
    let mut run = repo.run().args(["commit", "--no-gpg-sign"]);
    if let Some(author) = chosen {
        run = run.arg(format!("--author={} <{}>", author.name, author.email));
    }
    run.arg("-m")
        .arg(short(&part.title, 100))
        .run()
        .map(drop)
        .map_err(said)
}

/// Puts the swarm's branch into the files of a chat that has no Git, with the conflicts marked, so that it can solve
/// them. `commit_rest` ends the merge.
pub(super) fn leave_conflict(swarm: &Swarm, part: &Part) -> Result<(), String> {
    is_ours(&part.branch)?;
    is_ours(&swarm.branch)?;
    let repo = Repo::write_files(Path::new(&part.checkout))?;
    if repo.branch().as_deref() != Some(part.branch.as_str()) {
        return Err(format!("The checkout isn't on {} any more.", part.branch));
    }
    if repo.unfinished().is_some() {
        return Ok(());
    }
    let merged = repo
        .run()
        .timeout(LONG)
        .args(["merge", "--no-commit", "--no-ff", "--no-gpg-sign"])
        .arg(&swarm.branch)
        .run();
    match merged {
        Ok(_) => Ok(()),
        Err(_) if repo.unfinished().is_some() => Ok(()),
        Err(failure) => Err(failure.plain(None)),
    }
}

/// Whether nothing was changed by hand in the swarm's own checkout.
pub(super) fn is_clean(swarm: &Swarm) -> Result<bool, String> {
    Ok(git_ops::git_status(&own_checkout(swarm)?)?
        .entries
        .is_empty())
}

/// Takes away what the checks wrote into the swarm's own checkout, so the next branch can be joined. It was clean right
/// before they ran, and ignored files such as build results stay.
pub(super) fn tidy(swarm: &Swarm) -> Result<Vec<String>, String> {
    let own = own_checkout(swarm)?;
    let repo = Repo::write_files(&own)?;
    if repo.branch().as_deref() != Some(swarm.branch.as_str()) {
        return Ok(Vec::new());
    }
    let changed: Vec<String> = git_ops::git_status(&own)?
        .entries
        .into_iter()
        .map(|entry| entry.path)
        .take(20)
        .collect();
    if changed.is_empty() {
        return Ok(changed);
    }
    let said = |error: Failure| error.plain(None);
    repo.run()
        .args(["restore", "--staged", "--worktree", "--", "."])
        .run()
        .map_err(said)?;
    repo.run()
        .args(["clean", "-d", "--force", "--quiet", "--", "."])
        .run()
        .map_err(said)?;
    Ok(changed)
}

/// The newest commit of a part's branch.
pub(super) fn tip(part: &Part) -> Result<String, String> {
    Repo::read(Path::new(&part.checkout))?
        .oid(&format!("refs/heads/{}", part.branch))
        .ok_or_else(|| format!("The branch {} isn't there any more.", part.branch))
}

pub(super) enum Joined {
    Done {
        /// Files the part changed that it didn't own.
        strayed: Vec<String>,
    },
    Conflict(Vec<String>),
}

/// Brings one finished part into the swarm's branch.
pub(super) fn join(swarm: &Swarm, part: &Part) -> Result<Joined, String> {
    let own = own_checkout(swarm)?;
    let repo = Repo::write_files(&own)?;
    // Looked at under the lock, right before anything is written.
    let branch = repo.branch().unwrap_or_default();
    is_ours(&branch)?;
    if branch != swarm.branch {
        return Err(format!(
            "The folder of the swarm's branch is on {branch} now, so nothing was joined there."
        ));
    }
    if repo.unfinished().is_some() {
        // A merge that was cut off. Everything it did is thrown away, and it starts again.
        give_back(&repo)?;
    }
    if !git_ops::git_status(&own)?.entries.is_empty() {
        return Err(format!(
            "Something changed files in {} by hand. Commit or remove them, then join again.",
            own.display()
        ));
    }
    let strayed = strayed(&repo, part);
    let already = repo
        .run()
        .args(["merge-base", "--is-ancestor", part.head.as_str(), "HEAD"])
        .ok();
    if already {
        return Ok(Joined::Done { strayed });
    }
    let title = short(&part.title, 100);
    let merged = repo
        .run()
        .timeout(LONG)
        .args(["merge", "--no-ff", "--no-edit", "--no-gpg-sign", "-m"])
        .arg(format!("Join {title}"))
        .arg(&part.head)
        .run();
    match merged {
        Ok(_) => Ok(Joined::Done { strayed }),
        Err(failure) => {
            let conflicts = repo.conflicts();
            if repo.unfinished().is_some() {
                give_back(&repo)?;
            }
            if conflicts.is_empty() {
                Err(failure.plain(None))
            } else {
                Ok(Joined::Conflict(conflicts))
            }
        }
    }
}

fn give_back(repo: &Repo) -> Result<(), String> {
    repo.run()
        .args(["merge", "--abort"])
        .run()
        .map(drop)
        .map_err(|error: Failure| error.plain(None))
}

fn strayed(repo: &Repo, part: &Part) -> Vec<String> {
    if part.files.is_empty() || part.base.is_empty() {
        return Vec::new();
    }
    // What came in from the swarm's branch isn't the part's own change.
    let range = format!("HEAD...{}", part.head);
    let changed = repo
        .run()
        .args(["diff", "--name-only", "-z", range.as_str()])
        .run()
        .map(|out| out.raw())
        .unwrap_or_default();
    changed
        .split('\0')
        .filter(|path| !path.is_empty() && !part.files.iter().any(|own| owns(own, path)))
        .map(str::to_owned)
        .take(40)
        .collect()
}

/// The fixed beginning of a pattern such as `src/api/**`.
pub(super) fn plain_start(pattern: &str) -> &str {
    let end = pattern.find(['*', '?', '[', '{']).unwrap_or(pattern.len());
    &pattern[..end]
}

fn owns(pattern: &str, path: &str) -> bool {
    let start = plain_start(pattern);
    if start.len() < pattern.len() {
        return path.starts_with(start);
    }
    let folder = start.trim_end_matches('/');
    path == folder
        || path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Whether two patterns could name the same file.
pub(super) fn overlap(a: &str, b: &str) -> bool {
    let (start_a, start_b) = (plain_start(a), plain_start(b));
    let (glob_a, glob_b) = (start_a.len() < a.len(), start_b.len() < b.len());
    match (glob_a, glob_b) {
        (true, true) => start_a.starts_with(start_b) || start_b.starts_with(start_a),
        (true, false) => {
            owns(a, b) || start_a.starts_with(&format!("{}/", b.trim_end_matches('/')))
        }
        (false, true) => {
            owns(b, a) || start_b.starts_with(&format!("{}/", a.trim_end_matches('/')))
        }
        (false, false) => owns(a, b) || owns(b, a),
    }
}

/// The commit the swarm's branch is at.
pub(super) fn own_head(swarm: &Swarm) -> Result<String, String> {
    Repo::read(&own_checkout(swarm)?)?
        .head()
        .ok_or_else(|| "The swarm's branch has no commit.".to_owned())
}

/// Checks that a chat's folder belongs to the swarm's repository, and says which branch of its own it has. A chat in the
/// repository's own folder has none.
pub(super) fn own_branch_of(swarm_folder: &str, checkout: &Path) -> Result<String, String> {
    let (top, common) =
        crate::host::projects::git::repository(checkout).map_err(|error| error.to_string())?;
    let (main, of_swarm) = crate::host::projects::git::repository(Path::new(swarm_folder))
        .map_err(|error| error.to_string())?;
    if common != of_swarm {
        return Err("That chat works in another repository.".into());
    }
    if top == main {
        return Ok(String::new());
    }
    Ok(Repo::read(&top)?.branch().unwrap_or_default())
}

pub(super) struct Ran {
    pub passed: bool,
    pub output: String,
}

/// Runs one of the repository's checks in the swarm's own worktree. The caller has already asked whether the chat may.
pub(super) async fn check(argv: &[String], folder: &Path) -> Ran {
    let failed = |output: String| Ran {
        passed: false,
        output,
    };
    let mut command = tokio::process::Command::new(&argv[0]);
    command
        .args(&argv[1..])
        .current_dir(folder)
        .env_clear()
        .envs(misty_core::run_env::run_env(
            &[],
            misty_core::project::search_path::search_path(),
        ))
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("CI", "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    command.process_group(0);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let child = match command.spawn() {
        Ok(child) => child,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return failed(format!("{} isn't installed here.", argv[0]))
        }
        Err(error) => return failed(format!("It couldn't start: {error}")),
    };
    let group = child.id();
    let ended =
        tokio::time::timeout(Duration::from_secs(CHECK_SECONDS), child.wait_with_output()).await;
    end_group(group);
    match ended {
        Err(_) => failed(format!(
            "It was stopped after {} minutes.",
            CHECK_SECONDS / 60
        )),
        Ok(Err(error)) => failed(format!("It couldn't be followed: {error}")),
        Ok(Ok(out)) => {
            let mut said = String::from_utf8_lossy(&out.stdout).into_owned();
            said.push_str(&String::from_utf8_lossy(&out.stderr));
            let said = crate::engine::redact::redact_secrets(said.trim());
            let count = said.chars().count();
            Ran {
                passed: out.status.success(),
                output: said
                    .chars()
                    .skip(count.saturating_sub(KEPT_OUTPUT))
                    .collect(),
            }
        }
    }
}

/// Runs a check on a small computer that has the swarm's joined files, for a swarm that works on such computers. It
/// waits for that computer, and never runs here instead.
pub(super) async fn check_on_machine(
    control: &Arc<RemoteControl>,
    swarm: &Swarm,
    argv: &[String],
) -> Result<Ran, String> {
    let conversation = result_machine(swarm);
    let mut place = serde_json::json!({
        "ask": "choose_place", "conversation": conversation, "folder": swarm.folder,
        "checkout": swarm.checkout, "place": "machine",
    });
    if !swarm.setup.machine_size.is_empty() {
        place["size"] = serde_json::json!(swarm.setup.machine_size);
    }
    machines::handle(control, place, Caller::App).await?;
    let ran = machines::run_in(control, &conversation, argv, None, CHECK_SECONDS).await?;
    let said = crate::engine::redact::redact_secrets(ran.output.trim());
    let count = said.chars().count();
    let mut output: String = said
        .chars()
        .skip(count.saturating_sub(KEPT_OUTPUT))
        .collect();
    if ran.timed_out {
        output.push_str(&format!(
            "\nIt was stopped after {} minutes.",
            CHECK_SECONDS / 60
        ));
    }
    Ok(Ran {
        passed: ran.exit_code == Some(0) && !ran.timed_out,
        output,
    })
}

/// The name of the small computer where a swarm's joined files are checked.
pub(super) fn result_machine(swarm: &Swarm) -> String {
    format!("{}-result", swarm.id)
}

/// What a check left running ends with it.
fn end_group(group: Option<u32>) {
    #[cfg(unix)]
    if let Some(group) = group.and_then(|id| i32::try_from(id).ok()) {
        // SAFETY: the command was started as the leader of a group of its own, so this reaches nothing else.
        unsafe {
            libc::killpg(group, libc::SIGKILL);
        }
    }
    #[cfg(not(unix))]
    let _ = group;
}

/// Git and files, away from the threads everything else shares.
pub(super) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

/// Starts a part's own small computer and waits until it runs. It never falls back to the folder.
pub(super) async fn start_machine(
    control: &Arc<RemoteControl>,
    swarm: &Swarm,
    part: &Part,
    mut waits: impl FnMut(&str) -> bool + Send,
) -> Result<(), String> {
    let ask = |ask: serde_json::Value| machines::handle(control, ask, Caller::App);
    let mut place = serde_json::json!({
        "ask": "choose_place", "conversation": part.conversation, "folder": swarm.folder,
        "checkout": part.checkout, "place": "machine",
    });
    if !swarm.setup.machine_size.is_empty() {
        place["size"] = serde_json::json!(swarm.setup.machine_size);
    }
    ask(place).await?;
    ask(serde_json::json!({ "ask": "start", "conversation": part.conversation })).await?;
    loop {
        let state =
            ask(serde_json::json!({ "ask": "state", "conversation": part.conversation })).await?;
        let reason = state["reason"].as_str().unwrap_or_default().to_owned();
        let said = |usual: &str| {
            if reason.is_empty() {
                usual.to_owned()
            } else {
                reason.clone()
            }
        };
        if state["available"] == false {
            return Err(said("This computer can't run a small computer for a chat."));
        }
        match state["stage"].as_str().unwrap_or_default() {
            "running" | "setting_up" => return Ok(()),
            "failed" | "stopped" | "none" => {
                return Err(said("Its own computer didn't start."));
            }
            _ => {}
        }
        if !waits(&said("Its own computer is starting.")) {
            return Err("The swarm was stopped.".into());
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}
