//! What a window or one of the owner's other devices may ask about pull requests. Another device can name a chat, never a
//! folder.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use misty_core::project::forge::branch;
use misty_core::project::forge::watch::{self, PullState, Repository};
use misty_core::project::git_ops::{git_commit_author, git_set_commit_author, CommitAuthor};
use serde_json::{json, Value};

use super::super::{now, text, Caller, RemoteControl};
use super::decide::{self, MOST_PASSES};
use super::store::{Defaults, MergeStage, PassKind, Row, Stage};
use super::{blockers, blocking, lock, work};

const MOST_CHATS: usize = 200;
const MOST_BOTS: usize = 20;
const METHODS: [&str; 3] = ["merge", "squash", "rebase"];
const NO_PULL: &str =
    "This chat has no pull request on GitHub yet. Open one from its branch, or link one.";

pub(super) async fn answer(
    control: &Arc<RemoteControl>,
    asked: Value,
    caller: Caller,
) -> Result<Value, String> {
    let on = || asked["on"].as_bool().ok_or("Missing on.");
    match text(&asked, "ask")? {
        "states" => states(control, &asked),
        "chat" => {
            let conversation = text(&asked, "conversation")?;
            heard_from(control, conversation);
            chat(control, conversation, &asked, &caller).await
        }
        "link" => link(control, &asked, &caller).await,
        "unlink" => {
            let conversation = text(&asked, "conversation")?;
            // A pass that is still running finds no pull request at its end, and pushes nothing.
            control.forget_pull(conversation, true)?;
            control.tell_pull(conversation);
            Ok(shown(
                None,
                branch_here(control, conversation, &asked, &caller).await,
                String::new(),
            ))
        }
        "set_auto_fix" => {
            let row = switch(control, &asked, &caller, Some(on()?), None, None).await?;
            Ok(shown_row(&row))
        }
        "set_auto_merge" => {
            let method = match asked["method"].as_str() {
                Some(method) if METHODS.contains(&method) => Some(method.to_owned()),
                Some(_) => return Err("That isn't a way to merge.".into()),
                None => None,
            };
            let row = switch(control, &asked, &caller, None, Some(on()?), method).await?;
            Ok(shown_row(&row))
        }
        "set_many" => set_many(control, &asked, &caller).await,
        "fix_checks" => fix_checks(control, &asked, &caller).await,
        "rebase" => rebase(control, &asked, &caller).await,
        "repository" => {
            let folder = repository_folder(control, &asked, &caller)?;
            repository(control, folder).await
        }
        "set_repository" => {
            let folder = repository_folder(control, &asked, &caller)?;
            set_repository(control, folder, &asked["change"]).await
        }
        "pulls" => {
            let folder = repository_folder(control, &asked, &caller)?;
            let found = blocking(move || Repository::of(&folder)).await?;
            Ok(json!({ "pulls": watch::open_pulls(&found).await? }))
        }
        "fetch_branch" => {
            let folder = repository_folder(control, &asked, &caller)?;
            let name = text(&asked, "branch")?.to_owned();
            let wanted = name.clone();
            blocking(move || branch::bring_branch(&folder, &wanted)).await?;
            Ok(json!({ "branch": name, "local": true }))
        }
        _ => Err("This version of Misty doesn't know that.".into()),
    }
}

fn heard_from(control: &RemoteControl, conversation: &str) {
    let mut asked = lock(&control.build.fixes.asked);
    asked.retain(|_, at| at.elapsed() < super::LOOKED_AT);
    asked.insert(conversation.to_owned(), Instant::now());
}

/// The folder a chat works in. Only a window of this computer may name one, for a chat that hasn't begun.
fn chat_folder(
    control: &RemoteControl,
    conversation: &str,
    asked: &Value,
    caller: &Caller,
) -> Result<PathBuf, String> {
    let known = control
        .wakes
        .load_chat_wake_context(conversation)?
        .map(|context| context.folder.trim().to_owned())
        .filter(|folder| !folder.is_empty());
    let given = || {
        asked["checkout"]
            .as_str()
            .map(str::trim)
            .filter(|folder| !folder.is_empty() && *caller == Caller::App)
            .map(str::to_owned)
    };
    known
        .or_else(given)
        .map(PathBuf::from)
        .ok_or_else(|| "Send this chat a message first, so that it knows its folder.".into())
}

fn repository_folder(
    control: &RemoteControl,
    asked: &Value,
    caller: &Caller,
) -> Result<PathBuf, String> {
    if let Some(conversation) = asked["conversation"].as_str().filter(|id| !id.is_empty()) {
        return chat_folder(control, conversation, asked, caller);
    }
    caller.only_here()?;
    Ok(PathBuf::from(text(asked, "checkout")?))
}

async fn branch_here(
    control: &RemoteControl,
    conversation: &str,
    asked: &Value,
    caller: &Caller,
) -> Option<String> {
    let folder = chat_folder(control, conversation, asked, caller).ok()?;
    blocking(move || branch::branch_of(&folder))
        .await
        .ok()
        .flatten()
}

fn conversations(asked: &Value) -> Result<Vec<String>, String> {
    let listed: Vec<String> = asked["conversations"]
        .as_array()
        .ok_or("Missing conversations.")?
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    if listed.len() > MOST_CHATS {
        return Err(format!("Ask about up to {MOST_CHATS} chats at once."));
    }
    Ok(listed)
}

fn states(control: &RemoteControl, asked: &Value) -> Result<Value, String> {
    let mut found = serde_json::Map::new();
    for conversation in conversations(asked)? {
        if let Some(row) = control.pull_row(&conversation)? {
            if let Some(state) = short(&row) {
                found.insert(conversation.clone(), state);
            }
        }
        heard_from(control, &conversation);
    }
    Ok(json!({ "states": found }))
}

/// `PullRequestState` in packages/work/src/build/fixes.ts.
fn short(row: &Row) -> Option<Value> {
    let seen = row.seen.as_ref()?;
    let why = if row.stage == Stage::Stopped {
        &row.why
    } else if row.merge_stage == MergeStage::Stopped {
        &row.merge_why
    } else if !row.problem.is_empty() {
        &row.problem
    } else {
        &seen.waits
    };
    Some(json!({
        "number": row.number,
        "url": seen.url,
        "state": seen.state,
        "checks": seen.checks,
        "conflicts": seen.conflicts,
        "open_comments": seen.open_comments,
        "ready": seen.ready,
        "auto_fix": row.auto_fix,
        "auto_merge": row.auto_merge,
        "why": why,
    }))
}

/// `ChatPullRequest` in packages/work/src/build/fixes.ts.
fn long(row: &Row) -> Option<Value> {
    let seen = row.seen.as_ref()?;
    let mut state = short(row)?;
    let method = if seen.methods.contains(&row.method) {
        &row.method
    } else {
        &seen.method
    };
    let more = json!({
        "title": seen.title,
        "head": seen.head,
        "base": seen.base,
        "stage": row.stage,
        "fix_why": row.why,
        "merge_stage": row.merge_stage,
        "merge_why": row.merge_why,
        "passes": row.passes,
        "most_passes": MOST_PASSES,
        "failing": seen.failing,
        "methods": seen.methods,
        "method": method,
        "can_fix_checks": !seen.failing.is_empty() && row.pass.is_none() && !seen.from_fork && seen.may_push
            && matches!(seen.state, PullState::Open | PullState::Draft),
        "seen_at": seen.at,
        "problem": row.problem,
    });
    if let (Some(state), Value::Object(more)) = (state.as_object_mut(), more) {
        state.extend(more);
    }
    Some(state)
}

fn shown(pull: Option<Value>, branch: Option<String>, problem: String) -> Value {
    json!({ "pull": pull, "branch": branch, "problem": problem })
}

fn shown_row(row: &Row) -> Value {
    shown(
        long(row),
        row.seen.as_ref().map(|seen| seen.head.clone()),
        String::new(),
    )
}

async fn chat(
    control: &Arc<RemoteControl>,
    conversation: &str,
    asked: &Value,
    caller: &Caller,
) -> Result<Value, String> {
    let look = asked["look"] == true;
    if let Some(row) = control.pull_row(conversation)? {
        if !look {
            return Ok(shown_row(&row));
        }
        // What the loop reads right now is just as new, so there is nothing to wait for then.
        if let Some(_busy) = control.hold_pull(conversation) {
            work::look(control, conversation).await;
        }
        return Ok(control
            .pull_row(conversation)?
            .map_or_else(|| shown(None, None, String::new()), |row| shown_row(&row)));
    }
    let branch = branch_here(control, conversation, asked, caller).await;
    if !look || branch.is_none() {
        return Ok(shown(None, branch, String::new()));
    }
    let folder = chat_folder(control, conversation, asked, caller)?;
    let _busy = control.wait_for_pull(conversation).await?;
    match control
        .find_pull(conversation, &folder.to_string_lossy())
        .await
    {
        Ok(Some(row)) => Ok(shown_row(&row)),
        Ok(None) => Ok(shown(None, branch, String::new())),
        Err(why) => Ok(shown(None, branch, why)),
    }
}

async fn link(
    control: &Arc<RemoteControl>,
    asked: &Value,
    caller: &Caller,
) -> Result<Value, String> {
    let conversation = text(asked, "conversation")?;
    let number = asked["number"]
        .as_u64()
        .filter(|number| (1..=i32::MAX as u64).contains(number))
        .ok_or("Enter the number of a pull request.")?;
    let folder = chat_folder(control, conversation, asked, caller)?;
    let place = folder.clone();
    let found = blocking(move || Repository::of(&place)).await?;
    let _busy = control.wait_for_pull(conversation).await?;
    if control
        .pull_row(conversation)?
        .is_some_and(|row| row.pass.is_some())
    {
        return Err("This chat is working on its pull request. Stop it first.".into());
    }
    let row = control
        .link_pull(conversation, &folder.to_string_lossy(), &found, number)
        .await?;
    control.link_again(conversation, number)?;
    Ok(shown_row(&row))
}

/// The chat's row, linking the pull request of its branch when it has none yet.
async fn linked(
    control: &Arc<RemoteControl>,
    conversation: &str,
    asked: &Value,
    caller: &Caller,
) -> Result<Row, String> {
    if let Some(row) = control.pull_row(conversation)? {
        return Ok(row);
    }
    let folder = chat_folder(control, conversation, asked, caller)?;
    let _busy = control.wait_for_pull(conversation).await?;
    control
        .find_pull(conversation, &folder.to_string_lossy())
        .await?
        .ok_or_else(|| NO_PULL.into())
}

/// Turns auto-fix or auto-merge on or off for one chat. One pull request has one chat that looks after it, so turning a
/// switch on here turns it off in any other chat with the same one.
async fn switch(
    control: &Arc<RemoteControl>,
    asked: &Value,
    caller: &Caller,
    fix: Option<bool>,
    merge: Option<bool>,
    method: Option<String>,
) -> Result<Row, String> {
    let conversation = text(asked, "conversation")?;
    let row = linked(control, conversation, asked, caller).await?;
    let wants = fix == Some(true) || merge == Some(true);
    if let Some(seen) = row.seen.as_ref().filter(|_| wants) {
        match seen.state {
            PullState::Merged => return Err("This pull request is already merged.".into()),
            PullState::Closed => return Err("This pull request is closed.".into()),
            _ if seen.from_fork => {
                return Err("Its branch is in someone's fork, where Misty never pushes.".into())
            }
            _ if !seen.may_push => {
                return Err("Your GitHub sign-in may not push to this repository.".into())
            }
            _ => {}
        }
        if fix == Some(true)
            && control
                .wakes
                .load_chat_wake_context(conversation)?
                .is_none()
        {
            return Err(
                "Send this chat a message first, so that it knows its agent and folder.".into(),
            );
        }
        for other in control.others_with_pull(&row)? {
            control.change_pull(&other.conversation, |other| {
                if fix == Some(true) && other.auto_fix {
                    other.auto_fix = false;
                    other.stage = Stage::Off;
                    other.why = "Another chat looks after this pull request now.".into();
                }
                if merge == Some(true) && other.auto_merge {
                    other.auto_merge = false;
                    other.merge_stage = MergeStage::Off;
                    other.merge_why.clear();
                }
            })?;
            control.tell_pull(&other.conversation);
        }
    }
    let changed = control.change_pull(conversation, |row| {
        match fix {
            Some(true) => decide::begin_fixing(row),
            Some(false) => {
                row.auto_fix = false;
                row.stage = Stage::Off;
                row.why.clear();
            }
            None => {}
        }
        match merge {
            Some(true) => decide::begin_merging(row),
            Some(false) => {
                row.auto_merge = false;
                row.merge_stage = MergeStage::Off;
                row.merge_why.clear();
            }
            None => {}
        }
        if let Some(method) = method {
            row.method = method;
        }
        if wants {
            row.next_look = now();
        }
    })?;
    control.tell_pull(conversation);
    changed.map(|(row, ())| row).ok_or_else(|| NO_PULL.into())
}

async fn set_many(
    control: &Arc<RemoteControl>,
    asked: &Value,
    caller: &Caller,
) -> Result<Value, String> {
    let (fix, merge) = (asked["auto_fix"].as_bool(), asked["auto_merge"].as_bool());
    if fix.is_none() && merge.is_none() {
        return Err("Choose what to turn on or off.".into());
    }
    let mut changed = Vec::new();
    let mut refused = serde_json::Map::new();
    for conversation in conversations(asked)? {
        let one = json!({ "conversation": conversation });
        match switch(control, &one, caller, fix, merge, None).await {
            Ok(_) => changed.push(conversation),
            Err(why) => {
                refused.insert(conversation, json!(why));
            }
        }
    }
    Ok(json!({ "changed": changed, "refused": refused }))
}

/// One pass for the failing checks. The owner's press is the permission to push this one fix.
async fn fix_checks(
    control: &Arc<RemoteControl>,
    asked: &Value,
    caller: &Caller,
) -> Result<Value, String> {
    let conversation = text(asked, "conversation")?;
    let row = linked(control, conversation, asked, caller).await?;
    let _busy = control.wait_for_pull(conversation).await?;
    let repository = Repository::from_key(&row.repository)?;
    let pull = watch::read(&repository, row.number).await?;
    if !pull.is_open() {
        return Err("This pull request isn't open any more.".into());
    }
    if pull.from_fork {
        return Err("Its branch is in someone's fork, where Misty never pushes.".into());
    }
    if !pull.may_push {
        return Err("Your GitHub sign-in may not push to this repository.".into());
    }
    let mut failing = blockers::find(&pull, |_| false);
    failing.retain(blockers::Blocker::is_check);
    if failing.is_empty() {
        return Err("No check fails on the newest commit.".into());
    }
    let read = control.change_pull(conversation, |row| {
        decide::remember(row, &pull, now());
    })?;
    let (row, ()) = read.ok_or(NO_PULL)?;
    work::begin_pass(control, &row, &repository, &pull, failing, PassKind::Once).await?;
    Ok(json!({ "started": true }))
}

async fn rebase(
    control: &Arc<RemoteControl>,
    asked: &Value,
    caller: &Caller,
) -> Result<Value, String> {
    let conversation = text(asked, "conversation")?;
    let row = linked(control, conversation, asked, caller).await?;
    let _busy = control.wait_for_pull(conversation).await?;
    let row = control.pull_row(conversation)?.unwrap_or(row);
    if row.pass.is_some() || control.is_target_busy(conversation) {
        return Err("Wait until the chat has finished what it is doing.".into());
    }
    let seen = row.seen.ok_or(NO_PULL)?;
    if seen.from_fork || !seen.may_push {
        return Err(
            "Misty can only rebase a branch of this repository that you may push to.".into(),
        );
    }
    if !matches!(seen.state, PullState::Open | PullState::Draft) {
        return Err("This pull request isn't open any more.".into());
    }
    let folder = chat_folder(control, conversation, asked, caller)?;
    // The commit the owner saw, not the newest one there is: that is what makes a push of someone else count as one.
    let work = branch::Work {
        repository: row.repository,
        head: seen.head,
        base: seen.base,
        default_branch: seen.default_branch,
        seen: seen.head_sha,
    };
    let done = blocking(move || branch::rebase(&folder, &work)).await;
    control.change_pull(conversation, |row| row.next_look = now())?;
    Ok(json!(done?))
}

async fn repository(control: &RemoteControl, folder: PathBuf) -> Result<Value, String> {
    let (shared, (author, own)) =
        blocking(move || Ok((branch::shared_folder(&folder)?, git_commit_author(&folder)?)))
            .await?;
    let defaults = control.pull_defaults(&shared)?;
    Ok(json!({
        "auto_fix": defaults.auto_fix,
        "auto_merge": defaults.auto_merge,
        "method": defaults.method,
        "bots": defaults.bots,
        "author": author,
        "own": own,
    }))
}

fn bots(raw: &Value) -> Result<Vec<String>, String> {
    let mut found: Vec<String> = Vec::new();
    for bot in raw.as_array().ok_or("Missing bots.")? {
        let name = bot.as_str().unwrap_or_default().trim().to_ascii_lowercase();
        let name = name.strip_suffix("[bot]").unwrap_or(&name);
        let fine = !name.is_empty()
            && name.len() <= 80
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
        if !fine {
            return Err("Enter the bot's name on GitHub, such as coderabbitai.".into());
        }
        if !found.iter().any(|known| known == name) {
            found.push(name.to_owned());
        }
    }
    if found.len() > MOST_BOTS {
        return Err(format!("Choose up to {MOST_BOTS} review bots."));
    }
    Ok(found)
}

async fn set_repository(
    control: &RemoteControl,
    folder: PathBuf,
    change: &Value,
) -> Result<Value, String> {
    let place = folder.clone();
    let shared = blocking(move || branch::shared_folder(&place)).await?;
    let before = control.pull_defaults(&shared)?;
    let mut defaults: Defaults = before.clone();
    if let Some(on) = change["auto_fix"].as_bool() {
        defaults.auto_fix = on;
    }
    if let Some(on) = change["auto_merge"].as_bool() {
        defaults.auto_merge = on;
    }
    match change.get("method") {
        None => {}
        Some(Value::Null) => defaults.method = None,
        Some(method) => {
            let method = method.as_str().filter(|method| METHODS.contains(method));
            defaults.method = Some(method.ok_or("That isn't a way to merge.")?.to_owned());
        }
    }
    if let Some(raw) = change.get("bots") {
        defaults.bots = bots(raw)?;
    }
    if defaults != before {
        control.save_pull_defaults(&shared, &defaults)?;
    }
    if let Some(raw) = change.get("author") {
        let author: Option<CommitAuthor> = serde_json::from_value(raw.clone())
            .map_err(|_| "Enter a name and an email address.")?;
        let place = folder.clone();
        blocking(move || git_set_commit_author(&place, author.as_ref())).await?;
    }
    control.tell_build("fixes", json!({ "repository": shared }));
    repository(control, folder).await
}
