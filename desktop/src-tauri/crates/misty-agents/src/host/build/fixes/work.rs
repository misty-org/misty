//! Reads a pull request, gives its chat a pass, and ends the pass.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use misty_core::project::forge::branch::{self, Kept, Work};
use misty_core::project::forge::watch::{self, Author, Pull, Repository};
use misty_core::project::git::CheckoutGuard;
use misty_core::project::git_ops;
use misty_core::protocol::NotificationSeverity;
use sha2::{Digest as _, Sha256};

use super::super::{now, own_family, OwnTurn, RemoteControl};
use super::blockers::{self, Blocker, What};
use super::decide::{self, Next};
use super::store::{MergeStage, Pass, PassKind, Row, Stage};
use super::{blocking, lock};
use crate::host::runs::wakes::{WakeKind, WakeSources};

const FIRST_WAIT: i64 = 60;
const MOST_WAIT: i64 = 30 * 60;
const WRITERS_KEPT: Duration = Duration::from_secs(10 * 60);
const MOST_LOGS: usize = 4;
/// A pass whose turn can't be found anywhere after this many looks is over.
const MOST_MISSING: u32 = 3;
/// How long another Git action in the folder may take before a pass gives up on it.
const FOLDER_FREE: Duration = Duration::from_secs(120);

fn branches(row: &Row, pull: &Pull) -> Work {
    Work {
        repository: row.repository.clone(),
        head: pull.head.clone(),
        base: pull.base.clone(),
        default_branch: pull.default_branch.clone(),
        seen: pull.head_sha.clone(),
    }
}

/// Changes a row and tells the windows. A row that is gone means the owner unlinked the pull request.
fn change(control: &RemoteControl, conversation: &str, with: impl FnOnce(&mut Row)) -> Option<Row> {
    match control.change_pull(conversation, with) {
        Ok(changed) => {
            control.tell_pull(conversation);
            changed.map(|(row, ())| row)
        }
        Err(why) => {
            tracing::warn!(%why, "a pull request's state couldn't be kept");
            None
        }
    }
}

fn tell_owner(control: &RemoteControl, title: &str, why: &str) {
    if control.clients.apps() == 0 {
        control.runs.notices().asked_by_app_with_severity(
            title,
            why,
            "/",
            None,
            NotificationSeverity::NeedsAction,
        );
    }
}

/// People who may write to the repository, and the review bots the owner chose. An app counts only by its own name on
/// GitHub, which no person can take.
async fn heard(
    control: &RemoteControl,
    row: &Row,
    repository: &Repository,
    pull: &Pull,
) -> Vec<Author> {
    let bots = control.defaults_of(row).bots;
    let mut heard = Vec::new();
    let mut unknown = Vec::new();
    let everyone = pull
        .threads
        .iter()
        .flat_map(|thread| thread.comments.iter().map(|comment| &comment.author))
        .chain(pull.reviews.iter().map(|review| &review.author));
    let mut seen = std::collections::HashSet::new();
    for author in everyone {
        if author.login.is_empty() || !seen.insert(author) {
            continue;
        }
        if author.app {
            if bots
                .iter()
                .any(|bot| bot.eq_ignore_ascii_case(&author.login))
            {
                heard.push(author.clone());
            }
            continue;
        }
        let key = (row.repository.clone(), author.login.clone());
        let known = lock(&control.build.fixes.writers)
            .get(&key)
            .filter(|(_, at)| at.elapsed() < WRITERS_KEPT)
            .map(|(may, _)| *may);
        match known {
            Some(true) => heard.push(author.clone()),
            Some(false) => {}
            None => unknown.push(author.clone()),
        }
    }
    let logins: Vec<String> = unknown.iter().map(|author| author.login.clone()).collect();
    let answers = watch::writers(repository, &logins).await;
    let mut kept = lock(&control.build.fixes.writers);
    kept.retain(|_, (_, at)| at.elapsed() < WRITERS_KEPT);
    for author in unknown {
        let may = answers.get(&author.login).copied().unwrap_or(false);
        kept.insert(
            (row.repository.clone(), author.login.clone()),
            (may, Instant::now()),
        );
        if may {
            heard.push(author);
        }
    }
    heard
}

/// Reads the pull request once and does what comes next. The caller holds the chat's place.
pub(super) async fn look(control: &Arc<RemoteControl>, conversation: &str) {
    let Ok(Some(row)) = control.pull_row(conversation) else {
        return;
    };
    if row.pass.is_some() && ended_unseen(control, &row).await {
        return;
    }
    let repository = match Repository::from_key(&row.repository) {
        Ok(repository) => repository,
        Err(why) => return couldnt_read(control, conversation, why),
    };
    let pull = match watch::read(&repository, row.number).await {
        Ok(pull) => pull,
        Err(why) => return couldnt_read(control, conversation, why),
    };
    let heard = if row.auto_fix {
        heard(control, &row, &repository, &pull).await
    } else {
        Vec::new()
    };
    let found = blockers::find(&pull, |author| heard.contains(author));
    let before = (row.stage, row.merge_stage);
    // The switches may have changed while GitHub was asked, so what comes next is decided on the row as it is now.
    let was_fixing = row.auto_fix;
    let decided = control.change_pull(conversation, |row| {
        let next = decide::decide(row, &pull, found, now());
        if row.auto_fix && !was_fixing {
            // Turned on a moment ago, so nobody was asked yet who may be heard. The next look does.
            row.next_look = now();
        }
        next
    });
    let (row, next) = match decided {
        Ok(Some(decided)) => decided,
        Ok(None) => return,
        Err(why) => {
            tracing::warn!(%why, "a pull request's state couldn't be kept");
            return;
        }
    };
    control.tell_pull(conversation);
    if row.stage == Stage::Stopped && before.0 != Stage::Stopped {
        tell_owner(control, "Auto-fix stopped", &row.why);
    }
    if row.merge_stage == MergeStage::Stopped && before.1 != MergeStage::Stopped {
        tell_owner(control, "Auto-merge stopped", &row.merge_why);
    }
    match next {
        Next::Nothing => {}
        Next::Fix(found) => {
            if let Err(why) =
                begin_pass(control, &row, &repository, &pull, found, PassKind::Auto).await
            {
                change(control, conversation, |row| {
                    if row.auto_fix && row.pass.is_none() {
                        row.stage = Stage::Watching;
                        row.why = why;
                        row.next_look = now() + 120;
                    }
                });
            }
        }
        Next::Merge | Next::Enqueue => join(control, &row, &repository, &pull, next).await,
    }
}

fn couldnt_read(control: &RemoteControl, conversation: &str, why: String) {
    change(control, conversation, |row| {
        row.problem = why;
        row.misses = row.misses.saturating_add(1);
        let wait = FIRST_WAIT.saturating_mul(1 << row.misses.min(6));
        row.next_look = now() + wait.min(MOST_WAIT);
    });
}

/// Merges or queues the commit that was read, and only when both are still wanted.
async fn join(
    control: &Arc<RemoteControl>,
    row: &Row,
    repository: &Repository,
    pull: &Pull,
    next: Next,
) {
    let conversation = &row.conversation;
    let still = control
        .pull_row(conversation)
        .is_ok_and(|row| row.is_some_and(|row| row.auto_merge));
    if !still {
        return;
    }
    let queue = matches!(next, Next::Enqueue);
    let done = if queue {
        watch::enqueue(repository, pull).await
    } else {
        let method = if pull.methods.contains(&row.method) {
            &row.method
        } else {
            &pull.method
        };
        watch::merge(repository, pull, method).await
    };
    change(control, conversation, |row| match done {
        Ok(()) if queue => {
            row.merge_stage = MergeStage::Queued;
            row.merge_why = "In the merge queue.".into();
            row.next_look = now() + 45;
        }
        Ok(()) => {
            row.merge_stage = MergeStage::Merged;
            row.merge_why = "Merged.".into();
            row.next_look = now() + 5;
        }
        Err(why) => {
            row.merge_why = why;
            row.next_look = now() + 120;
        }
    });
}

/// Gives the chat a turn for what is wrong. An error is why it has to wait.
pub(super) async fn begin_pass(
    control: &Arc<RemoteControl>,
    row: &Row,
    repository: &Repository,
    pull: &Pull,
    found: Vec<Blocker>,
    kind: PassKind,
) -> Result<(), String> {
    let conversation = row.conversation.as_str();
    if control.is_target_busy(conversation) {
        return Err("Waits until the chat has finished what it is doing.".into());
    }
    let context = control
        .wakes
        .load_chat_wake_context(conversation)?
        .ok_or("Send this chat a message first, so that it knows its agent and folder.")?;
    let folder = PathBuf::from(context.folder.trim());
    let work = branches(row, pull);
    let (place, wanted) = (folder.clone(), work.clone());
    let commit_as = blocking(move || {
        let guard = CheckoutGuard::wait(&place, FOLDER_FREE)?;
        guard.share(|| {
            branch::catch_up(&place, &wanted)?;
            Ok(git_ops::git_commit_author(&place)?.0)
        })
    })
    .await?
    .map(|author| format!("{} <{}>", author.name, author.email));
    let found = blockers::for_one_pass(found);
    let mut logs = HashMap::new();
    for blocker in &found {
        if let What::Check { job: Some(job), .. } = blocker.what {
            if logs.len() < MOST_LOGS {
                if let Some(log) = watch::failed_log(repository, job).await {
                    logs.insert(job, log);
                }
            }
        }
    }
    let ids: Vec<String> = found.iter().map(|blocker| blocker.id.clone()).collect();
    let mut set = Sha256::new();
    for id in &ids {
        set.update((id.len() as u64).to_be_bytes());
        set.update(id.as_bytes());
    }
    let set = hex::encode(set.finalize());
    let mut pass = Pass {
        kind,
        family: String::new(),
        seen: pull.head_sha.clone(),
        blockers: ids,
        threads: found
            .iter()
            .filter_map(|blocker| match &blocker.what {
                What::Thread { id, path, .. } => Some((id.clone(), path.clone())),
                _ => None,
            })
            .collect(),
        reviews: found
            .iter()
            .filter(|blocker| matches!(blocker.what, What::Review { .. }))
            .map(|blocker| blocker.id.clone())
            .collect(),
        message: blockers::commit_message(pull, &found),
        began: now(),
        missing: 0,
    };
    // Written down before the turn is given. A restart in between finds a pass without a turn and ends it.
    let begun = control.change_pull(conversation, |row| {
        if row.pass.is_some() || (kind == PassKind::Auto && !row.auto_fix) {
            return None;
        }
        row.serial += 1;
        let key = format!(
            "{}#{}:{}:{}:{}",
            row.repository,
            row.number,
            pull.head_sha,
            &set[..16],
            row.serial
        );
        pass.family = own_family(&row.conversation, WakeKind::PullRequest, &key);
        row.pass = Some(pass);
        if kind == PassKind::Auto {
            row.passes += 1;
        }
        row.stage = Stage::Working;
        row.why.clear();
        row.next_look = now() + 60;
        Some(key)
    })?;
    let Some((_, Some(key))) = begun else {
        return Err("This pull request is already being worked on.".into());
    };
    let given = control.give_turn(OwnTurn {
        conversation: conversation.to_owned(),
        kind: WakeKind::PullRequest,
        key,
        facts: blockers::facts(pull, &found, &logs, commit_as.as_deref()),
        sources: WakeSources {
            taint_private: true,
            taint_outside: true,
            labels: vec![format!("pull request #{}", pull.number)],
            outside: vec![pull.url.clone()],
            ..WakeSources::default()
        },
    });
    if let Err(why) = given {
        change(control, conversation, |row| {
            row.pass = None;
            after_pass(row);
        });
        return Err(why);
    }
    control.tell_pull(conversation);
    Ok(())
}

/// What the stage is when a pass is over and nothing else is said about it.
fn after_pass(row: &mut Row) {
    row.stage = if row.auto_fix {
        Stage::Watching
    } else {
        Stage::Off
    };
}

/// A pass whose turn isn't waiting and isn't running has ended without telling, for example because Misty was closed.
/// Git says what became of it.
async fn ended_unseen(control: &Arc<RemoteControl>, row: &Row) -> bool {
    let Some(pass) = &row.pass else {
        return false;
    };
    let conversation = &row.conversation;
    let alive = control.is_target_busy(conversation)
        || control.wakes.has_waiting(conversation, &pass.family);
    let mut missing = 0;
    let _ = control.change_pull(conversation, |row| {
        if let Some(pass) = &mut row.pass {
            pass.missing = if alive { 0 } else { pass.missing + 1 };
            missing = pass.missing;
        }
    });
    let stopped = control.wakes.is_family_stopped(&pass.family);
    if alive || (missing < MOST_MISSING && !stopped) {
        return false;
    }
    let state = if stopped { "stopped" } else { "done" };
    end_pass(control, conversation, &pass.family, state).await;
    true
}

/// Checks and pushes what a pass did. The caller holds the chat's place.
pub(super) async fn end_pass(
    control: &Arc<RemoteControl>,
    conversation: &str,
    family: &str,
    state: &str,
) {
    let Ok(Some(row)) = control.pull_row(conversation) else {
        return;
    };
    let Some(pass) = row.pass.clone().filter(|pass| pass.family == family) else {
        return;
    };
    let once = pass.kind == PassKind::Once;
    let title = if once {
        "The fix wasn't pushed"
    } else {
        "Auto-fix stopped"
    };
    let halt = |why: String, until_a_new_commit: bool| {
        change(control, conversation, |row| {
            row.pass = None;
            // What the pass was given is the owner's now, also after they turn auto-fix on for something new.
            if row.auto_fix {
                decide::stop(row, why.clone(), until_a_new_commit);
            } else {
                row.stage = Stage::Off;
                row.why.clone_from(&why);
            }
            row.next_look = now() + 60;
        });
        tell_owner(control, title, &why);
    };
    match state {
        "stopped" => {
            let why = if once {
                "You stopped the fix."
            } else {
                "You stopped the pass. Turn auto-fix on again to go on."
            };
            halt(why.into(), false);
            return;
        }
        "failed" => {
            halt(
                "The agent couldn't finish the pass. The chat says why.".into(),
                true,
            );
            return;
        }
        _ => {}
    }
    if !once && !row.auto_fix {
        change(control, conversation, |row| {
            row.pass = None;
            let over = row.stage == Stage::Finished;
            if !over {
                row.stage = Stage::Off;
                row.why = "Auto-fix was turned off, so the last pass wasn't pushed.".into();
            }
        });
        return;
    }
    let Some(seen) = row.seen.clone() else {
        halt("The pull request couldn't be read.".into(), true);
        return;
    };
    let folder = match control.wakes.load_chat_wake_context(conversation) {
        Ok(Some(context)) => PathBuf::from(context.folder.trim()),
        _ => PathBuf::from(&row.folder),
    };
    let work = Work {
        repository: row.repository.clone(),
        head: seen.head,
        base: seen.base,
        default_branch: seen.default_branch,
        seen: pass.seen.clone(),
    };
    let message = pass.message.clone();
    let kept = blocking(move || {
        let guard = CheckoutGuard::wait(&folder, FOLDER_FREE)?;
        guard.share(|| branch::keep_fix(&folder, &work, &message))
    })
    .await;
    match kept {
        Ok(Kept::Pushed { head, files }) => pushed(control, &row, &pass, &head, &files).await,
        Ok(Kept::Nothing) => halt(
            "The last pass changed nothing. The chat says why.".into(),
            true,
        ),
        Ok(Kept::Held(why)) => halt(why, true),
        Err(why) => halt(
            format!("The fix is in the chat's folder and couldn't be pushed: {why}"),
            true,
        ),
    }
}

async fn pushed(
    control: &Arc<RemoteControl>,
    row: &Row,
    pass: &Pass,
    head: &str,
    files: &[String],
) {
    let repository = Repository::from_key(&row.repository);
    let mut unresolved = 0;
    for (thread, path) in &pass.threads {
        // A comment counts as handled when the pass changed the file it is on. Any other one the agent left as it was,
        // and it stays open for the owner.
        let done = files.iter().any(|file| file == path)
            && match &repository {
                Ok(repository) => watch::resolve_thread(repository, thread).await.is_ok(),
                Err(_) => false,
            };
        if !done {
            unresolved += 1;
        }
    }
    let helped = pass.threads.len() > unresolved || !pass.reviews.is_empty();
    change(control, &row.conversation, |row| {
        row.pass = None;
        after_pass(row);
        row.why = match unresolved {
            0 => "Pushed a fix.".to_owned(),
            1 => "Pushed a fix. One comment is left for you.".to_owned(),
            count => format!("Pushed a fix. {count} comments are left for you."),
        };
        row.tried = if helped {
            Vec::new()
        } else {
            pass.blockers.clone()
        };
        row.handled
            .extend(pass.threads.iter().map(|(id, _)| format!("thread:{id}")));
        row.handled.extend(pass.reviews.iter().cloned());
        if let Some(seen) = &mut row.seen {
            // Its checks belong to the commit before, so nothing here is ready or green until it is read again.
            seen.head_sha = head.to_owned();
            seen.checks = watch::ChecksState::Pending;
            seen.ready = false;
        }
        row.head_since = now();
        row.next_look = now() + 30;
    });
}
