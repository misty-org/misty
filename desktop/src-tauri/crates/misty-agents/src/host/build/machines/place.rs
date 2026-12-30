//! Where a chat runs: chosen before its first message, for a folder's new chats, or again after its computer was
//! removed. Everything that decides whether commands leave the owner's own computer alone goes through here.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use misty_core::project::access::{LocalProjectAccess, ProjectAccess as _, ProjectRequest};
use misty_core::project::git::{self, Repo};
use serde_json::{json, Value};

use super::super::{text, Caller, RemoteControl};
use super::store::{self, Kept, Place, Repository, Size};
use super::{life, lock, project_of, record, tell, tell_folder, work};
use crate::engine::own_computer;

const LEFT_THERE: &str =
    "Programs, databases and other files outside the project that were installed or made on the computer";

fn size_of(asked: &Value) -> Result<Option<Size>, String> {
    match asked["size"].as_str() {
        None => Ok(None),
        Some(word) => Size::read(word)
            .map(Some)
            .ok_or_else(|| "This isn't a size.".into()),
    }
}

/// Whether the chat has sent its first message.
fn has_started(control: &RemoteControl, conversation: &str) -> Result<bool, String> {
    Ok(control
        .wakes
        .load_chat_wake_context(conversation)?
        .is_some())
}

/// What a folder's new chats get.
pub(super) fn of_folder(
    control: &RemoteControl,
    ask: &str,
    asked: &Value,
    caller: &Caller,
) -> Result<Value, String> {
    let named = text(asked, "folder")?;
    if ask == "folder_place" && named.starts_with("ssh:") {
        return Ok(json!({ "place": Place::Folder.word(), "size": Size::USUAL.word() }));
    }
    let folder = project_of(control, named, caller)?;
    let (mut place, mut size) = store::folder_choice(control, &folder)?;
    if ask == "choose_folder_place" {
        place = Place::read(text(asked, "place")?).ok_or("This isn't a place a chat can run.")?;
        size = size_of(asked)?.unwrap_or(size);
        if place == Place::Machine {
            if let Some(why) = crate::host::bots::bot_machine::cannot_run_here() {
                return Err(life::for_chat(&why));
            }
        }
        store::choose_for_folder(control, &folder, place, size)?;
        tell_folder(control, &folder);
    }
    Ok(json!({ "place": place.word(), "size": size.word() }))
}

pub(super) fn of_chat(control: &RemoteControl, conversation: &str) -> Result<Value, String> {
    let kept = store::kept(control, conversation)?;
    let removed = kept.as_ref().is_some_and(|chat| chat.removed);
    Ok(json!({
        "place": kept.map_or(Place::Folder, |chat| chat.place).word(),
        "locked": has_started(control, conversation)? && !removed,
    }))
}

/// Gives the chat's computer the folder it writes back into. A chat that never sent a message lets go of it.
pub(super) fn take(control: &RemoteControl, chat: &Kept) -> Result<(), String> {
    let others = {
        let (db, account) = store::open(control)?;
        store::others_in(&db, &account, &chat.conversation, &chat.checkout)?
            .into_iter()
            .filter(|(whose, _)| *whose == account)
            .map(|(_, other)| other)
            .collect::<Vec<_>>()
    };
    for other in others {
        let owner = life::owner_of(control, &other);
        let only_chosen = !has_started(control, &other)? && !control.machines().has_disk(&owner);
        if only_chosen {
            store::let_go(control, &other)?;
        }
    }
    store::claim(
        control,
        &chat.conversation,
        &Repository {
            folder: chat.folder.clone(),
            checkout: chat.checkout.clone(),
            main: true,
        },
    )?;
    // Before anything runs there, so that no hook it changes ever runs here.
    git::note_own_computer(Path::new(&chat.checkout), true)
}

fn is_answering(control: &RemoteControl, conversation: &str) -> bool {
    control
        .engines
        .of_conversation(conversation)
        .iter()
        .any(|session| session.open_turn.is_some())
}

/// Ends the chat's agent programs, so that the next message starts them for where the chat runs now.
async fn end_agents(control: &RemoteControl, conversation: &str) {
    for session in control.engines.of_conversation(conversation) {
        if control.engines.close(&session.session).await.is_err() {
            tracing::warn!("an agent of a chat that changed its place didn't end");
        }
    }
}

pub(super) async fn choose(
    control: &Arc<RemoteControl>,
    conversation: &str,
    asked: &Value,
    caller: &Caller,
) -> Result<Value, String> {
    let place = Place::read(text(asked, "place")?).ok_or("This isn't a place a chat can run.")?;
    let size = size_of(asked)?;
    let _one = control.build.machines.choosing.lock().await;
    let kept = store::kept(control, conversation)?;
    let started = has_started(control, conversation)?;
    if place != Place::Machine {
        return leave(control, conversation, kept, place, started).await;
    }
    let folder = project_of(control, text(asked, "folder")?, caller)?;
    let checkout = match asked["checkout"].as_str().map(str::trim) {
        Some(checkout) if !checkout.is_empty() => project_of(control, checkout, caller)?,
        _ => folder.clone(),
    };
    let owner = life::owner_of(control, conversation);
    let mut moves = false;
    if started {
        let Some(chat) = kept.as_ref() else {
            return Err("Where a chat runs is chosen before its first message.".into());
        };
        let had_one = chat.place == Place::Machine;
        if !had_one {
            return Err("Where a chat runs is chosen before its first message.".into());
        }
        if !chat.removed && chat.checkout != checkout {
            return Err(format!("This chat's computer works in {}.", chat.checkout));
        }
    } else if let Some(chat) = kept.as_ref() {
        moves = chat.checkout != checkout && control.machines().has_disk(&owner);
    }
    let state = control.machines().state(&owner).await;
    if state["available"] != json!(true) {
        return Err(life::for_chat(
            state["reason"]
                .as_str()
                .unwrap_or("This computer can't run one for a chat."),
        ));
    }
    if moves {
        // Nothing was asked of it yet, and its files are those of another folder.
        life::turn_off(
            control,
            conversation,
            "The computer was made again for another folder.",
        )
        .await?;
        control
            .machines()
            .erase(&owner, true)
            .await
            .map_err(|why| life::for_chat(&why.message))?;
    }
    let size = size.or(kept.as_ref().map(|chat| chat.size)).map_or_else(
        || store::folder_choice(control, &folder).map(|(_, size)| size),
        Ok,
    )?;
    let before = kept
        .filter(|chat| chat.place == Place::Machine && !chat.removed && chat.checkout == checkout);
    let chat = Kept {
        conversation: conversation.to_owned(),
        folder,
        checkout,
        place: Place::Machine,
        size,
        grew_from: before.as_ref().and_then(|chat| chat.grew_from),
        setup: before
            .as_ref()
            .map(|chat| chat.setup.clone())
            .unwrap_or_default(),
        removed: false,
        moved_to: String::new(),
        last_saved: before.as_ref().and_then(|chat| chat.last_saved),
        left_out: before
            .as_ref()
            .map(|chat| chat.left_out.clone())
            .unwrap_or_default(),
        missing: before.map(|chat| chat.missing).unwrap_or_default(),
    };
    take(control, &chat)?;
    let was = own_computer::has(conversation);
    own_computer::set(conversation, true);
    if let Err(why) = store::save(control, &chat) {
        own_computer::set(conversation, was);
        return Err(why);
    }
    if !was {
        end_agents(control, conversation).await;
    }
    tell(control, conversation);
    Ok(json!({ "place": place.word() }))
}

/// The chat runs in its folder or a worktree. One that had a computer must be done with it first.
async fn leave(
    control: &Arc<RemoteControl>,
    conversation: &str,
    kept: Option<Kept>,
    place: Place,
    started: bool,
) -> Result<Value, String> {
    let Some(chat) = kept else {
        return Ok(json!({ "place": place.word() }));
    };
    if chat.place == Place::Machine {
        if started && !chat.removed {
            return Err("Remove this chat's computer first. Then choose where it runs.".into());
        }
        if is_answering(control, conversation) {
            return Err("This chat's agent is working. Stop it first.".into());
        }
        if !chat.removed {
            throw_away(control, conversation).await?;
        }
        // The owner chose to work here with what it made, so the repository's own hooks count again.
        let mut mine = vec![chat.checkout.clone()];
        mine.extend(
            store::repositories(control, conversation)?
                .into_iter()
                .map(|one| one.checkout),
        );
        for checkout in mine {
            let taken = {
                let (db, account) = store::open(control)?;
                !store::others_in(&db, &account, conversation, &checkout)?.is_empty()
            };
            if !taken {
                git::note_own_computer(Path::new(&checkout), false)?;
            }
        }
        store::let_go(control, conversation)?;
    }
    store::change(control, conversation, |chat| {
        chat.place = place;
        chat.removed = false;
        chat.moved_to.clear();
    })?;
    // First the agents that were started for the computer end, and only then may one start without it.
    end_agents(control, conversation).await;
    own_computer::set(conversation, false);
    if chat.place == Place::Machine {
        super::super::sharing::machine_left(control, conversation);
        tell(control, conversation);
    }
    Ok(json!({ "place": place.word() }))
}

/// Erases the computer. What it saved last is what the chat's folder has.
async fn throw_away(control: &Arc<RemoteControl>, conversation: &str) -> Result<bool, String> {
    let saved = life::save_files(control, conversation).await;
    if let Err(why) = &saved {
        tracing::warn!(%why, "a chat's computer was removed before its last changes could be saved");
    }
    record::end(control, conversation).await;
    let known = control.build.machines.chat(conversation);
    work::end_all(&known, "The computer was removed.");
    known.close_door();
    control
        .machines()
        .erase(&life::owner_of(control, conversation), true)
        .await
        .map_err(|why| life::for_chat(&why.message))?;
    *lock(&known.now) = super::Now::default();
    Ok(saved.is_ok())
}

pub(super) async fn set_size(
    control: &Arc<RemoteControl>,
    conversation: &str,
    asked: &Value,
) -> Result<Value, String> {
    let size = size_of(asked)?.ok_or("Missing size.")?;
    let chat = life::here(control, conversation)?;
    if chat.size != size {
        let owner = life::owner_of(control, conversation);
        if control.machines().is_on(&owner) && !control.machines().is_idle(&owner, Duration::ZERO) {
            return Err(
                "Something is running on this chat's computer. Change its size after that.".into(),
            );
        }
        life::turn_off(
            control,
            conversation,
            "The computer started again with its new size.",
        )
        .await?;
        store::change(control, conversation, |chat| {
            chat.size = size;
            chat.grew_from = None;
        })?;
        tell(control, conversation);
    }
    life::state(control, conversation).await
}

/// Without `sure` nothing is removed, and the answer lists what would be lost.
pub(super) async fn remove(
    control: &Arc<RemoteControl>,
    conversation: &str,
    sure: bool,
) -> Result<Value, String> {
    let _one = control.build.machines.choosing.lock().await;
    let Some(chat) = store::kept(control, conversation)?
        .filter(|chat| chat.place == Place::Machine && !chat.removed)
    else {
        return life::state(control, conversation).await;
    };
    let owner = life::owner_of(control, conversation);
    if !sure {
        let mut lost = Vec::new();
        if control.machines().has_disk(&owner) {
            if let Err(why) = life::save_files(control, conversation).await {
                lost.push(format!(
                    "Changes since it was last saved. They couldn't be saved now: {why}"
                ));
            }
            let now = store::kept(control, conversation)?.unwrap_or(chat);
            lost.extend(now.left_out);
            lost.extend(
                work::commands_running(&control.build.machines.chat(conversation))
                    .into_iter()
                    .map(|command| format!("Running now: {command}")),
            );
            lost.push(LEFT_THERE.to_owned());
        }
        let mut state = life::state(control, conversation).await?;
        state["missing"] = json!(lost);
        return Ok(state);
    }
    end_agents(control, conversation).await;
    let saved = throw_away(control, conversation).await?;
    store::let_go(control, conversation)?;
    store::change(control, conversation, |chat| {
        chat.removed = true;
        chat.moved_to.clear();
        chat.grew_from = None;
        chat.setup.clear();
        chat.left_out.clear();
        chat.missing = if saved {
            Vec::new()
        } else {
            vec!["Changes made on the computer after it was last saved".to_owned()]
        };
    })?;
    super::super::sharing::machine_left(control, conversation);
    tell(control, conversation);
    life::state(control, conversation).await
}

pub(super) fn repositories(control: &RemoteControl, conversation: &str) -> Result<Value, String> {
    let all: Vec<Value> = store::repositories(control, conversation)?
        .into_iter()
        .map(|one| {
            let name = Path::new(&one.folder)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| one.folder.clone());
            json!({ "folder": one.folder, "name": name, "checkout": one.checkout, "main": one.main })
        })
        .collect();
    Ok(json!({ "repositories": all }))
}

/// Gives the chat one more project. It works there on a branch of its own, as it does in its first one.
pub(super) async fn add_repository(
    control: &Arc<RemoteControl>,
    conversation: &str,
    folder: &str,
    caller: &Caller,
) -> Result<Value, String> {
    let _one = control.build.machines.choosing.lock().await;
    let chat = life::here(control, conversation)?;
    let folder = project_of(control, folder, caller)?;
    let known = store::repositories(control, conversation)?;
    if folder == chat.folder || known.iter().any(|one| one.folder == folder) {
        return repositories(control, conversation);
    }
    if known.len() >= 8 {
        return Err("A chat can have 8 repositories.".into());
    }
    let named = life::owner_of(control, conversation).machine();
    let checkout = tokio::task::spawn_blocking({
        let folder = folder.clone();
        move || branch_of_its_own(Path::new(&folder), &named)
    })
    .await
    .map_err(|error| error.to_string())??;
    git::note_own_computer(Path::new(&checkout), true)?;
    store::claim(
        control,
        conversation,
        &Repository {
            folder,
            checkout,
            main: false,
        },
    )?;
    tell(control, conversation);
    repositories(control, conversation)
}

/// A worktree for this chat, made once. A folder without Git is used as it is.
#[allow(
    clippy::disallowed_methods,
    reason = "looks for the worktree Misty made and finds its real path"
)]
fn branch_of_its_own(folder: &Path, name: &str) -> Result<String, String> {
    let words = |path: PathBuf| {
        path.to_str()
            .map(str::to_owned)
            .ok_or_else(|| "This folder's name can't be read.".to_owned())
    };
    if !folder.join(".git").exists() {
        return words(folder.to_path_buf());
    }
    let repo = Repo::read(folder)?;
    if repo.head().is_none() {
        return Err("Make a first commit in this repository, then add it.".into());
    }
    let at = format!(".worktrees/{name}");
    let there = folder.join(&at);
    if !there.join(".git").exists() {
        keep_out_of_git(&repo)?;
        let branch = format!("misty/{name}");
        let known = repo.oid(&format!("refs/heads/{branch}"));
        drop(repo);
        LocalProjectAccess::new(folder).execute(ProjectRequest::GitWorktreeAdd {
            path: at,
            branch,
            create_branch: known.is_none(),
        })?;
    }
    words(std::fs::canonicalize(&there).map_err(|error| error.to_string())?)
}

/// Worktrees lie in the project's folder and don't belong into its commits.
#[allow(
    clippy::disallowed_methods,
    reason = "adds one line to the repository's own list of ignored files, which stays on this computer"
)]
fn keep_out_of_git(repo: &Repo) -> Result<(), String> {
    const LINE: &str = ".worktrees/";
    let file = repo
        .ask([
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "info/exclude",
        ])
        .map(PathBuf::from)
        .ok_or("This repository's list of ignored files wasn't found.")?;
    let mut words = std::fs::read_to_string(&file).unwrap_or_default();
    if words.lines().any(|line| line.trim() == LINE) {
        return Ok(());
    }
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    if !words.is_empty() && !words.ends_with('\n') {
        words.push('\n');
    }
    words.push_str(LINE);
    words.push('\n');
    std::fs::write(&file, words).map_err(|error| error.to_string())
}
