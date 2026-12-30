//! A Build chat's own small computer.
//!
//! It is the Bots' kind of computer, run by the same part of Misty (`bot_machine`), with a bigger system for coding.
//! The chat's agent stays outside. Its commands come here through the `machine` tools: changed files go in, the command
//! runs, and what it changed comes back. When the computer can't run, the command waits and says why, and nothing runs
//! on the owner's computer instead. Which chats have one is kept in `engine::own_computer` too, because every agent's
//! start asks there first.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde_json::{json, Value};

use super::tools::ToolCall;
use super::{text, Caller, RemoteControl, TurnEnd};
use crate::engine::own_computer;
use crate::host::bots::bot_machine::{InUse, KeptDoor};
use crate::host::bots::bot_screen::ScreenMemory;
use crate::tools::ChatWorkAction;

mod life;
mod moves;
mod place;
mod record;
mod setup;
mod store;
mod tool;
mod variables;
mod work;

pub(crate) use life::ScreenSeat;

/// What a command in a chat's computer did.
#[derive(Debug)]
pub(crate) struct Ran {
    pub exit_code: Option<i32>,
    pub output: String,
    pub timed_out: bool,
}

/// What is known about the chats' computers while this program runs. What has to outlive it is in the store.
#[derive(Default)]
pub(crate) struct ChatMachines {
    chats: Mutex<HashMap<String, Arc<Chat>>>,
    /// Choosing where a chat runs goes one at a time, so two chats can't both take a folder.
    choosing: tokio::sync::Mutex<()>,
    /// The projects whose setup runs now, by account and folder.
    building: Mutex<HashMap<(String, String), tokio::sync::watch::Receiver<bool>>>,
}

/// One chat's computer, as long as this program runs.
#[derive(Default)]
pub(crate) struct Chat {
    now: Mutex<Now>,
    /// What its agent last saw on the screen.
    screen: Mutex<ScreenMemory>,
    /// Lets what runs in the background reach the allowed addresses. It ends with the computer.
    door: Mutex<Option<KeptDoor>>,
}

#[derive(Default)]
struct Now {
    starting: bool,
    waits_for_setup: bool,
    /// Why it didn't start the last time.
    trouble: String,
    /// Addresses the owner allowed for as long as this computer runs, and those they said no to in this turn.
    hosts: Vec<String>,
    refused: HashSet<String>,
    runs: Vec<Arc<work::Background>>,
    previews: Vec<work::Preview>,
    recording: Option<record::Recording>,
    sampled: Option<record::Sampled>,
    saved: Option<std::time::Instant>,
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Chat {
    pub(crate) fn screen(&self) -> MutexGuard<'_, ScreenMemory> {
        lock(&self.screen)
    }

    /// Keeps the way to the allowed addresses open between two actions.
    pub(crate) fn keep_door(&self, computer: &InUse, hosts: &[String]) -> Result<(), String> {
        computer
            .keep_door(&mut lock(&self.door), hosts)
            .map_err(|why| life::for_chat(&why.message))
    }

    /// Closes it. The next use opens it with the addresses that are allowed then.
    fn close_door(&self) {
        let door = lock(&self.door).take();
        drop(door);
    }
}

impl ChatMachines {
    /// Whether this chat works on its own computer. While that can't be told, it counts as one, so nothing of it runs
    /// on the owner's computer by mistake.
    pub(crate) fn has(&self, conversation: &str) -> bool {
        own_computer::has(conversation) || own_computer::is_unknown()
    }

    fn chat(&self, conversation: &str) -> Arc<Chat> {
        Arc::clone(
            lock(&self.chats)
                .entry(conversation.to_owned())
                .or_default(),
        )
    }
}

/// Tells the windows that something about a chat's computer changed.
fn tell(control: &RemoteControl, conversation: &str) {
    control.tell_build("machines", json!({ "conversation": conversation }));
}

fn tell_folder(control: &RemoteControl, folder: &str) {
    control.tell_build("machines", json!({ "folder": folder }));
}

/// The real path of a project's folder on this computer. Another device names only folders that are open to it.
#[allow(
    clippy::disallowed_methods,
    reason = "finds the real path of a folder the owner chose, before anything is done with it"
)]
fn project_of(control: &RemoteControl, folder: &str, caller: &Caller) -> Result<String, String> {
    if folder.starts_with("ssh:") || folder.starts_with("device:") {
        return Err("A chat's own computer runs on the computer its folder is on.".into());
    }
    let real: PathBuf = match caller {
        Caller::App => {
            let path = Path::new(folder);
            if !path.is_absolute() {
                return Err("Choose a folder by its full path.".into());
            }
            std::fs::canonicalize(path)
                .ok()
                .filter(|path| path.is_dir())
                .ok_or_else(|| format!("{folder} isn't there any more."))?
        }
        Caller::Device(_) => control
            .project_bridge
            .folders
            .open(Path::new(folder))
            .map_err(|(_, why)| why)?,
    };
    let own = misty_core::files::paths::misty_home_dir();
    if real.parent().is_none() || own.is_some_and(|own| own.starts_with(&real)) {
        return Err("Choose a project's folder. This one holds Misty's own files too.".into());
    }
    real.to_str()
        .map(str::to_owned)
        .ok_or_else(|| "This folder's name can't be read.".into())
}

fn chat_of(asked: &Value) -> Result<&str, String> {
    let conversation = text(asked, "conversation")?;
    if conversation.len() > 200 || conversation.chars().any(char::is_control) {
        return Err("This isn't a chat.".into());
    }
    Ok(conversation)
}

pub(super) async fn handle(
    control: &Arc<RemoteControl>,
    asked: Value,
    caller: Caller,
) -> Result<Value, String> {
    let ask = text(&asked, "ask")?;
    match ask {
        "sizes" => return life::sizes(control).await,
        "folder_place" | "choose_folder_place" => {
            return place::of_folder(control, ask, &asked, &caller)
        }
        "setup" | "approve_setup" | "rebuild_setup" | "restore_setup" => {
            return setup::handle(control, ask, &asked, &caller).await
        }
        "variables" | "set_variable" | "set_hosts" => {
            let shown = variables::handle(control, ask, &asked, &caller)?;
            if ask != "variables" {
                let folder = project_of(control, text(&asked, "folder")?, &caller)?;
                life::hosts_changed(control, &folder);
                tell_folder(control, &folder);
            }
            return Ok(shown);
        }
        "load_image" => {
            caller.only_here()?;
            let name = control
                .machines()
                .load_image(Path::new(text(&asked, "path")?), text(&asked, "sha256")?)
                .await
                .map_err(|why| life::for_chat(&why.message))?;
            control.tell_build("machines", json!({}));
            return Ok(json!({ "name": name }));
        }
        _ => {}
    }
    let conversation = chat_of(&asked)?;
    match ask {
        "state" => life::state(control, conversation).await,
        "place" => place::of_chat(control, conversation),
        "choose_place" => place::choose(control, conversation, &asked, &caller).await,
        "set_size" => place::set_size(control, conversation, &asked).await,
        "start" => life::start(control, conversation).await,
        "sleep" => {
            life::sleep(control, conversation).await?;
            life::state(control, conversation).await
        }
        "remove" => place::remove(control, conversation, asked["sure"] == json!(true)).await,
        "repositories" => place::repositories(control, conversation),
        "add_repository" => {
            place::add_repository(control, conversation, text(&asked, "folder")?, &caller).await
        }
        "usage" => record::usage(control, conversation, asked["since"].as_i64()),
        "record" => record::record(control, conversation, &asked).await,
        "recordings" => record::recordings(control, conversation),
        "picture" => life::picture(control, conversation).await,
        "take_over" => {
            life::take_over(control, conversation, asked["on"] == json!(true))?;
            life::state(control, conversation).await
        }
        "input" => life::input(control, conversation, asked["input"].clone()).await,
        "move_targets" => moves::targets(control, conversation).await,
        "move" => {
            caller.only_here()?;
            moves::to(control, conversation, text(&asked, "target")?).await
        }
        _ => work::handle(control, ask, conversation, &asked).await,
    }
}

pub(super) async fn tool(
    control: &Arc<RemoteControl>,
    work: ChatWorkAction,
    call: &ToolCall<'_>,
) -> Result<Value, String> {
    tool::answer(control, work, call).await
}

/// Runs one command in a chat's own computer, and waits for its room there. `cwd` is a folder of the chat, by its path
/// here or from the top of the project. Letting go of this stops the command.
pub(super) async fn run_in(
    control: &Arc<RemoteControl>,
    conversation: &str,
    argv: &[String],
    cwd: Option<&str>,
    timeout_secs: u64,
) -> Result<Ran, String> {
    let done = life::run(
        control,
        conversation,
        argv,
        cwd,
        Duration::from_secs(timeout_secs.max(1)),
    )
    .await?;
    let mut output = done.output;
    for host in &done.closed {
        output.push_str(&format!(
            "\n{host} isn't an address this chat's computer may reach. Its owner can allow it.\n"
        ));
    }
    output.push_str(&done.notes);
    Ok(Ran {
        exit_code: done.exit_code,
        output,
        timed_out: done.timed_out,
    })
}

/// The port on 127.0.0.1 of a preview that is ready. It is always one of this chat's own computer, never an app's
/// outside it.
pub(super) async fn preview_port(
    control: &Arc<RemoteControl>,
    conversation: &str,
    preview_id: &str,
) -> Option<u16> {
    if !own_computer::has(conversation) || !life::is_on(control, conversation) {
        return None;
    }
    work::ready_port(&control.build.machines.chat(conversation), preview_id)
}

/// The previews of a chat's computer, from memory.
pub(super) fn shared_previews(control: &Arc<RemoteControl>, conversation: &str) -> Vec<Value> {
    if !own_computer::has(conversation) {
        return Vec::new();
    }
    work::short_previews(&control.build.machines.chat(conversation))
}

/// Reads which chats have a computer before any agent can start, and looks after the computers from then on.
pub(super) fn keep(control: &Arc<RemoteControl>) {
    know(control);
    if let Err(why) = setup::cut_off(control) {
        tracing::warn!(%why, "setups that were cut off couldn't be marked");
    }
    let weak = Arc::downgrade(control);
    control.runtime.spawn(async move {
        let mut every = tokio::time::interval(Duration::from_secs(30));
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            every.tick().await;
            let Some(control) = weak.upgrade() else { break };
            if own_computer::is_unknown() {
                know(&control);
            }
            life::look_after(&control).await;
        }
    });
}

fn know(control: &RemoteControl) {
    let chats = store::all(control).map(|chats| {
        chats
            .into_iter()
            .filter(|chat| chat.place == store::Place::Machine)
            .map(|chat| chat.conversation)
            .collect()
    });
    if let Err(why) = &chats {
        tracing::error!(%why, "the chats with a computer of their own couldn't be read, so no agent starts");
    }
    own_computer::know(chats);
}

/// What the turn did is saved here at once, and an address the owner refused may be asked for again.
pub(super) fn turn_ended(control: &Arc<RemoteControl>, ended: &TurnEnd<'_>) {
    if !own_computer::has(ended.conversation) {
        return;
    }
    let conversation = ended.conversation.to_owned();
    lock(&control.build.machines.chat(&conversation).now)
        .refused
        .clear();
    let this = Arc::clone(control);
    control.runtime.spawn(async move {
        if let Err(why) = life::save_files(&this, &conversation).await {
            tracing::warn!(%why, "a chat's files couldn't be saved after its turn");
        }
    });
}

/// Brings the chat's folder here up to date before its agent reads files, while something runs in the computer that
/// could have changed them.
pub(crate) async fn before_files(control: &Arc<RemoteControl>, conversation: &str) {
    if work::is_working(&control.build.machines.chat(conversation)) {
        if let Err(why) = life::save_files(control, conversation).await {
            tracing::debug!(%why, "a chat's folder wasn't brought up to date before a read");
        }
    }
}

/// The computer of a chat with its screen, for the `screen` tools.
pub(crate) async fn screen_of(
    control: &Arc<RemoteControl>,
    conversation: &str,
) -> Result<ScreenSeat, String> {
    life::screen_of(control, conversation).await
}

/// Opens an address the owner allowed just now, for as long as the computer is on or for the whole project.
pub(crate) fn open_address(
    control: &Arc<RemoteControl>,
    conversation: &str,
    host: &str,
    always: bool,
) -> Result<(), String> {
    let host = variables::address(host)?;
    if always {
        let folder = life::here(control, conversation)?.folder;
        variables::open_also(control, &folder, &host)?;
        life::hosts_changed(control, &folder);
        tell_folder(control, &folder);
        return Ok(());
    }
    let known = control.build.machines.chat(conversation);
    {
        let mut now = lock(&known.now);
        if !now.hosts.contains(&host) {
            now.hosts.push(host);
        }
    }
    let repositories = store::repositories(control, conversation)?;
    life::open_again(control, conversation, &repositories);
    Ok(())
}

/// The words of a chat's computer. The part that runs it speaks of Bots.
pub(crate) fn for_chat(words: &str) -> String {
    life::for_chat(words)
}

/// Every folder the chat works in: its own, and the other repositories it was given.
pub(crate) fn folders(control: &RemoteControl, conversation: &str) -> Vec<String> {
    if !own_computer::has(conversation) {
        return Vec::new();
    }
    store::repositories(control, conversation)
        .unwrap_or_default()
        .into_iter()
        .map(|one| one.checkout)
        .collect()
}

/// Writes a step into the recording that runs now, if one does.
pub(crate) fn note_step(control: &RemoteControl, conversation: &str, label: &str) {
    record::note(&control.build.machines.chat(conversation), label);
}
