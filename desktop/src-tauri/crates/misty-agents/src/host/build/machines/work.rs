//! What goes on in a chat's computer by itself: servers and long commands, the owner's terminals, and the apps that
//! can be looked at from here.
//!
//! What a command says is read here all the time and kept without the values of the project's variables. Agents and
//! windows read it from here only.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde_json::{json, Value};
use tokio::sync::Notify;

use super::super::{now, text, RemoteControl};
use super::variables::Hides;
use super::{life, lock, tell, Chat};
use crate::host::remote::remote_control::random_id;

const MOST_KEPT: usize = 1024 * 1024;
const MOST_READ: usize = 128 * 1024;
const MOST_RUNNING: usize = 24;
const MOST_LISTED: usize = 40;
const MOST_PREVIEWS: usize = 12;
/// How long an app may take before its preview says that something may be wrong. It is still waited for.
const SLOW_START: Duration = Duration::from_secs(3 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Running,
    Ended,
    Stopped,
}

impl State {
    const fn word(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Ended => "ended",
            Self::Stopped => "stopped",
        }
    }
}

struct Said {
    /// The newest part of the output, and how much came before it.
    kept: Vec<u8>,
    before: u64,
    state: State,
    code: Option<i32>,
    ended_at: Option<i64>,
    why: String,
}

impl Said {
    fn add(&mut self, part: &[u8]) {
        self.kept.extend_from_slice(part);
        if self.kept.len() > MOST_KEPT * 2 {
            let over = self.kept.len() - MOST_KEPT;
            self.kept.drain(..over);
            self.before += over as u64;
        }
    }

    fn end(&self) -> u64 {
        self.before + self.kept.len() as u64
    }

    fn from(&self, offset: u64) -> &[u8] {
        let start = offset.clamp(self.before, self.end());
        let at = usize::try_from(start - self.before).unwrap_or(0);
        &self.kept[at..(at + MOST_READ).min(self.kept.len())]
    }

    fn next(&self, offset: u64) -> u64 {
        offset.clamp(self.before, self.end()) + self.from(offset).len() as u64
    }
}

/// One command that runs without anybody waiting for it, or a terminal.
pub(super) struct Background {
    pub id: String,
    label: String,
    command: String,
    terminal: bool,
    started_at: i64,
    said: Mutex<Said>,
    news: Notify,
    stopping: AtomicBool,
}

impl Background {
    fn is_running(&self) -> bool {
        lock(&self.said).state == State::Running
    }

    fn end(&self, state: State, code: Option<i32>, why: &str) -> bool {
        {
            let mut said = lock(&self.said);
            if said.state != State::Running {
                return false;
            }
            said.state = state;
            said.code = code;
            said.ended_at = Some(now());
            why.clone_into(&mut said.why);
        }
        self.news.notify_waiters();
        true
    }

    /// The last thing it said, for a short reason.
    fn last_words(&self) -> String {
        let said = lock(&self.said);
        let from = said.kept.len().saturating_sub(2000);
        String::from_utf8_lossy(&said.kept[from..])
            .lines()
            .rev()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or_default()
            .chars()
            .take(300)
            .collect()
    }

    fn shown(&self, ports: &[u16]) -> Value {
        let said = lock(&self.said);
        json!({
            "id": self.id, "label": self.label, "command": self.command, "state": said.state.word(),
            "exit_code": said.code, "started_at": self.started_at, "ended_at": said.ended_at,
            "ports": ports,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shows {
    Starting,
    Ready,
    Stopped,
    Crashed,
}

impl Shows {
    const fn word(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Ready => "ready",
            Self::Stopped => "stopped",
            Self::Crashed => "crashed",
        }
    }

    const fn is_open(self) -> bool {
        matches!(self, Self::Starting | Self::Ready)
    }
}

/// An app of this chat's computer that can be opened on this one.
#[derive(Clone)]
pub(super) struct Preview {
    id: String,
    label: String,
    port: u16,
    local_port: u16,
    state: Shows,
    process: Option<String>,
    why: String,
}

impl Preview {
    fn shown(&self) -> Value {
        let url = if self.local_port == 0 {
            String::new()
        } else {
            format!("http://127.0.0.1:{}", self.local_port)
        };
        json!({
            "id": self.id, "label": self.label, "port": self.port, "local_port": self.local_port,
            "url": url, "state": self.state.word(), "process_id": self.process, "why": self.why,
        })
    }
}

pub(super) fn is_working(chat: &Chat) -> bool {
    let now = lock(&chat.now);
    now.recording.is_some() || now.runs.iter().any(|run| run.is_running())
}

pub(super) fn commands_running(chat: &Chat) -> Vec<String> {
    lock(&chat.now)
        .runs
        .iter()
        .filter(|run| run.is_running())
        .map(|run| run.label.clone())
        .collect()
}

pub(super) fn ready_port(chat: &Chat, preview: &str) -> Option<u16> {
    lock(&chat.now)
        .previews
        .iter()
        .find(|one| one.id == preview && one.state == Shows::Ready && one.local_port != 0)
        .map(|one| one.local_port)
}

pub(super) fn short_previews(chat: &Chat) -> Vec<Value> {
    lock(&chat.now)
        .previews
        .iter()
        .map(|one| json!({ "id": one.id, "label": one.label, "state": one.state.word() }))
        .collect()
}

pub(super) fn ports_shown(chat: &Chat) -> Vec<u16> {
    lock(&chat.now)
        .previews
        .iter()
        .filter(|one| one.state == Shows::Ready)
        .map(|one| one.port)
        .collect()
}

/// Marks everything as over once the computer is off. Answers whether something was going on.
pub(super) fn end_all(chat: &Chat, why: &str) -> bool {
    let mut now = lock(&chat.now);
    let mut changed = false;
    for run in &now.runs {
        changed |= run.end(State::Stopped, None, why);
    }
    for preview in &mut now.previews {
        if preview.state.is_open() {
            preview.state = Shows::Stopped;
            preview.local_port = 0;
            why.clone_into(&mut preview.why);
            changed = true;
        }
    }
    // An address that was allowed for this run of the computer is asked for again in the next.
    now.hosts.clear();
    now.recording = None;
    changed
}

fn run_of(chat: &Chat, id: &str, terminal: bool) -> Result<Arc<Background>, String> {
    lock(&chat.now)
        .runs
        .iter()
        .find(|run| run.id == id && run.terminal == terminal)
        .cloned()
        .ok_or_else(|| "This isn't there any more.".into())
}

/// When one of the agent's commands began.
pub(super) fn began_at(control: &RemoteControl, conversation: &str, process: &str) -> Option<i64> {
    run_of(&control.build.machines.chat(conversation), process, false)
        .ok()
        .map(|run| run.started_at)
}

fn short(words: &str) -> String {
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.chars().count() <= 60 {
        return words;
    }
    words.chars().take(59).chain(['…']).collect()
}

/// Starts something that goes on by itself.
pub(super) async fn begin(
    control: &Arc<RemoteControl>,
    conversation: &str,
    argv: &[String],
    cwd: Option<&str>,
    label: &str,
    terminal: Option<(u16, u16)>,
) -> Result<Arc<Background>, String> {
    let fine = argv
        .first()
        .is_some_and(|program| !program.trim().is_empty())
        && argv.iter().all(|part| !part.contains('\0'));
    if !fine {
        return Err("Give the command as a list of words, the program first.".into());
    }
    if let Some(why) = life::apple_work(argv) {
        return Err(why);
    }
    let chat = control.build.machines.chat(conversation);
    let running = lock(&chat.now)
        .runs
        .iter()
        .filter(|run| run.is_running())
        .count();
    if running >= MOST_RUNNING {
        return Err(format!(
            "{MOST_RUNNING} commands are running on this chat's computer already. Stop one first."
        ));
    }
    let ready = life::ready(control, conversation).await?;
    let (_, dir) = ready.find(cwd)?;
    let failed = |why: crate::host::bots::bot_machine::Trouble| life::for_chat(&why.message);
    let used = life::turn_on(control, conversation, &ready).await?;
    let roots = ready.roots();
    for root in &roots {
        used.push(root, &[]).await.map_err(failed)?;
    }
    let words = used.words(&roots).map_err(failed)?;
    let there = words
        .folder_there(&dir)
        .ok_or("The command would start outside this chat's folders.")?;
    let id = random_id("run_");
    let mut with = json!({
        "run": id,
        "argv": argv.iter().map(|word| words.to_there(word)).collect::<Vec<_>>(),
        "dir": there,
        "env": ready.env,
    });
    if let Some((cols, rows)) = terminal {
        with["terminal"] = json!({ "cols": cols, "rows": rows });
    }
    let command = argv.join(" ");
    let run = Arc::new(Background {
        id: id.clone(),
        label: if label.trim().is_empty() {
            short(&command)
        } else {
            short(label)
        },
        command: ready.hides().words(&command),
        terminal: terminal.is_some(),
        started_at: now(),
        said: Mutex::new(Said {
            kept: Vec::new(),
            before: 0,
            state: State::Running,
            code: None,
            ended_at: None,
            why: String::new(),
        }),
        news: Notify::new(),
        stopping: AtomicBool::new(false),
    });
    used.ask("spawn", with, Duration::from_secs(60))
        .await
        .map_err(failed)?;
    {
        let mut now = lock(&chat.now);
        while now.runs.len() >= MOST_LISTED {
            let Some(at) = now.runs.iter().position(|run| !run.is_running()) else {
                break;
            };
            now.runs.remove(at);
        }
        now.runs.push(Arc::clone(&run));
    }
    control.machines().holds(&ready.owner, true);
    tell(control, conversation);
    let (this, conversation, hides, following) = (
        Arc::clone(control),
        conversation.to_owned(),
        ready.hides(),
        Arc::clone(&run),
    );
    control.runtime.spawn(async move {
        follow(&this, &conversation, &following, hides).await;
        let chat = this.build.machines.chat(&conversation);
        let owner = life::owner_of(&this, &conversation);
        this.machines().holds(&owner, is_working(&chat));
        tell(&this, &conversation);
    });
    Ok(run)
}

/// Reads what a command says until it is over, and keeps it without the values of variables.
async fn follow(
    control: &Arc<RemoteControl>,
    conversation: &str,
    run: &Background,
    mut hides: Hides,
) {
    let owner = life::owner_of(control, conversation);
    let mut offset = 0;
    let mut missed = 0;
    while run.is_running() {
        let with = json!({ "run": run.id, "offset": offset, "wait_ms": 15_000 });
        let part = control
            .machines()
            .ask_quietly(&owner, "read", with, Duration::from_secs(40))
            .await;
        let part = match part {
            Ok(part) => part,
            Err(why) if why.code == "gone" || missed >= 5 => {
                run.end(State::Stopped, None, "The computer stopped.");
                return;
            }
            Err(_) => {
                missed += 1;
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            }
        };
        missed = 0;
        let bytes = STANDARD
            .decode(part["data"].as_str().unwrap_or_default())
            .unwrap_or_default();
        offset = part["next"].as_u64().unwrap_or(offset);
        let ended = part["ended"] == json!(true);
        let words = hides.push(&bytes, ended);
        if !words.is_empty() {
            lock(&run.said).add(&words);
            run.news.notify_waiters();
        }
        if ended {
            let code = part["code"]
                .as_i64()
                .and_then(|code| i32::try_from(code).ok());
            let state = if run.stopping.load(Ordering::SeqCst) {
                State::Stopped
            } else {
                State::Ended
            };
            run.end(state, code, part["why"].as_str().unwrap_or_default());
        }
    }
}

/// What it said from there on. With `wait` the answer waits a moment for something new.
async fn read(run: &Background, offset: u64, wait: Duration) -> (Vec<u8>, u64, State) {
    let until = tokio::time::Instant::now() + wait;
    loop {
        // Made before looking, so that news between the look and the wait isn't missed.
        let news = run.news.notified();
        tokio::pin!(news);
        news.as_mut().enable();
        {
            let said = lock(&run.said);
            let over = said.state != State::Running || tokio::time::Instant::now() >= until;
            if over || said.end() > offset {
                return (said.from(offset).to_vec(), said.next(offset), said.state);
            }
        }
        let _ = tokio::time::timeout_at(until, news).await;
    }
}

/// A part of an output as words. A letter that was cut in two waits for the next part.
fn as_words(mut bytes: Vec<u8>, next: u64, goes_on: bool) -> (String, u64) {
    let cut = match std::str::from_utf8(&bytes) {
        Err(error) if goes_on && error.error_len().is_none() && error.valid_up_to() > 0 => {
            bytes.len() - error.valid_up_to()
        }
        _ => 0,
    };
    bytes.truncate(bytes.len() - cut);
    (
        String::from_utf8_lossy(&bytes).into_owned(),
        next - cut as u64,
    )
}

pub(super) async fn output(
    control: &RemoteControl,
    conversation: &str,
    process: &str,
    offset: u64,
    wait: Duration,
) -> Result<Value, String> {
    let run = run_of(&control.build.machines.chat(conversation), process, false)?;
    let (bytes, next, state) = read(&run, offset, wait).await;
    let more = next < lock(&run.said).end();
    let (words, next) = as_words(bytes, next, state == State::Running || more);
    let (code, why) = {
        let said = lock(&run.said);
        (said.code, said.why.clone())
    };
    Ok(json!({
        "text": words, "next": next, "state": state.word(), "exit_code": code, "why": why,
    }))
}

/// Which ports something listens on, and which of the chat's commands does.
async fn ports(
    control: &RemoteControl,
    conversation: &str,
) -> Result<Vec<(u16, Option<String>)>, String> {
    let said = control
        .machines()
        .ask_quietly(
            &life::owner_of(control, conversation),
            "ports",
            json!({}),
            Duration::from_secs(20),
        )
        .await
        .map_err(|why| life::for_chat(&why.message))?;
    Ok(said["ports"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| {
            let port = u16::try_from(one["port"].as_u64()?).ok()?;
            Some((port, one["run"].as_str().map(str::to_owned)))
        })
        .collect())
}

pub(super) async fn processes(
    control: &RemoteControl,
    conversation: &str,
) -> Result<Value, String> {
    let chat = control.build.machines.chat(conversation);
    let ports = if life::is_on(control, conversation) {
        ports(control, conversation).await.unwrap_or_default()
    } else {
        Vec::new()
    };
    let runs: Vec<Arc<Background>> = lock(&chat.now)
        .runs
        .iter()
        .filter(|run| !run.terminal)
        .cloned()
        .collect();
    let shown: Vec<Value> = runs
        .iter()
        .rev()
        .map(|run| {
            let own: Vec<u16> = ports
                .iter()
                .filter(|(_, by)| by.as_deref() == Some(run.id.as_str()))
                .map(|(port, _)| *port)
                .collect();
            run.shown(&own)
        })
        .collect();
    Ok(json!({ "processes": shown }))
}

async fn stop_run(
    control: &RemoteControl,
    conversation: &str,
    run: &Background,
) -> Result<(), String> {
    if !run.is_running() {
        return Ok(());
    }
    run.stopping.store(true, Ordering::SeqCst);
    let said = control
        .machines()
        .ask_quietly(
            &life::owner_of(control, conversation),
            "kill",
            json!({ "run": run.id }),
            Duration::from_secs(20),
        )
        .await;
    match said {
        Ok(_) => {}
        // It is over already.
        Err(why) if why.code == "gone" => {}
        Err(why) => return Err(life::for_chat(&why.message)),
    }
    run.end(State::Stopped, None, "");
    Ok(())
}

pub(super) async fn stop(
    control: &RemoteControl,
    conversation: &str,
    process: &str,
) -> Result<(), String> {
    let chat = control.build.machines.chat(conversation);
    let run = run_of(&chat, process, false)?;
    stop_run(control, conversation, &run).await?;
    tell(control, conversation);
    Ok(())
}

/// Changes a preview and tells about it. Nothing happens when it is stopped already.
fn becomes(
    control: &RemoteControl,
    conversation: &str,
    preview: &str,
    state: Shows,
    with: impl FnOnce(&mut Preview),
) -> bool {
    let chat = control.build.machines.chat(conversation);
    {
        let mut now = lock(&chat.now);
        let Some(one) = now
            .previews
            .iter_mut()
            .find(|one| one.id == preview && one.state.is_open())
        else {
            return false;
        };
        one.state = state;
        if state != Shows::Ready {
            one.local_port = 0;
        }
        with(one);
    }
    tell(control, conversation);
    true
}

fn preview_of(chat: &Chat, id: &str) -> Option<Preview> {
    lock(&chat.now)
        .previews
        .iter()
        .find(|one| one.id == id)
        .cloned()
}

fn add_preview(chat: &Chat, preview: Preview) -> Result<(), String> {
    let mut now = lock(&chat.now);
    while now.previews.len() >= MOST_PREVIEWS {
        let Some(at) = now.previews.iter().position(|one| !one.state.is_open()) else {
            return Err(format!(
                "This chat has {MOST_PREVIEWS} previews open. Stop one first."
            ));
        };
        now.previews.remove(at);
    }
    now.previews.push(preview);
    Ok(())
}

/// The port this computer reaches the app at. It is on 127.0.0.1 only, and no two chats share one.
async fn forward(control: &RemoteControl, conversation: &str, port: u16) -> Result<u16, String> {
    let said = control
        .machines()
        .ask_quietly(
            &life::owner_of(control, conversation),
            "forward",
            json!({ "port": port }),
            Duration::from_secs(20),
        )
        .await
        .map_err(|why| life::for_chat(&why.message))?;
    said["local_port"]
        .as_u64()
        .and_then(|port| u16::try_from(port).ok())
        .filter(|port| *port != 0)
        .ok_or_else(|| "The app's port couldn't be opened here.".into())
}

/// Shows an app that listens already.
pub(super) async fn show_port(
    control: &Arc<RemoteControl>,
    conversation: &str,
    port: u16,
    label: &str,
) -> Result<Value, String> {
    let chat = control.build.machines.chat(conversation);
    let nothing = || format!("Nothing listens on port {port} of this chat's computer.");
    if !life::is_on(control, conversation) {
        return Err(nothing());
    }
    let (_, process) = ports(control, conversation)
        .await?
        .into_iter()
        .find(|(known, _)| *known == port)
        .ok_or_else(nothing)?;
    let known = lock(&chat.now)
        .previews
        .iter()
        .find(|one| one.port == port && one.state == Shows::Ready)
        .cloned();
    if let Some(known) = known {
        return Ok(known.shown());
    }
    let local_port = forward(control, conversation, port).await?;
    let named = process
        .as_deref()
        .and_then(|id| run_of(&chat, id, false).ok())
        .map(|run| run.label.clone());
    let preview = Preview {
        id: random_id("preview_"),
        label: match label.trim() {
            "" => named.unwrap_or_else(|| format!("Port {port}")),
            label => short(label),
        },
        port,
        local_port,
        state: Shows::Ready,
        // A terminal's program isn't stopped with its preview.
        process: process.filter(|id| run_of(&chat, id, false).is_ok()),
        why: String::new(),
    };
    let shown = preview.shown();
    let id = preview.id.clone();
    add_preview(&chat, preview)?;
    super::note_step(control, conversation, &format!("Preview of port {port}"));
    tell(control, conversation);
    watch(control, conversation, id);
    Ok(shown)
}

/// Runs an app and shows it once it listens on a port.
async fn show_app(
    control: &Arc<RemoteControl>,
    conversation: &str,
    argv: Option<Vec<String>>,
    label: &str,
) -> Result<Value, String> {
    let chat = control.build.machines.chat(conversation);
    let argv = match argv {
        Some(argv) => argv,
        None => {
            let ready = life::here(control, conversation)?;
            app_of(Path::new(&ready.checkout), &ready.folder)?
        }
    };
    let command = argv.join(" ");
    let known = {
        let now = lock(&chat.now);
        now.previews
            .iter()
            .filter(|one| one.state.is_open())
            .find(|one| {
                now.runs
                    .iter()
                    .any(|run| one.process.as_ref() == Some(&run.id) && run.command == command)
            })
            .cloned()
    };
    if let Some(known) = known {
        return Ok(known.shown());
    }
    let run = begin(control, conversation, &argv, None, label, None).await?;
    let preview = Preview {
        id: random_id("preview_"),
        label: run.label.clone(),
        port: 0,
        local_port: 0,
        state: Shows::Starting,
        process: Some(run.id.clone()),
        why: String::new(),
    };
    let shown = preview.shown();
    let id = preview.id.clone();
    if let Err(why) = add_preview(&chat, preview) {
        stop_run(control, conversation, &run).await?;
        return Err(why);
    }
    super::note_step(control, conversation, &format!("Started {}", run.label));
    tell(control, conversation);
    watch(control, conversation, id);
    Ok(shown)
}

/// Follows an app from its start to its end: it is ready once it listens, and crashed when it ends by itself.
fn watch(control: &Arc<RemoteControl>, conversation: &str, preview: String) {
    let (this, conversation) = (Arc::downgrade(control), conversation.to_owned());
    control.runtime.spawn(async move {
        let began = tokio::time::Instant::now();
        let mut slow = false;
        loop {
            let Some(control) = this.upgrade() else {
                return;
            };
            let chat = control.build.machines.chat(&conversation);
            let Some(now) = preview_of(&chat, &preview).filter(|now| now.state.is_open()) else {
                return;
            };
            let run = now
                .process
                .as_deref()
                .and_then(|id| run_of(&chat, id, false).ok());
            if let Some(run) = run.as_ref().filter(|run| !run.is_running()) {
                close_port(&control, &conversation, now.port).await;
                let (code, stopped, why) = {
                    let said = lock(&run.said);
                    (said.code, said.state == State::Stopped, said.why.clone())
                };
                let crashed = !stopped && (now.state == Shows::Starting || code != Some(0));
                let last = run.last_words();
                let (state, why) = if crashed && !last.is_empty() {
                    (Shows::Crashed, last)
                } else if crashed {
                    let code = code.map_or(String::new(), |code| format!(" ({code})"));
                    (Shows::Crashed, format!("It ended by itself{code}."))
                } else {
                    (Shows::Stopped, why)
                };
                becomes(&control, &conversation, &preview, state, |one| {
                    one.why = why
                });
                return;
            }
            if let Ok(open) = ports(&control, &conversation).await {
                let found = open.iter().find(|(port, by)| {
                    // The port a debugger waits on isn't the app.
                    let own = run.as_ref().is_some_and(|run| by.as_ref() == Some(&run.id));
                    *port == now.port || (now.port == 0 && own && *port != 9229)
                });
                match (now.state, found) {
                    (Shows::Starting, Some((port, _))) => {
                        match forward(&control, &conversation, *port).await {
                            Ok(local) => {
                                becomes(&control, &conversation, &preview, Shows::Ready, |one| {
                                    one.port = *port;
                                    one.local_port = local;
                                    one.why.clear();
                                });
                            }
                            Err(why) => tracing::warn!(%why, "an app's port couldn't be opened"),
                        }
                    }
                    (Shows::Ready, None) => {
                        close_port(&control, &conversation, now.port).await;
                        let (state, why) = if run.is_some() {
                            (Shows::Starting, "It stopped listening. Misty waits for it.")
                        } else {
                            (Shows::Stopped, "Nothing listens on this port any more.")
                        };
                        becomes(&control, &conversation, &preview, state, |one| {
                            why.clone_into(&mut one.why);
                        });
                    }
                    _ => {}
                }
            }
            if now.state == Shows::Starting && !slow && began.elapsed() > SLOW_START {
                slow = true;
                becomes(&control, &conversation, &preview, Shows::Starting, |one| {
                    "It hasn't opened a port yet. Its output may say why.".clone_into(&mut one.why);
                });
            }
            let pause = if now.state == Shows::Starting && !slow {
                Duration::from_secs(1)
            } else {
                Duration::from_secs(5)
            };
            drop((control, chat));
            tokio::time::sleep(pause).await;
        }
    });
}

async fn close_port(control: &RemoteControl, conversation: &str, port: u16) {
    if port == 0 {
        return;
    }
    let _ = control
        .machines()
        .ask_quietly(
            &life::owner_of(control, conversation),
            "unforward",
            json!({ "port": port }),
            Duration::from_secs(20),
        )
        .await;
}

async fn stop_preview(
    control: &RemoteControl,
    conversation: &str,
    preview: &str,
) -> Result<(), String> {
    let chat = control.build.machines.chat(conversation);
    let one = preview_of(&chat, preview).ok_or("This preview isn't there any more.")?;
    becomes(control, conversation, preview, Shows::Stopped, |one| {
        one.why.clear()
    });
    close_port(control, conversation, one.port).await;
    if let Some(run) = one.process.and_then(|id| run_of(&chat, &id, false).ok()) {
        stop_run(control, conversation, &run).await?;
    }
    tell(control, conversation);
    Ok(())
}

async fn previews(control: &RemoteControl, conversation: &str) -> Value {
    let chat = control.build.machines.chat(conversation);
    let shown: Vec<Value> = lock(&chat.now)
        .previews
        .iter()
        .rev()
        .map(Preview::shown)
        .collect();
    let found: Vec<u16> = if life::is_on(control, conversation) {
        ports(control, conversation)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|(port, _)| port)
            .collect()
    } else {
        Vec::new()
    };
    json!({ "previews": shown, "found_ports": found })
}

/// The command that starts a project's app: the project's own when it names one, otherwise the usual one.
#[allow(
    clippy::disallowed_methods,
    reason = "looks at a few well-known files at the top of the chat's own folder"
)]
fn app_of(checkout: &Path, folder: &str) -> Result<Vec<String>, String> {
    let named = |place: &str| {
        misty_core::project::repo_scripts::read_config(place)
            .ok()
            .flatten()
            .and_then(|config| config.scripts_by_os.dev)
            .and_then(|dev| dev.linux.or(dev.default))
            .map(|dev| dev.trim().to_owned())
            .filter(|dev| !dev.is_empty())
    };
    let words = |argv: &[&str]| {
        argv.iter()
            .map(|word| (*word).to_owned())
            .collect::<Vec<_>>()
    };
    if let Some(dev) = named(&checkout.to_string_lossy()).or_else(|| named(folder)) {
        return Ok(words(&["/bin/bash", "-c", &dev]));
    }
    let has = |name: &str| checkout.join(name).is_file();
    if let Ok(package) = std::fs::read_to_string(checkout.join("package.json")) {
        let package: Value = serde_json::from_str(&package).unwrap_or_default();
        let script = ["dev", "start", "serve"]
            .into_iter()
            .find(|name| package["scripts"][name].is_string());
        if let Some(script) = script {
            let program = if has("pnpm-lock.yaml") {
                "pnpm"
            } else if has("yarn.lock") {
                "yarn"
            } else if has("bun.lock") || has("bun.lockb") {
                "bun"
            } else {
                "npm"
            };
            return Ok(words(&[program, "run", script]));
        }
    }
    if has("manage.py") {
        return Ok(words(&["python3", "manage.py", "runserver"]));
    }
    if has("bin/rails") {
        return Ok(words(&["bin/rails", "server"]));
    }
    if has("index.html") {
        return Ok(words(&["python3", "-m", "http.server", "8000"]));
    }
    Err("Misty didn't find how this project's app starts. Give its command, or start it and choose its port.".into())
}

fn terminal_size(asked: &Value) -> (u16, u16) {
    let side = |name: &str, usual: u16| {
        asked[name]
            .as_u64()
            .and_then(|size| u16::try_from(size).ok())
            .map_or(usual, |size| size.clamp(2, 1000))
    };
    (side("cols", 80), side("rows", 24))
}

/// The asks of a window about what runs in a chat's computer.
pub(super) async fn handle(
    control: &Arc<RemoteControl>,
    ask: &str,
    conversation: &str,
    asked: &Value,
) -> Result<Value, String> {
    life::here(control, conversation)?;
    let chat = control.build.machines.chat(conversation);
    let owner = life::owner_of(control, conversation);
    match ask {
        "processes" => processes(control, conversation).await,
        "process_output" => {
            let offset = asked["offset"].as_u64().unwrap_or(0);
            output(
                control,
                conversation,
                text(asked, "process_id")?,
                offset,
                Duration::ZERO,
            )
            .await
        }
        "stop_process" => {
            stop(control, conversation, text(asked, "process_id")?).await?;
            processes(control, conversation).await
        }
        "previews" => Ok(previews(control, conversation).await),
        "start_preview" => {
            let label = asked["label"].as_str().unwrap_or_default();
            if let Some(port) = asked["port"].as_u64() {
                let port = u16::try_from(port).map_err(|_| "This isn't a port.")?;
                return show_port(control, conversation, port, label).await;
            }
            let argv = asked["argv"]
                .as_array()
                .filter(|argv| !argv.is_empty())
                .map(|argv| {
                    argv.iter()
                        .filter_map(|word| word.as_str().map(str::to_owned))
                        .collect()
                });
            show_app(control, conversation, argv, label).await
        }
        "stop_preview" => {
            stop_preview(control, conversation, text(asked, "preview_id")?).await?;
            Ok(previews(control, conversation).await)
        }
        "terminal_open" => {
            let shell = ["/bin/bash".to_owned()];
            let size = terminal_size(asked);
            let run = begin(control, conversation, &shell, None, "Terminal", Some(size)).await?;
            Ok(json!({ "terminal_id": run.id }))
        }
        "terminal_write" => {
            let run = run_of(&chat, text(asked, "terminal_id")?, true)?;
            // Not `text`: a space or a line break alone is something typed too.
            let typed = asked["data"].as_str().ok_or("Missing data.")?;
            control.machines().touch(&owner);
            let with = json!({ "run": run.id, "data": STANDARD.encode(typed) });
            control
                .machines()
                .ask_quietly(&owner, "write", with, Duration::from_secs(20))
                .await
                .map_err(|why| life::for_chat(&why.message))?;
            Ok(json!({ "ok": true }))
        }
        "terminal_read" => {
            let run = run_of(&chat, text(asked, "terminal_id")?, true)?;
            let offset = asked["offset"].as_u64().unwrap_or(0);
            let (bytes, next, state) = read(&run, offset, Duration::from_secs(8)).await;
            let ended = state != State::Running && next >= lock(&run.said).end();
            Ok(json!({ "data": STANDARD.encode(bytes), "next": next, "ended": ended }))
        }
        "terminal_resize" => {
            let run = run_of(&chat, text(asked, "terminal_id")?, true)?;
            let (cols, rows) = terminal_size(asked);
            let with = json!({ "run": run.id, "cols": cols, "rows": rows });
            control
                .machines()
                .ask_quietly(&owner, "resize", with, Duration::from_secs(20))
                .await
                .map_err(|why| life::for_chat(&why.message))?;
            Ok(json!({ "ok": true }))
        }
        "terminal_close" => {
            let id = text(asked, "terminal_id")?;
            if let Ok(run) = run_of(&chat, id, true) {
                stop_run(control, conversation, &run).await?;
                lock(&chat.now).runs.retain(|known| known.id != id);
            }
            Ok(json!({ "ok": true }))
        }
        _ => Err("This version of Misty doesn't know that.".into()),
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods, reason = "writes into a temporary folder")]
mod tests {
    use super::*;

    #[test]
    fn a_letter_that_was_cut_waits_for_its_other_half() {
        let whole = "héé".as_bytes();
        let (words, next) = as_words(whole[..4].to_vec(), 4, true);
        assert_eq!((words.as_str(), next), ("hé", 3));
        let (words, next) = as_words(whole[3..].to_vec(), 5, false);
        assert_eq!((words.as_str(), next), ("é", 5));
    }

    #[test]
    fn the_apps_own_command_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let place = dir.path().to_string_lossy().into_owned();
        assert!(app_of(dir.path(), &place).is_err());
        std::fs::write(
            dir.path().join("package.json"),
            r#"{"scripts":{"start":"x"}}"#,
        )
        .unwrap();
        std::fs::write(dir.path().join("yarn.lock"), "").unwrap();
        assert_eq!(
            app_of(dir.path(), &place).unwrap(),
            ["yarn", "run", "start"]
        );
        std::fs::write(
            dir.path().join("misty.json"),
            r#"{"scripts":{"dev":"make serve"}}"#,
        )
        .unwrap();
        assert_eq!(
            app_of(dir.path(), &place).unwrap(),
            ["/bin/bash", "-c", "make serve"]
        );
    }
}
