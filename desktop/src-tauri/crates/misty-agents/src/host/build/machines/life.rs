//! A chat's computer from its first start to its sleep: what it is started with, running a command in it, and keeping
//! the chat's files here safe.

#![allow(
    clippy::disallowed_methods,
    reason = "looks at the chat's own folders, after every link, and asks the system how much room this computer has"
)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::super::{now, RemoteControl};
use super::store::{self, Kept, Place, Repository, Size};
use super::variables::{self, Hides};
use super::{lock, record, setup, tell, work, Chat};
use crate::host::bots::bot_machine::{
    name_there, InUse, JobCommand, Machines, Owner, Plan, Trouble,
};
use misty_core::clock::now_ms_u64 as now_ms;

/// A computer nobody uses goes to sleep after this. One where something of the chat's goes on stays longer.
const IDLE: Duration = Duration::from_secs(15 * 60);
const IDLE_AT_WORK: Duration = Duration::from_secs(60 * 60);
/// How often what is in the computer is saved here while it is on.
const SAVES_EVERY: Duration = Duration::from_secs(5 * 60);
/// While something runs in it, so that a server there sees what is changed here soon.
const SAVES_EVERY_AT_WORK: Duration = Duration::from_secs(25);
/// What a computer leaves of this one's memory for everything else.
const KEEPS_MIB: u64 = 2048;

/// The same words about a chat. `bot_machine` speaks of Bots, whose computers it runs too.
pub(super) fn for_chat(words: &str) -> String {
    [
        (
            "This Bot is working on its computer. Stop its job",
            "Something is running on this chat's computer. Stop it",
        ),
        ("This Bot's own computer", "This chat's own computer"),
        ("This Bot's computer", "This chat's computer"),
        ("this Bot's computer", "this chat's computer"),
        ("the Bot's own computer", "the chat's own computer"),
        ("the Bot's computer", "the chat's computer"),
        ("a Bot's computer", "a chat's computer"),
        ("the Bots' disks", "the disks"),
        ("Bots can't have", "Chats can't have"),
        ("Bots can have", "Chats can have"),
        ("No Bot may reach", "A chat's computer never reaches"),
        ("and Bots don't press that", "and agents don't press that"),
        ("that Bots never fill in", "that agents never fill in"),
        (
            "Bots never fill in a password",
            "Agents never fill in a password",
        ),
        ("add it to the Bot's internet addresses", "allow it"),
        ("and trading for Bots", "and trading there"),
        ("The job's files", "The project's files"),
        ("the job's folder", "the chat's folder"),
        ("the job's own version", "the version in the chat's folder"),
    ]
    .iter()
    .fold(words.to_owned(), |words, (from, to)| {
        words.replace(from, to)
    })
}

fn failed(why: Trouble) -> String {
    for_chat(&why.message)
}

pub(super) fn owner_of(control: &RemoteControl, conversation: &str) -> Owner {
    Owner::Chat {
        account: control.account_id(),
        conversation: conversation.to_owned(),
    }
}

pub(super) fn is_on(control: &RemoteControl, conversation: &str) -> bool {
    control.machines().is_on(&owner_of(control, conversation))
}

/// The chat as it is kept, when it works on its own computer here now.
pub(super) fn here(control: &RemoteControl, conversation: &str) -> Result<Kept, String> {
    let chat = store::kept(control, conversation)?
        .filter(|chat| chat.place == Place::Machine)
        .ok_or("This chat has no computer of its own.")?;
    if chat.removed {
        return Err("This chat's computer was removed, so nothing ran. Its owner can start a new one or choose where the chat runs.".into());
    }
    if !chat.moved_to.is_empty() {
        return Err(format!(
            "This chat moved to {}, so nothing ran here. Its owner can start its computer here again.",
            chat.moved_to
        ));
    }
    Ok(chat)
}

/// Everything a use of the computer needs.
pub(super) struct Ready {
    pub owner: Owner,
    /// The chat's project, and the other repositories that belong to the chat.
    pub root: PathBuf,
    pub others: Vec<PathBuf>,
    pub hosts: Vec<String>,
    pub env: Vec<(String, String)>,
    /// What the agent should know about the setup.
    pub note: String,
}

impl Ready {
    pub(super) fn roots(&self) -> Vec<PathBuf> {
        std::iter::once(self.root.clone())
            .chain(self.others.iter().cloned())
            .collect()
    }

    pub(super) fn hides(&self) -> Hides {
        Hides::new(&self.env)
    }

    /// Which of the chat's repositories a folder is in, and its real path. `cwd` starts at the project's top.
    pub(super) fn find(&self, cwd: Option<&str>) -> Result<(PathBuf, PathBuf), String> {
        let asked = cwd.map(str::trim).filter(|cwd| !cwd.is_empty());
        let Some(asked) = asked else {
            return Ok((self.root.clone(), self.root.clone()));
        };
        let refused = || format!("{asked} isn't a folder of this chat.");
        let real = std::fs::canonicalize(self.root.join(asked)).map_err(|_| refused())?;
        let root = self
            .roots()
            .into_iter()
            .find(|root| real.starts_with(root))
            .ok_or_else(refused)?;
        real.is_dir().then_some((root, real)).ok_or_else(refused)
    }
}

/// The addresses a chat's computer may reach now: the package registries, and what the owner allowed.
pub(super) fn hosts_of(
    control: &RemoteControl,
    conversation: &str,
    repositories: &[Repository],
) -> Result<Vec<String>, String> {
    let mut hosts: Vec<String> = variables::REGISTRIES
        .iter()
        .map(|host| (*host).to_owned())
        .collect();
    for repository in repositories {
        hosts.extend(variables::opened(control, &repository.folder)?);
    }
    hosts.extend(
        lock(&control.build.machines.chat(conversation).now)
            .hosts
            .iter()
            .cloned(),
    );
    hosts.sort();
    hosts.dedup();
    Ok(hosts)
}

/// Checks that the chat may use its computer now, waits for the project's setup when it is the first time, and says
/// how the computer is made.
pub(super) async fn ready(
    control: &Arc<RemoteControl>,
    conversation: &str,
) -> Result<Ready, String> {
    let chat = here(control, conversation)?;
    let root = PathBuf::from(&chat.checkout);
    if !root.is_dir() {
        return Err(format!(
            "{} isn't there any more, so nothing ran.",
            chat.checkout
        ));
    }
    // It has the folder already. Asking again is what keeps two computers out of the same files, whatever happened.
    super::place::take(control, &chat)?;
    let repositories = store::repositories(control, conversation)?;
    let owner = owner_of(control, conversation);
    let machines = Arc::clone(control.machines());
    let mut plan = Plan {
        room: chat.size.room(),
        from: None,
        from_disk_mib: 0,
        names: repositories
            .iter()
            .map(|one| {
                (
                    PathBuf::from(&one.checkout),
                    name_there(Path::new(&one.folder)),
                )
            })
            .collect(),
    };
    let mut note = String::new();
    if !machines.has_disk(&owner) {
        let (disk, words) = setup::disk_for(control, conversation, &chat.folder).await?;
        note = words;
        let commands = disk
            .as_ref()
            .map(|disk| disk.commands.clone())
            .unwrap_or_default();
        if let Some(disk) = disk {
            plan.from = Some(disk.name);
            plan.from_disk_mib = disk.disk_mib;
        }
        store::change(control, conversation, |chat| chat.setup = commands)?;
    }
    machines.plan(&owner, plan);
    let mut env = Vec::new();
    for repository in &repositories {
        for (name, value) in variables::load(control, &repository.folder).await? {
            if !env.iter().any(|(known, _)| *known == name) {
                env.push((name, value));
            }
        }
    }
    let others = repositories
        .iter()
        .filter(|one| !one.main && Path::new(&one.checkout).is_dir())
        .map(|one| PathBuf::from(&one.checkout))
        .collect();
    Ok(Ready {
        owner,
        root,
        others,
        hosts: hosts_of(control, conversation, &repositories)?,
        env,
        note,
    })
}

/// The computer, on and with its way to the allowed addresses open. What can't be started says why here and in the
/// chat's own window.
pub(super) async fn turn_on(
    control: &Arc<RemoteControl>,
    conversation: &str,
    ready: &Ready,
) -> Result<InUse, String> {
    let chat = control.build.machines.chat(conversation);
    tell(control, conversation);
    let started = control.machines().using(&ready.owner, &ready.hosts).await;
    lock(&chat.now).trouble = match &started {
        Ok(_) => String::new(),
        Err(why) => for_chat(&why.message),
    };
    let used = started.map_err(|why| {
        format!(
            "This chat's computer didn't start, so nothing ran: {}",
            for_chat(&why.message)
        )
    });
    tell(control, conversation);
    let used = used?;
    chat.keep_door(&used, &ready.hosts)?;
    note_lost(control, conversation);
    Ok(used)
}

/// When its disk was gone, the owner is told what couldn't be brought back.
fn note_lost(control: &RemoteControl, conversation: &str) {
    if !control
        .machines()
        .was_lost(&owner_of(control, conversation))
    {
        return;
    }
    let kept = store::change(control, conversation, |chat| {
        chat.missing = vec![
            "Programs, databases and other files outside the project, from after the computer last slept"
                .to_owned(),
        ];
        let left = std::mem::take(&mut chat.left_out);
        chat.missing.extend(left);
    });
    if let Err(why) = kept {
        tracing::warn!(%why, "what a chat's computer lost couldn't be written down");
    }
}

pub(super) struct Done {
    pub exit_code: Option<i32>,
    /// Both outputs, without the values of variables.
    pub output: String,
    pub timed_out: bool,
    /// Addresses it asked for and that are closed.
    pub closed: Vec<String>,
    /// What else has to be known, as whole lines.
    pub notes: String,
}

/// Ends a command that nobody waits for any more.
struct StopsWith(Arc<AtomicBool>);

impl Drop for StopsWith {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Programs that need macOS. This Mac's own simulators are there for that, through the device tools.
pub(super) fn apple_work(argv: &[String]) -> Option<String> {
    let word = argv
        .iter()
        .flat_map(|part| {
            part.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_')))
        })
        .find(|word| {
            matches!(
                *word,
                "xcodebuild" | "xcrun" | "simctl" | "xcode-select" | "devicectl"
            )
        })?;
    // Searching the project for the word is fine. Only a command that would start the program isn't.
    let reads = argv.first().is_some_and(|program| {
        let name = program.rsplit('/').next().unwrap_or_default();
        matches!(
            name,
            "grep" | "rg" | "cat" | "sed" | "find" | "ls" | "head" | "tail" | "echo"
        )
    });
    if reads {
        return None;
    }
    Some(if cfg!(target_os = "macos") {
        format!("{word} doesn't run in this chat's Linux computer. The owner builds and runs the app on this Mac, and Misty's device tools then look at it and work it in this Mac's own simulators.")
    } else {
        format!("{word} needs a Mac, and this chat works on a Linux computer. Its owner can move the chat to a Mac.")
    })
}

/// Runs one command and waits for it. The project's files go in first, and what changed comes back.
pub(super) async fn run(
    control: &Arc<RemoteControl>,
    conversation: &str,
    argv: &[String],
    cwd: Option<&str>,
    timeout: Duration,
) -> Result<Done, String> {
    let fine = argv
        .first()
        .is_some_and(|program| !program.trim().is_empty())
        && argv.iter().all(|part| !part.contains('\0'));
    if !fine {
        return Err("Give the command as a list of words, the program first.".into());
    }
    if let Some(why) = apple_work(argv) {
        return Err(why);
    }
    let ready = ready(control, conversation).await?;
    let (root, dir) = ready.find(cwd)?;
    drop(turn_on(control, conversation, &ready).await?);
    let began = now_ms();
    let stopped = Arc::new(AtomicBool::new(false));
    let _stops = StopsWith(Arc::clone(&stopped));
    let hides = ready.hides();
    let others: Vec<PathBuf> = ready
        .roots()
        .into_iter()
        .filter(|one| *one != root)
        .collect();
    let (machines, owner, argv) = (
        Arc::clone(control.machines()),
        ready.owner.clone(),
        argv.to_vec(),
    );
    let (hosts, env, note) = (ready.hosts, ready.env, ready.note);
    // It goes on by itself, so that a command that is let go of is still ended there and its files come back.
    let ran = tokio::spawn({
        let (machines, owner) = (Arc::clone(&machines), owner.clone());
        async move {
            let command = JobCommand {
                root: &root,
                dir: Some(&dir),
                argv: &argv,
                hosts: &[],
                timeout,
                always: &[],
            };
            machines
                .run_with(&owner, &hosts, &command, &env, &others, &stopped)
                .await
        }
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|why| hides.words(&failed(why)))?;
    saved(control, conversation, None);
    let mut notes = note;
    if ran.out_of_memory {
        notes.push_str(&grow(control, conversation).await);
    }
    let mut output = ran.stdout;
    if !output.is_empty() && !ran.stderr.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }
    output.push_str(&for_chat(&ran.stderr));
    Ok(Done {
        exit_code: (!ran.too_long).then_some(ran.code),
        output: hides.words(&output),
        timed_out: ran.too_long,
        closed: closed_since(&machines, &owner, began),
        notes,
    })
}

/// The addresses its door kept closed since then, as the owner would write them.
pub(super) fn closed_since(machines: &Arc<Machines>, owner: &Owner, since: u64) -> Vec<String> {
    let Some(used) = machines.if_on(owner, &[]) else {
        return Vec::new();
    };
    let mut closed: Vec<String> = used
        .turned_away_since(since)
        .into_iter()
        .map(|refused| match refused.port {
            80 | 443 => refused.host,
            port => format!("{}:{port}", refused.host),
        })
        .collect();
    closed.sort();
    closed.dedup();
    closed
}

/// Writes down that everything is here now, and what stayed there.
fn saved(control: &RemoteControl, conversation: &str, left_out: Option<Vec<String>>) {
    lock(&control.build.machines.chat(conversation).now).saved = Some(Instant::now());
    let kept = store::change(control, conversation, |chat| {
        chat.last_saved = Some(now());
        if let Some(left_out) = left_out {
            chat.left_out = left_out;
        }
    });
    if let Err(why) = kept {
        tracing::warn!(%why, "when a chat's files were saved couldn't be written down");
    }
}

/// Moves a computer that ran out of memory up one size, once. The owner decides about anything beyond that.
pub(super) async fn grow(control: &Arc<RemoteControl>, conversation: &str) -> String {
    const RAN_OUT: &str = "\nThis chat's computer ran out of memory and ended a program.";
    let Ok(chat) = here(control, conversation) else {
        return format!("{RAN_OUT}\n");
    };
    let words = |size: Size| size.room().memory_mib / 1024;
    if chat.grew_from.is_some() {
        return format!(
            "{RAN_OUT} It already moved up to {} GB once. Its owner can choose a bigger size.\n",
            words(chat.size)
        );
    }
    let Some(next) = chat.size.next() else {
        return format!("{RAN_OUT} It has the biggest size already.\n");
    };
    let (memory, _) = whole(control).await;
    if !fits(next, memory, u64::MAX) {
        return format!(
            "{RAN_OUT} The next size needs {} GB, more than this computer can give.\n",
            words(next)
        );
    }
    let grown = store::change(control, conversation, |now| {
        now.grew_from = Some(now.size);
        now.size = next;
    });
    if let Err(why) = grown {
        return format!("{RAN_OUT} Its size couldn't be changed: {why}\n");
    }
    if let Err(why) = turn_off(
        control,
        conversation,
        "The computer got more memory and started again.",
    )
    .await
    {
        return format!(
            "{RAN_OUT} It gets {} GB when it starts again: {why}\n",
            words(next)
        );
    }
    tell(control, conversation);
    format!(
        "{RAN_OUT} It has {} GB from now on. Run the command again.\n",
        words(next)
    )
}

/// Turns the computer off after bringing its files back. What ran in the background ends with it.
pub(super) async fn turn_off(
    control: &Arc<RemoteControl>,
    conversation: &str,
    why: &str,
) -> Result<(), String> {
    if !is_on(control, conversation) {
        return Ok(());
    }
    save_files(control, conversation).await?;
    record::end(control, conversation).await;
    let chat = control.build.machines.chat(conversation);
    work::end_all(&chat, why);
    chat.close_door();
    control
        .machines()
        .turn_off(&owner_of(control, conversation))
        .await
        .map_err(failed)?;
    lock(&chat.now).sampled = None;
    tell(control, conversation);
    Ok(())
}

/// Brings back what changed in the computer and puts in what changed here. One that is off has nothing new.
pub(super) async fn save_files(
    control: &Arc<RemoteControl>,
    conversation: &str,
) -> Result<(), String> {
    if !is_on(control, conversation) {
        return Ok(());
    }
    let owner = owner_of(control, conversation);
    let mut left = Vec::new();
    for repository in store::repositories(control, conversation)? {
        let said = control
            .machines()
            .sync_quietly(&owner, Path::new(&repository.checkout))
            .await
            .map_err(failed)?;
        left.extend(
            said["left_out"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|part| part["path"].as_str())
                .take(50)
                .map(str::to_owned),
        );
    }
    saved(control, conversation, Some(left));
    Ok(())
}

pub(super) async fn sleep(control: &Arc<RemoteControl>, conversation: &str) -> Result<(), String> {
    here(control, conversation)?;
    let owner = owner_of(control, conversation);
    let machines = Arc::clone(control.machines());
    if machines.is_on(&owner) && !machines.is_idle(&owner, Duration::ZERO) {
        return Err("Something is running on this chat's computer, or you have its screen. Finish that first.".into());
    }
    if !machines.has_disk(&owner) {
        return Ok(());
    }
    turn_off(control, conversation, "The computer went to sleep.").await?;
    machines.sleep(&owner).await.map_err(failed)?;
    // What was lost before is behind it now: from here on, this copy is what it goes back to.
    store::change(control, conversation, |chat| chat.missing.clear())?;
    tell(control, conversation);
    Ok(())
}

/// Starts the computer without waiting for it. What the owner sees meanwhile comes from `state`.
pub(super) async fn start(
    control: &Arc<RemoteControl>,
    conversation: &str,
) -> Result<Value, String> {
    let chat = store::kept(control, conversation)?
        .filter(|chat| chat.place == Place::Machine)
        .ok_or("This chat has no computer of its own.")?;
    if chat.removed || !chat.moved_to.is_empty() {
        store::change(control, conversation, |chat| {
            chat.removed = false;
            chat.moved_to.clear();
            chat.missing.clear();
            chat.grew_from = None;
        })?;
        crate::engine::own_computer::set(conversation, true);
    }
    let known = control.build.machines.chat(conversation);
    let first = !std::mem::replace(&mut lock(&known.now).starting, true);
    if first {
        let (this, conversation) = (Arc::clone(control), conversation.to_owned());
        control.runtime.spawn(async move {
            let went = async {
                let ready = ready(&this, &conversation).await?;
                let used = turn_on(&this, &conversation, &ready).await?;
                for root in ready.roots() {
                    used.push(&root, &[]).await.map_err(failed)?;
                }
                Ok::<_, String>(())
            }
            .await;
            {
                let mut now = lock(&known.now);
                now.starting = false;
                if let Err(why) = went {
                    now.trouble = why;
                }
            }
            tell(&this, &conversation);
        });
    }
    state(control, conversation).await
}

pub(super) async fn state(
    control: &Arc<RemoteControl>,
    conversation: &str,
) -> Result<Value, String> {
    let owner = owner_of(control, conversation);
    let machines = Arc::clone(control.machines());
    let kept = store::kept(control, conversation)?;
    let has_one = kept
        .as_ref()
        .is_some_and(|chat| chat.place == Place::Machine && !chat.removed);
    let size = kept.as_ref().map_or(Size::USUAL, |chat| chat.size);
    // Before the computer itself is looked at: one that comes on in between is then on, and never seems to be gone.
    let known = control.build.machines.chat(conversation);
    let (starting, waits_for_setup, trouble, recording) = {
        let now = lock(&known.now);
        (
            now.starting,
            now.waits_for_setup,
            now.trouble.clone(),
            now.recording.is_some(),
        )
    };
    let mut said = machines.state(&owner).await;
    let (running, most) = machines.how_many(size.room()).await;
    let folder = kept
        .as_ref()
        .map(|chat| chat.folder.clone())
        .unwrap_or_default();
    let setting_up = has_one && setup::is_building(control, &folder);
    let queued = machines.waits(&owner).map(|why| for_chat(&why));
    let available = said["available"] == json!(true);
    let mut reason = for_chat(said["reason"].as_str().unwrap_or_default());
    let moved_to = kept
        .as_ref()
        .map(|chat| chat.moved_to.clone())
        .unwrap_or_default();
    let stage = match said["state"].as_str().unwrap_or("none") {
        _ if !has_one => "none",
        _ if !moved_to.is_empty() => {
            reason = format!("This chat moved to {moved_to}.");
            "stopped"
        }
        "running" => "running",
        _ if queued.is_some() => {
            reason = queued.unwrap_or_default();
            "queued"
        }
        "getting" => "getting",
        "starting" => "starting",
        _ if waits_for_setup => "setting_up",
        _ if starting => "starting",
        _ if !available => "failed",
        _ if !trouble.is_empty() => {
            reason = trouble;
            "failed"
        }
        "sleeping" => "sleeping",
        "stopped" => "stopped",
        _ => "none",
    };
    if !available && reason.is_empty() {
        reason = for_chat(said["reason"].as_str().unwrap_or_default());
    }
    Ok(json!({
        "available": available,
        "stage": stage,
        "reason": reason,
        "size": size.word(),
        "grew_from": kept.as_ref().and_then(|chat| chat.grew_from).map(Size::word),
        "bytes": said["bytes"].take(),
        "got_bytes": said["got_bytes"].take(),
        "download_bytes": said["download_bytes"].take(),
        "running": running,
        "most_running": most,
        "taken_over": said["taken_over"] == json!(true),
        "recording": recording,
        "setting_up": setting_up,
        "last_saved_at": kept.as_ref().and_then(|chat| chat.last_saved),
        "missing": kept.map(|chat| chat.missing).unwrap_or_default(),
    }))
}

/// This computer's whole memory, and the free space where the disks are, in MiB.
async fn whole(control: &RemoteControl) -> (u64, u64) {
    let folder = crate::host::bots::bot_machine::machines_folder(control.host_dir());
    tokio::task::spawn_blocking(move || (whole_memory(), free_disk(&folder)))
        .await
        .unwrap_or((0, 0))
}

fn said_by(program: &str, args: &[&str], more: Option<&Path>) -> String {
    std::process::Command::new(program)
        .args(args)
        .args(more)
        .stdin(std::process::Stdio::null())
        .output()
        .map(|said| String::from_utf8_lossy(&said.stdout).into_owned())
        .unwrap_or_default()
}

fn whole_memory() -> u64 {
    if cfg!(target_os = "linux") {
        return std::fs::read_to_string("/proc/meminfo")
            .unwrap_or_default()
            .lines()
            .find_map(|line| line.strip_prefix("MemTotal:"))
            .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
            .map_or(0, |kib| kib / 1024);
    }
    said_by("/usr/sbin/sysctl", &["-n", "hw.memsize"], None)
        .trim()
        .parse::<u64>()
        .map_or(0, |bytes| bytes / (1024 * 1024))
}

fn free_disk(folder: &Path) -> u64 {
    // Before the first computer the folder isn't there yet.
    let there = folder.ancestors().find(|place| place.is_dir());
    let said = said_by("/bin/df", &["-Pk"], there);
    said.lines()
        .nth(1)
        .and_then(|line| line.split_whitespace().nth(3)?.parse::<u64>().ok())
        .map_or(0, |kib| kib / 1024)
}

fn fits(size: Size, memory: u64, disk: u64) -> bool {
    let room = size.room();
    u64::from(room.memory_mib) + KEEPS_MIB <= memory && u64::from(room.disk_mib) <= disk
}

pub(super) async fn sizes(control: &Arc<RemoteControl>) -> Result<Value, String> {
    let (memory, disk) = whole(control).await;
    let sizes: Vec<Value> = Size::ALL
        .into_iter()
        .map(|size| {
            let room = size.room();
            json!({
                "size": size.word(), "cpus": room.cpus, "memory_mib": room.memory_mib,
                "disk_mib": room.disk_mib, "fits": fits(size, memory, disk),
            })
        })
        .collect();
    Ok(json!({ "sizes": sizes, "free_memory_mib": control.machines().free_memory().await }))
}

pub(super) async fn picture(
    control: &Arc<RemoteControl>,
    conversation: &str,
) -> Result<Value, String> {
    match control
        .machines()
        .frame(&owner_of(control, conversation))
        .await
    {
        Ok(frame) => Ok(json!({ "picture": frame["picture"] })),
        // Nothing to see is an answer: the window asks every second.
        Err(why) if why.code == "gone" => Ok(json!({ "picture": null })),
        Err(why) => Err(failed(why)),
    }
}

pub(super) fn take_over(
    control: &RemoteControl,
    conversation: &str,
    on: bool,
) -> Result<(), String> {
    control
        .machines()
        .take_over(&owner_of(control, conversation), on)
        .map_err(failed)?;
    super::note_step(
        control,
        conversation,
        if on {
            "The owner took over"
        } else {
            "The owner handed back"
        },
    );
    tell(control, conversation);
    Ok(())
}

pub(super) async fn input(
    control: &Arc<RemoteControl>,
    conversation: &str,
    input: Value,
) -> Result<Value, String> {
    if input["kind"] == json!("click") {
        super::note_step(control, conversation, "The owner clicked");
    }
    control
        .machines()
        .owner_does(&owner_of(control, conversation), input)
        .await
        .map_err(failed)?;
    Ok(json!({ "ok": true }))
}

/// Opens the door to what the owner allowed just now, and closes it to what they took back.
pub(super) fn hosts_changed(control: &Arc<RemoteControl>, folder: &str) {
    let chats = match store::mine(control) {
        Ok(chats) => chats,
        Err(why) => {
            tracing::warn!(%why, "the chats of a folder couldn't be read");
            Vec::new()
        }
    };
    for chat in chats {
        let repositories = store::repositories(control, &chat.conversation).unwrap_or_default();
        if repositories.iter().any(|one| one.folder == folder) {
            open_again(control, &chat.conversation, &repositories);
        }
    }
}

/// Gives a computer that is on the addresses that are allowed now. When they can't be read, it reaches none.
pub(super) fn open_again(
    control: &Arc<RemoteControl>,
    conversation: &str,
    repositories: &[Repository],
) {
    let chat = control.build.machines.chat(conversation);
    chat.close_door();
    let owner = owner_of(control, conversation);
    let Some(used) = control.machines().if_on(&owner, &[]) else {
        return;
    };
    let opened = hosts_of(control, conversation, repositories)
        .and_then(|hosts| chat.keep_door(&used, &hosts));
    if let Err(why) = opened {
        tracing::warn!(%why, "a chat's computer has no way out until it is used again");
    }
}

/// A chat's computer with its screen, as the `screen` tools use it.
pub(crate) struct ScreenSeat {
    pub computer: InUse,
    pub chat: Arc<Chat>,
    pub root: PathBuf,
    /// Addresses its browser may open: what its door leads to, and the chat's own previews.
    pub hosts: Vec<String>,
}

pub(super) async fn screen_of(
    control: &Arc<RemoteControl>,
    conversation: &str,
) -> Result<ScreenSeat, String> {
    let ready = ready(control, conversation).await?;
    let computer = turn_on(control, conversation, &ready).await?;
    let chat = control.build.machines.chat(conversation);
    let mut hosts = ready.hosts;
    for port in work::ports_shown(&chat) {
        hosts.push(format!("localhost:{port}"));
        hosts.push(format!("127.0.0.1:{port}"));
    }
    Ok(ScreenSeat {
        computer,
        chat,
        root: ready.root,
        hosts,
    })
}

/// Every half minute: how much each computer uses, what it holds that isn't here yet, and whether anybody uses it.
pub(super) async fn look_after(control: &Arc<RemoteControl>) {
    if control.account_id().is_empty() {
        return;
    }
    let chats = match store::mine(control) {
        Ok(chats) => chats,
        Err(why) => {
            tracing::warn!(%why, "the chats' computers couldn't be looked after");
            return;
        }
    };
    let machines = Arc::clone(control.machines());
    for chat in chats {
        let conversation = chat.conversation.as_str();
        let owner = owner_of(control, conversation);
        let known = control.build.machines.chat(conversation);
        if !machines.is_on(&owner) {
            // It may have stopped by itself, or made room for another.
            if work::end_all(&known, "The computer stopped.") {
                known.close_door();
                tell(control, conversation);
            }
            continue;
        }
        let works = work::is_working(&known);
        machines.holds(&owner, works);
        let ran_out = record::sample(control, conversation, &known).await;
        if ran_out && machines.is_idle(&owner, Duration::ZERO) {
            let words = grow(control, conversation).await;
            lock(&known.now).trouble = words.trim().to_owned();
            continue;
        }
        let due = lock(&known.now).saved.is_none_or(|saved| {
            saved.elapsed()
                >= if works {
                    SAVES_EVERY_AT_WORK
                } else {
                    SAVES_EVERY
                }
        });
        if due {
            if let Err(why) = save_files(control, conversation).await {
                tracing::warn!(%why, "a chat's files couldn't be saved");
            }
        }
        let after = if works { IDLE_AT_WORK } else { IDLE };
        if machines.is_idle(&owner, after) {
            if let Err(why) = sleep(control, conversation).await {
                tracing::warn!(%why, "a chat's idle computer didn't go to sleep");
            }
        }
    }
    record::forget_old(control);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(argv: &[&str]) -> Vec<String> {
        argv.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn apple_programs_are_sent_to_this_macs_simulators() {
        for argv in [
            &["xcodebuild", "-list"][..],
            &["/usr/bin/xcrun", "simctl", "list"],
            &["bash", "-lc", "cd ios && xcodebuild test"],
        ] {
            assert!(apple_work(&words(argv)).is_some(), "{argv:?}");
        }
        for argv in [&["npm", "test"][..], &["grep", "-r", "xcodebuild", "."]] {
            assert!(apple_work(&words(argv)).is_none(), "{argv:?}");
        }
    }

    #[test]
    fn a_size_fits_with_room_for_everything_else() {
        assert!(fits(Size::Medium, 8 * 1024, 100 * 1024));
        assert!(!fits(Size::Large, 8 * 1024, 100 * 1024));
        assert!(!fits(Size::Medium, 64 * 1024, 1024));
    }
}
