//! A computer of its own for a Bot or a Build chat: a small, separate Linux computer on the owner's machine, for those
//! whose owner turned it on.
//!
//! `misty-vm` runs these computers, and this module decides everything about them: when one starts and stops, how many
//! there are, which hosts its door leads to and which files go in and out. A Bot's computer has no network and sees
//! none of the owner's files. When it can't start, nothing runs on the owner's computer instead: the job waits.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use misty_core::clock::now_ms_u64 as now_ms;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, oneshot};

/// The Microsandbox version everything here was made for. Bots' disks are copied before another one opens them.
const ENGINE: &str = "0.8.7";
const IMAGE: &str = include_str!("../../../../../vm/image/image.json");
/// What Build chats start from: the Bots' system with languages, build tools and Docker.
const CODING_IMAGE: &str = include_str!("../../../../../vm/image/coding/image.json");
/// A running computer keeps its memory until it stops, so there are never more Bots' than this at once.
const MOST_RUNNING: usize = 2;
/// With the chats' computers together, however much memory there is.
const MOST_TOGETHER: usize = 8;
/// What all of them may take without asking how much is free. Two Bots always could.
const ALWAYS_FITS_MIB: u32 = 4096;
/// What stays free for the owner's own apps when more than that runs.
const KEEPS_FREE_MIB: u32 = 2048;
const IDLE: Duration = Duration::from_secs(15 * 60);
/// A window behind others shows its pictures less often than once a second.
const HANDS_BACK: Duration = Duration::from_secs(2 * 60);
/// A computer nobody used for this long makes room for another Bot's.
const MAKES_ROOM: Duration = Duration::from_secs(30);
const WAIT_FOR_ROOM: Duration = Duration::from_secs(10 * 60);
const CPUS: u8 = 2;
const MEMORY_MIB: u32 = 2048;
const DISK_MIB: u32 = 3584;
/// Sockets are kept below the engine's folder, and a system allows only about a hundred letters for a socket's path.
const LONGEST_ENGINE_PATH: usize = 51;
/// How long a job's files stay in the computer, the same as its folder here.
const KEEPS_JOBS: Duration = Duration::from_secs(14 * 24 * 60 * 60);
const WORK: &str = "/home/bot/work";
const MOST_COPY_TIME: Duration = Duration::from_secs(6 * 60);

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(unix)]
use misty_core::files::sandbox::{BotDoor, RefusedRequest};

/// Where no Bot's computer can run there is no door either.
#[cfg(not(unix))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RefusedRequest {
    pub host: String,
    pub port: u16,
    pub rule: String,
    pub reason: String,
    pub at_ms: u64,
}

#[cfg(not(unix))]
struct BotDoor;

#[cfg(not(unix))]
impl BotDoor {
    fn open(_: &Path) -> Result<Self, String> {
        Err("This system has no private sockets.".into())
    }
    fn allow(&self, _: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn refused_requests(&self) -> Vec<RefusedRequest> {
        Vec::new()
    }
    fn clear_refused_requests(&self) {}
}

/// Why something in a Bot's computer didn't happen. The codes are the helper's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Trouble {
    pub code: String,
    pub message: String,
}

impl Trouble {
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
        }
    }

    fn failed(message: impl std::fmt::Display) -> Self {
        Self::new("failed", message.to_string())
    }

    /// What was asked for went off, and nobody knows whether it was done.
    pub(crate) fn may_have_happened(&self) -> bool {
        matches!(self.code.as_str(), "unsure" | "no_answer" | "gone")
    }

    fn gone() -> Self {
        Self::new("gone", "This Bot's computer stopped.")
    }

    fn stopped() -> Self {
        Self::new("stopped", "This was stopped.")
    }
}

impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

#[derive(Debug, Deserialize)]
struct ImageFile {
    url: String,
    sha256: String,
    bytes: u64,
}

/// Which of the two systems a computer starts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum System {
    Bot,
    Coding,
}

impl System {
    const fn marker(self) -> &'static str {
        match self {
            Self::Bot => "image",
            Self::Coding => "image-coding",
        }
    }

    const fn archive(self) -> &'static str {
        match self {
            Self::Bot => "misty-bot",
            Self::Coding => "misty-coding",
        }
    }

    const fn missing(self) -> &'static str {
        match self {
            Self::Bot => {
                "The system for a Bot's computer isn't available for this version of Misty yet."
            }
            Self::Coding => {
                "The system for a chat's computer isn't available for this version of Misty yet."
            }
        }
    }
}

#[derive(Debug, Deserialize)]
struct Image {
    version: String,
    reference: String,
    files: HashMap<String, ImageFile>,
}

fn processor() -> &'static str {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        other => other,
    }
}

impl Image {
    #[cfg(test)]
    fn ours() -> Result<Self, Trouble> {
        Self::of(System::Bot)
    }

    fn of(system: System) -> Result<Self, Trouble> {
        serde_json::from_str(match system {
            System::Bot => IMAGE,
            System::Coding => CODING_IMAGE,
        })
        .map_err(Trouble::failed)
    }

    /// The file for this computer's processor, once there is one to download.
    fn published(&self) -> Option<&ImageFile> {
        self.file().filter(|file| file.url.starts_with("https://"))
    }

    /// The file for this computer's processor, once there is one.
    fn file(&self) -> Option<&ImageFile> {
        self.files
            .get(processor())
            .filter(|file| file.sha256.len() == 64)
    }
}

/// The helper and what it needs, as they came with Misty.
struct Programs {
    vm: PathBuf,
    msb: PathBuf,
    krunfw: PathBuf,
}

const KRUNFW: &str = if cfg!(target_os = "macos") {
    "libkrunfw.5.dylib"
} else {
    "libkrunfw.so.5"
};

impl Programs {
    fn find() -> Option<Self> {
        let own = std::env::current_exe().ok()?;
        let beside = own.parent()?;
        let first = |name: &str, places: &[PathBuf]| {
            places
                .iter()
                .map(|place| place.join(name))
                .find(|path| path.is_file())
        };
        let programs = [beside.to_path_buf()];
        let libraries = [
            beside.to_path_buf(),
            beside.join("../Frameworks"),
            beside.join("../lib/Misty"),
            beside.join("../lib/misty"),
        ];
        Some(Self {
            vm: first("misty-vm", &programs)?,
            msb: first("msb", &programs)?,
            krunfw: first(KRUNFW, &libraries)?,
        })
    }
}

/// Why this computer can never run one, in words for the owner. What only has to be downloaded isn't a reason.
pub(crate) fn cannot_run_here() -> Option<String> {
    if cfg!(windows) {
        return Some("Bots can't have their own computer on Windows yet.".into());
    }
    if cfg!(all(target_os = "macos", not(target_arch = "aarch64"))) {
        return Some("Bots can have their own computer only on Macs with Apple silicon.".into());
    }
    if cfg!(target_os = "linux") && !Path::new("/dev/kvm").exists() {
        return Some(
            "Virtual machines (KVM) are turned off or missing on this computer. Turn on virtualization in its BIOS settings."
                .into(),
        );
    }
    if Programs::find().is_none() {
        return Some("This copy of Misty came without the part that runs a Bot's computer.".into());
    }
    None
}

type Waiting = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, Trouble>>>>>;

/// The running helper. Its computers stop when it does, and it does when Misty's end of its input closes.
struct Helper {
    /// One writer sends whole lines, also when whoever asked gives up halfway.
    says: mpsc::UnboundedSender<String>,
    waiting: Waiting,
    next: AtomicU64,
    dead: Arc<AtomicBool>,
    _child: Child,
}

/// Forgets a question nobody waits for any more.
struct Asked<'a> {
    waiting: &'a Waiting,
    id: u64,
}

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        lock(self.waiting).remove(&self.id);
    }
}

fn answer_of(line: &str) -> Option<(u64, Result<Value, Trouble>)> {
    let mut said: Value = serde_json::from_str(line).ok()?;
    let id = said["id"].as_u64()?;
    let error = &said["error"];
    if error.is_object() {
        let words = |name: &str| error[name].as_str().unwrap_or("failed").to_owned();
        return Some((id, Err(Trouble::new(&words("code"), words("message")))));
    }
    Some((id, Ok(said["ok"].take())))
}

impl Helper {
    fn start(programs: &Programs, engine: &Path) -> Result<Self, Trouble> {
        let mut command = Command::new(&programs.vm);
        command
            .arg("--msb")
            .arg(&programs.msb)
            .arg("--krunfw")
            .arg(&programs.krunfw)
            // It learns nothing else about the owner's account.
            .env_clear()
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
            .env("MSB_HOME", engine)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for name in ["HOME", "TMPDIR", "XDG_RUNTIME_DIR", "USER", "LOGNAME"] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        let mut child = command
            .spawn()
            .map_err(|error| Trouble::new("cannot_start", error.to_string()))?;
        let (Some(mut input), Some(output), Some(errors)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(Trouble::failed("The helper has no input or output."));
        };
        let waiting = Waiting::default();
        let dead = Arc::new(AtomicBool::new(false));
        tokio::spawn({
            let (waiting, dead) = (Arc::clone(&waiting), Arc::clone(&dead));
            async move {
                let mut lines = BufReader::new(output).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let Some((id, answer)) = answer_of(&line) else {
                        continue;
                    };
                    if let Some(waits) = lock(&waiting).remove(&id) {
                        let _ = waits.send(answer);
                    }
                }
                dead.store(true, Ordering::SeqCst);
                // Everyone who still waits hears that nothing will come.
                lock(&waiting).clear();
            }
        });
        let (says, mut said) = mpsc::unbounded_channel::<String>();
        tokio::spawn(async move {
            while let Some(line) = said.recv().await {
                if input.write_all(line.as_bytes()).await.is_err() || input.flush().await.is_err() {
                    break;
                }
            }
        });
        tokio::spawn(async move {
            let mut lines = BufReader::new(errors).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                tracing::warn!(%line, "misty-vm");
            }
        });
        Ok(Self {
            says,
            waiting,
            next: AtomicU64::new(1),
            dead,
            _child: child,
        })
    }

    fn is_dead(&self) -> bool {
        self.dead.load(Ordering::SeqCst)
    }

    async fn ask(&self, op: &str, mut with: Value, wait: Duration) -> Result<Value, Trouble> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        with["id"] = json!(id);
        with["op"] = json!(op);
        let (answers, answer) = oneshot::channel();
        lock(&self.waiting).insert(id, answers);
        let _asked = Asked {
            waiting: &self.waiting,
            id,
        };
        let line = format!("{with}\n");
        if self.is_dead() || self.says.send(line).is_err() {
            return Err(Trouble::gone());
        }
        match tokio::time::timeout(wait, answer).await {
            Ok(Ok(said)) => said,
            Ok(Err(_)) => Err(Trouble::gone()),
            Err(_) => Err(Trouble::new(
                "no_answer",
                "This Bot's computer took too long to answer.",
            )),
        }
    }
}

/// Which Bot a computer belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct BotKey {
    pub account: String,
    pub bot_id: String,
}

fn short_hash(parts: &[&str]) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    hex::encode(&hash.finalize()[..8])
}

impl BotKey {
    fn short(&self) -> String {
        short_hash(&[&self.account, &self.bot_id])
    }

    fn machine(&self) -> String {
        format!("bot-{}", self.short())
    }
}

/// Whose computer it is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Owner {
    Bot(BotKey),
    /// A Build chat.
    Chat {
        account: String,
        conversation: String,
    },
    /// The one that runs a project's setup, so that its disk can be saved for the project's chats.
    Setup {
        account: String,
        folder: String,
    },
}

impl From<&BotKey> for Owner {
    fn from(bot: &BotKey) -> Self {
        Self::Bot(bot.clone())
    }
}

impl From<&Owner> for Owner {
    fn from(owner: &Owner) -> Self {
        owner.clone()
    }
}

impl Owner {
    /// The name of its machine, and of its disk.
    pub(crate) fn machine(&self) -> String {
        match self {
            Self::Bot(bot) => bot.machine(),
            Self::Chat {
                account,
                conversation,
            } => format!("chat-{}", short_hash(&["chat", account, conversation])),
            Self::Setup { account, folder } => {
                format!("setup-{}", short_hash(&["setup", account, folder]))
            }
        }
    }

    /// The name of its folder here. A Bot's has been without a word in front from the start.
    fn folder(&self) -> String {
        match self {
            Self::Bot(bot) => bot.short(),
            _ => self.machine(),
        }
    }

    fn is_bot(&self) -> bool {
        matches!(self, Self::Bot(_))
    }

    fn system(&self) -> System {
        if self.is_bot() {
            System::Bot
        } else {
            System::Coding
        }
    }

    /// The file that says whose folder it is, and what it says.
    fn about(&self) -> (&'static str, Value) {
        match self {
            Self::Bot(bot) => (
                "bot.json",
                json!({ "account": bot.account, "bot_id": bot.bot_id }),
            ),
            Self::Chat {
                account,
                conversation,
            } => (
                "chat.json",
                json!({ "account": account, "conversation": conversation }),
            ),
            Self::Setup { account, folder } => (
                "setup.json",
                json!({ "account": account, "folder": folder }),
            ),
        }
    }
}

/// How big a computer is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Room {
    pub cpus: u8,
    pub memory_mib: u32,
    pub disk_mib: u32,
}

/// What every Bot's computer has.
const BOTS_ROOM: Room = Room {
    cpus: CPUS,
    memory_mib: MEMORY_MIB,
    disk_mib: DISK_MIB,
};

/// How a chat's computer is made and started.
#[derive(Debug, Clone)]
pub(crate) struct Plan {
    pub room: Room,
    /// The saved disk a new one starts from.
    pub from: Option<String>,
    /// How big that disk is.
    pub from_disk_mib: u32,
    /// Folders here, as they are after every link, and the name each has in the computer. A project has the same name
    /// in every chat, or what its setup made wouldn't be found again.
    pub names: HashMap<PathBuf, String>,
}

/// The name of a project's folder in a chat's computer.
pub(crate) fn name_there(folder: &Path) -> String {
    short_hash(&["project", &folder.to_string_lossy()])
}

struct Live {
    machine: String,
    room: Room,
    names: Mutex<HashMap<PathBuf, String>>,
    /// Whether something the chat started goes on in it. Then it isn't turned off to make room for another.
    holds: AtomicBool,
    folder: PathBuf,
    door: BotDoor,
    /// The hosts each open use needs. The door leads to all of them together.
    hosts: Mutex<HashMap<u64, Vec<String>>>,
    next: AtomicU64,
    busy: AtomicUsize,
    used: Mutex<Instant>,
    /// Whether the owner has the mouse and keyboard.
    taken: AtomicBool,
    /// When the owner last saw the screen.
    watched: Mutex<Instant>,
    /// Whether it turned out not to be running any more. The next use starts it again.
    over: AtomicBool,
}

impl Live {
    /// A window that was closed never hands back, so taking over ends by itself once nobody is watching.
    fn is_taken(&self) -> bool {
        self.taken.load(Ordering::SeqCst) && lock(&self.watched).elapsed() < HANDS_BACK
    }

    fn touch(&self) {
        *lock(&self.used) = Instant::now();
    }

    fn is_idle_for(&self, time: Duration) -> bool {
        self.busy.load(Ordering::SeqCst) == 0 && lock(&self.used).elapsed() >= time
    }

    /// Ends what one use could reach.
    fn no_longer(&self, number: u64) {
        let mut hosts = lock(&self.hosts);
        hosts.remove(&number);
        if let Err(error) = self.set_hosts(&hosts) {
            tracing::warn!(%error, "a Bot's door couldn't be narrowed, so it is closed");
            let _ = self.door.allow(&[]);
        }
    }

    /// Lets one use reach these hosts. When they can't be used, it reaches none.
    fn leads_to(&self, number: u64, to: &[String]) -> Result<(), Trouble> {
        let went = {
            let mut hosts = lock(&self.hosts);
            hosts.insert(number, to.to_vec());
            self.set_hosts(&hosts)
        };
        went.map_err(|why| {
            self.no_longer(number);
            Trouble::failed(why)
        })
    }

    fn set_hosts(&self, hosts: &HashMap<u64, Vec<String>>) -> Result<(), String> {
        let mut all: Vec<String> = hosts.values().flatten().cloned().collect();
        all.sort();
        all.dedup();
        self.door.allow(&all)
    }
}

/// Keeps the way to the internet open for a job between two of its steps, so a page can go on loading. It doesn't keep
/// the computer on.
pub(crate) struct KeptDoor {
    live: std::sync::Weak<Live>,
    number: u64,
}

impl Drop for KeptDoor {
    fn drop(&mut self) {
        if let Some(live) = self.live.upgrade() {
            live.no_longer(self.number);
        }
    }
}

/// A Bot's computer while something uses it. It doesn't stop for being idle meanwhile.
pub(crate) struct InUse {
    live: Arc<Live>,
    helper: Arc<Helper>,
    number: u64,
}

impl Drop for InUse {
    fn drop(&mut self) {
        self.live.no_longer(self.number);
        self.live.touch();
        self.live.busy.fetch_sub(1, Ordering::SeqCst);
    }
}

impl InUse {
    fn new(live: Arc<Live>, helper: Arc<Helper>, always: &[String]) -> Result<Self, Trouble> {
        live.busy.fetch_add(1, Ordering::SeqCst);
        live.touch();
        let number = live.next.fetch_add(1, Ordering::Relaxed);
        let used = Self {
            live,
            helper,
            number,
        };
        used.reach(always)?;
        Ok(used)
    }

    /// The hosts it may reach as long as this use lasts.
    pub(crate) fn reach(&self, hosts: &[String]) -> Result<(), Trouble> {
        self.live.leads_to(self.number, hosts)
    }

    pub(crate) async fn ask(
        &self,
        op: &str,
        mut with: Value,
        wait: Duration,
    ) -> Result<Value, Trouble> {
        with["machine"] = json!(self.live.machine);
        let said = self.helper.ask(op, with, wait).await;
        if said.as_ref().is_err_and(|why| why.code == "gone") {
            self.live.over.store(true, Ordering::SeqCst);
        }
        said
    }

    /// Lets a job reach these hosts between its steps too, for as long as `kept` is there.
    pub(crate) fn keep_door(
        &self,
        kept: &mut Option<KeptDoor>,
        hosts: &[String],
    ) -> Result<(), Trouble> {
        if kept
            .as_ref()
            .is_some_and(|kept| std::ptr::eq(kept.live.as_ptr(), Arc::as_ptr(&self.live)))
        {
            return Ok(());
        }
        // The one from a computer that was turned off is dropped here, before any lock is held.
        drop(kept.take());
        let number = self.live.next.fetch_add(1, Ordering::Relaxed);
        self.live.leads_to(number, hosts)?;
        *kept = Some(KeptDoor {
            live: Arc::downgrade(&self.live),
            number,
        });
        Ok(())
    }

    /// One look at the screen, or one action on it.
    pub(crate) async fn screen(&self, act: Value) -> Result<Value, Trouble> {
        if self.live.is_taken() {
            return Err(Trouble::new(
                "taken",
                "The owner is using this computer's screen right now.",
            ));
        }
        // Typing takes its time.
        let letters = act["text"].as_str().map_or(0, |text| text.chars().count());
        let wait = Duration::from_secs(90) + Duration::from_millis(40 * letters as u64);
        self.ask("screen", json!({ "act": act }), wait).await
    }

    /// Where a folder of the job is in the computer, and what is remembered about it.
    fn place(&self, root: &Path) -> Result<Place, Trouble> {
        let here = std::fs::canonicalize(root).map_err(Trouble::failed)?;
        let words = here.to_string_lossy().into_owned();
        let known = lock(&self.live.names).get(&here).cloned();
        let name = known.unwrap_or_else(|| short_hash(&[&words]));
        Ok(Place {
            there: format!("{WORK}/{name}"),
            notes: self
                .live
                .folder
                .join("sync")
                .join(format!("{name}.json"))
                .to_string_lossy()
                .into_owned(),
            here: words,
            given: root.to_string_lossy().into_owned(),
        })
    }

    async fn copy(&self, op: &str, place: &Place, always: &[String]) -> Result<Value, Trouble> {
        let with = json!({
            "root": place.here, "to": place.there, "notes": place.notes, "always": always,
        });
        self.ask(op, with, MOST_COPY_TIME).await
    }

    /// Puts the job's files into the computer.
    pub(crate) async fn push(&self, root: &Path, always: &[String]) -> Result<(), Trouble> {
        let place = self.place(root)?;
        self.copy("push", &place, always).await.map(drop)
    }

    /// Brings back what changed there. The answer names what was left behind.
    pub(crate) async fn pull(&self, root: &Path, always: &[String]) -> Result<Value, Trouble> {
        let place = self.place(root)?;
        self.copy("pull", &place, always).await
    }

    /// The way words of the agent's are said in the computer, and back.
    pub(crate) fn words(&self, roots: &[PathBuf]) -> Result<Words, Trouble> {
        roots
            .iter()
            .map(|root| self.place(root))
            .collect::<Result<_, _>>()
            .map(Words)
    }

    /// The hosts it asked for and wasn't let through to since `at`, newest first, without the ones no Bot may reach.
    pub(crate) fn turned_away_since(&self, at: u64) -> Vec<RefusedRequest> {
        let mut found: Vec<RefusedRequest> = Vec::new();
        for refused in self.live.door.refused_requests() {
            let known = found
                .iter()
                .any(|known| known.host == refused.host && known.port == refused.port);
            if refused.at_ms >= at && refused.rule == "host_not_allowed" && !known {
                found.push(refused);
            }
        }
        found
    }

    /// A path of the job as a program in the computer knows it.
    pub(crate) fn path_there(&self, root: &Path) -> Result<String, Trouble> {
        Ok(self.place(root)?.there)
    }
}

struct Place {
    here: String,
    /// The same folder as the job spells it.
    given: String,
    there: String,
    notes: String,
}

impl Place {
    fn to_there(&self, words: &str) -> String {
        let words = moved(words, &self.here, &self.there);
        moved(&words, &self.given, &self.there)
    }

    fn to_here(&self, words: &str) -> String {
        words.replace(&self.there, &self.given)
    }
}

/// Several folders of one chat, each known by one path here and by another there.
pub(crate) struct Words(Vec<Place>);

impl Words {
    pub(crate) fn to_there(&self, words: &str) -> String {
        self.0
            .iter()
            .fold(words.to_owned(), |words, place| place.to_there(&words))
    }

    pub(crate) fn to_here(&self, words: &str) -> String {
        self.0
            .iter()
            .fold(words.to_owned(), |words, place| place.to_here(&words))
    }

    /// A folder of the chat as the computer knows it, when it is inside one of its projects.
    pub(crate) fn folder_there(&self, folder: &Path) -> Option<String> {
        let real = std::fs::canonicalize(folder).ok()?;
        self.0.iter().find_map(|place| {
            let inside = real.strip_prefix(&place.here).ok()?;
            Some(if inside.as_os_str().is_empty() {
                place.there.clone()
            } else {
                format!("{}/{}", place.there, inside.to_string_lossy())
            })
        })
    }
}

/// A command in a job's folder.
pub(crate) struct JobCommand<'a> {
    pub root: &'a Path,
    /// The folder in it that the command starts in.
    pub dir: Option<&'a Path>,
    pub argv: &'a [String],
    pub hosts: &'a [String],
    pub timeout: Duration,
    /// Files of the project that one of its own rules says to ignore.
    pub always: &'a [String],
}

pub(crate) struct Ran {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
    /// Whether the computer ended something in it for lack of memory. Only a chat's says so.
    pub out_of_memory: bool,
    pub too_long: bool,
}

/// What a command that took too long ends with, the same as `timeout` in a shell.
const TOO_LONG: i32 = 124;

#[derive(Default)]
struct Getting {
    now: AtomicBool,
    got: AtomicU64,
    whole: AtomicU64,
}

/// The place of one that waits for room. It is given up with whatever waited.
struct Ticket {
    machines: Arc<Machines>,
    number: u64,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        lock(&self.machines.line).retain(|(number, _, _)| *number != self.number);
    }
}

/// What stands in front of the hash of a system that was loaded from a file.
const FROM_A_FILE: &str = "file:";

fn in_gb(mib: u32) -> String {
    let tenths = (u64::from(mib) * 10 + 512) / 1024;
    if tenths.is_multiple_of(10) {
        (tenths / 10).to_string()
    } else {
        format!("{}.{}", tenths / 10, tenths % 10)
    }
}

/// How much memory programs could still get, with what the system would give back for them.
fn free_memory_mib() -> u32 {
    if cfg!(target_os = "linux") {
        let words = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        return words
            .lines()
            .find_map(|line| line.strip_prefix("MemAvailable:"))
            .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
            .map_or(0, |kib| u32::try_from(kib / 1024).unwrap_or(u32::MAX));
    }
    let said = std::process::Command::new("/usr/bin/vm_stat")
        .stdin(Stdio::null())
        .output();
    said.map_or(0, |said| {
        free_of_vm_stat(&String::from_utf8_lossy(&said.stdout))
    })
}

fn free_of_vm_stat(words: &str) -> u32 {
    let page: u64 = words
        .split("page size of ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next()?.parse().ok())
        .unwrap_or(16_384);
    let pages = |name: &str| -> u64 {
        words
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))
            .and_then(|rest| rest.trim().trim_end_matches('.').parse().ok())
            .unwrap_or(0)
    };
    let free = pages("Pages free")
        + pages("Pages inactive")
        + pages("Pages purgeable")
        + pages("Pages speculative");
    u32::try_from(free * page / (1024 * 1024)).unwrap_or(u32::MAX)
}

/// Every Bot's and every chat's own computer on this machine.
pub(crate) struct Machines {
    folder: PathBuf,
    runtime: tokio::runtime::Handle,
    live: Mutex<HashMap<Owner, Arc<Live>>>,
    /// What chats' computers are made with. Bots' are all the same.
    plans: Mutex<HashMap<Owner, Plan>>,
    /// Who waits for room, in the order they came. The first one starts first, a Bot or a chat.
    line: Mutex<Vec<(u64, Owner, String)>>,
    tickets: AtomicU64,
    memory: Mutex<Option<(Instant, u32)>>,
    helper: Mutex<Option<Arc<Helper>>>,
    /// Starting, stopping and erasing go one at a time.
    turn: tokio::sync::Mutex<()>,
    image: tokio::sync::Mutex<()>,
    getting: Getting,
    getting_coding: Getting,
    starting: Mutex<HashSet<Owner>>,
    /// Counts "Stop all Bots". What began before the newest one doesn't go on.
    stops: AtomicU64,
    /// Held as long as this program runs, so that two copies of Misty never open the same disks.
    own: Mutex<Option<std::fs::File>>,
}

/// The folder of this account's machines, `~/.misty/machines`.
pub(crate) fn machines_folder(host_dir: &Path) -> PathBuf {
    misty_core::files::paths::misty_home_dir()
        .unwrap_or_else(|| host_dir.to_path_buf())
        .join("machines")
}

fn private_folder(path: &Path) -> Result<(), Trouble> {
    std::fs::create_dir_all(path).map_err(Trouble::failed)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
            .map_err(Trouble::failed)?;
    }
    Ok(())
}

/// What a folder really takes on the disk. A Bot's disk is mostly holes.
fn disk_use(folder: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match std::fs::symlink_metadata(entry.path()) {
            Ok(about) if about.is_dir() => disk_use(&entry.path()),
            #[cfg(unix)]
            Ok(about) => std::os::unix::fs::MetadataExt::blocks(&about) * 512,
            #[cfg(not(unix))]
            Ok(about) => about.len(),
            Err(_) => 0,
        })
        .sum()
}

fn hash_of(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let (mut hash, mut part) = (Sha256::new(), vec![0; 1024 * 1024]);
    loop {
        match file.read(&mut part)? {
            0 => return Ok(hex::encode(hash.finalize())),
            read => hash.update(&part[..read]),
        }
    }
}

fn write_whole(path: &Path, words: &str) -> std::io::Result<()> {
    let new = path.with_extension("new");
    std::fs::write(&new, words)?;
    std::fs::rename(new, path)
}

impl Machines {
    pub(crate) fn new(folder: PathBuf, runtime: tokio::runtime::Handle) -> Arc<Self> {
        let machines = Arc::new(Self {
            folder,
            runtime,
            live: Mutex::default(),
            plans: Mutex::default(),
            line: Mutex::default(),
            tickets: AtomicU64::new(1),
            memory: Mutex::default(),
            helper: Mutex::default(),
            turn: tokio::sync::Mutex::default(),
            image: tokio::sync::Mutex::default(),
            getting: Getting::default(),
            getting_coding: Getting::default(),
            starting: Mutex::default(),
            stops: AtomicU64::new(0),
            own: Mutex::default(),
        });
        machines.keep();
        machines
    }

    fn engine(&self) -> PathBuf {
        self.folder.join("engine")
    }

    fn marker(&self) -> PathBuf {
        self.folder.join("running")
    }

    fn folder_of(&self, whose: impl Into<Owner>) -> PathBuf {
        self.folder.join(whose.into().folder())
    }

    fn disk_of(&self, whose: &Owner) -> PathBuf {
        self.engine().join("sandboxes").join(whose.machine())
    }

    fn getting(&self, system: System) -> &Getting {
        match system {
            System::Bot => &self.getting,
            System::Coding => &self.getting_coding,
        }
    }

    /// Stops what an earlier run left on, and from then on what nobody uses.
    fn keep(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        self.runtime.spawn(async move {
            if let Some(this) = weak.upgrade() {
                if this.marker().exists() && cannot_run_here().is_none() {
                    // Opening the helper is what stops them.
                    if let Err(why) = this.helper().await {
                        tracing::warn!(%why, "a Bot's computer from before may still be running");
                    }
                }
            }
            let mut every = tokio::time::interval(Duration::from_secs(30));
            every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                every.tick().await;
                let Some(this) = weak.upgrade() else { break };
                this.stop_idle(IDLE).await;
            }
        });
    }

    async fn stop_idle(&self, after: Duration) {
        // A chat's computer is put to sleep by the chats themselves, which bring back its files first.
        let idle: Vec<Owner> = lock(&self.live)
            .iter()
            .filter(|(whose, live)| whose.is_bot() && live.is_idle_for(after))
            .map(|(bot, _)| bot.clone())
            .collect();
        for bot in idle {
            let _turn = self.turn.lock().await;
            let still = lock(&self.live)
                .get(&bot)
                .is_some_and(|live| live.is_idle_for(after));
            if !still {
                continue;
            }
            if let Err(why) = self.stop_now(&bot).await {
                tracing::warn!(%why, "an idle Bot's computer didn't stop");
            }
        }
    }

    /// Only with `turn` held.
    async fn stop_now(&self, whose: &Owner) -> Result<(), Trouble> {
        let Some(live) = lock(&self.live).remove(whose) else {
            return Ok(());
        };
        if let Owner::Bot(bot) = whose {
            let _ = self.persist_refused_events(bot, &live.door.refused_requests());
        }
        let helper = lock(&self.helper).clone();
        let stopped = match helper.filter(|helper| !helper.is_dead()) {
            Some(helper) => helper
                .ask(
                    "stop",
                    json!({ "machine": live.machine }),
                    Duration::from_secs(60),
                )
                .await
                .map(drop),
            // The computers outlive a helper that broke. A new one first stops them all.
            None => self.helper_in_turn().await.map(drop),
        };
        if lock(&self.live).is_empty() && stopped.is_ok() {
            let _ = std::fs::remove_file(self.marker());
        }
        stopped
    }

    fn claim(&self) -> Result<(), Trouble> {
        let mut own = lock(&self.own);
        if own.is_some() {
            return Ok(());
        }
        private_folder(&self.folder)?;
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.folder.join("lock"))
            .map_err(Trouble::failed)?;
        file.try_lock().map_err(|_| {
            Trouble::new(
                "cannot_start",
                "Another copy of Misty on this computer is running Bots' computers. Close it first.",
            )
        })?;
        *own = Some(file);
        Ok(())
    }

    /// The helper, started when it isn't running. A new one first stops whatever an earlier one left on.
    async fn helper(&self) -> Result<Arc<Helper>, Trouble> {
        let _turn = self.turn.lock().await;
        self.helper_in_turn().await
    }

    async fn helper_in_turn(&self) -> Result<Arc<Helper>, Trouble> {
        if let Some(helper) = lock(&self.helper).clone() {
            if !helper.is_dead() {
                return Ok(helper);
            }
        }
        // Its computers went with it.
        lock(&self.live).clear();
        if let Some(why) = cannot_run_here() {
            return Err(Trouble::new("unsupported", why));
        }
        let programs = Programs::find().ok_or_else(|| {
            Trouble::new(
                "unsupported",
                "The part that runs a Bot's computer is gone.",
            )
        })?;
        let engine = self.engine();
        if engine.as_os_str().len() > LONGEST_ENGINE_PATH {
            return Err(Trouble::new(
                "unsupported",
                "The path of your home folder is too long for a Bot's computer.",
            ));
        }
        self.claim()?;
        private_folder(&engine)?;
        self.keep_old_disks().await?;
        let helper = Arc::new(Helper::start(&programs, &engine)?);
        helper
            .ask("hello", json!({}), Duration::from_secs(30))
            .await?;
        helper
            .ask("sweep", json!({}), Duration::from_secs(120))
            .await?;
        let _ = std::fs::remove_file(self.marker());
        *lock(&self.helper) = Some(Arc::clone(&helper));
        Ok(helper)
    }

    /// Copies every Bot's disk before a newer Microsandbox opens it, and keeps the newest copy only.
    async fn keep_old_disks(&self) -> Result<(), Trouble> {
        let (folder, engine) = (self.folder.clone(), self.engine());
        tokio::task::spawn_blocking(move || {
            let version = folder.join("engine-version");
            let was = std::fs::read_to_string(&version).unwrap_or_default();
            let was = was.trim();
            if was == ENGINE {
                return Ok(());
            }
            let has_disks = std::fs::read_dir(engine.join("sandboxes"))
                .is_ok_and(|mut found| found.next().is_some());
            // The version is the name of a folder below.
            let named = !was.is_empty()
                && was
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
            if has_disks {
                let copy = folder.join(if named {
                    format!("engine-{was}")
                } else {
                    "engine-old".to_owned()
                });
                copy_disks(&engine, &copy)?;
                for old in std::fs::read_dir(&folder)
                    .map_err(Trouble::failed)?
                    .flatten()
                {
                    let name = old.file_name().to_string_lossy().into_owned();
                    if name.starts_with("engine-") && old.path().is_dir() && old.path() != copy {
                        let _ = std::fs::remove_dir_all(old.path());
                    }
                }
            }
            write_whole(&version, ENGINE).map_err(Trouble::failed)
        })
        .await
        .map_err(Trouble::failed)?
    }

    /// Whether the system was unpacked already. One loaded from a file counts in development builds only.
    fn has_image(&self, system: System, image: &Image) -> bool {
        std::fs::read_to_string(self.folder.join(system.marker())).is_ok_and(|was| {
            was == image.reference || (cfg!(debug_assertions) && was.starts_with(FROM_A_FILE))
        })
    }

    /// Loads the chats' system from a file on this computer, once its hash is the one given. Development builds only.
    pub(crate) async fn load_image(&self, path: &Path, sha256: &str) -> Result<String, Trouble> {
        if !cfg!(debug_assertions) {
            return Err(Trouble::new(
                "refused",
                "Only a development build of Misty loads a system from a file.",
            ));
        }
        let wanted = sha256.trim().to_ascii_lowercase();
        if wanted.len() != 64 || !wanted.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(Trouble::new(
                "refused",
                "Give the file's SHA-256, 64 letters and digits.",
            ));
        }
        let image = Image::of(System::Coding)?;
        let _one = self.image.lock().await;
        private_folder(&self.folder)?;
        // What is checked is Misty's own copy, so that nothing changes the file between the check and the use.
        let copy = self.folder.join("misty-coding-dev.tar");
        let (from, to) = (path.to_path_buf(), copy.clone());
        let checked = tokio::task::spawn_blocking(move || {
            std::fs::copy(&from, &to)?;
            hash_of(&to)
        })
        .await
        .map_err(Trouble::failed)?
        .map_err(|error| Trouble::failed(format!("The file couldn't be read: {error}")));
        let loaded = match checked {
            Ok(hash) if hash == wanted => {
                let with = json!({ "archive": copy.to_string_lossy(), "image": image.reference });
                let helper = self.helper().await?;
                helper.ask("load", with, Duration::from_secs(900)).await
            }
            Ok(hash) => Err(Trouble::new(
                "refused",
                format!("The file's SHA-256 is {hash}, not the one given, so it wasn't used."),
            )),
            Err(why) => Err(why),
        };
        let _ = std::fs::remove_file(&copy);
        loaded?;
        write_whole(
            &self.folder.join(System::Coding.marker()),
            &format!("{FROM_A_FILE}{wanted}"),
        )
        .map_err(Trouble::failed)?;
        Ok(image.reference)
    }

    /// Downloads and unpacks the image once. Everything a computer starts from is in it.
    async fn image(&self, system: System) -> Result<Image, Trouble> {
        let image = Image::of(system)?;
        let marker = self.folder.join(system.marker());
        let is_there = |image: &Image| self.has_image(system, image);
        if is_there(&image) {
            return Ok(image);
        }
        let _one = self.image.lock().await;
        if is_there(&image) {
            return Ok(image);
        }
        let Some(file) = image.file() else {
            return Err(Trouble::new("unsupported", system.missing()));
        };
        private_folder(&self.folder)?;
        let archive = self.folder.join(format!(
            "{}-{}-{}.tar",
            system.archive(),
            image.version,
            processor()
        ));
        if !self.is_the_image(&archive, file).await {
            let getting = self.getting(system);
            getting.got.store(0, Ordering::SeqCst);
            getting.whole.store(file.bytes, Ordering::SeqCst);
            getting.now.store(true, Ordering::SeqCst);
            let got = self.download(system, file, &archive).await;
            getting.now.store(false, Ordering::SeqCst);
            got?;
        }
        let with = json!({ "archive": archive.to_string_lossy(), "image": image.reference });
        let helper = self.helper().await?;
        helper.ask("load", with, Duration::from_secs(600)).await?;
        write_whole(&marker, &image.reference).map_err(Trouble::failed)?;
        let _ = std::fs::remove_file(&archive);
        Ok(image)
    }

    async fn is_the_image(&self, path: &Path, file: &ImageFile) -> bool {
        let (path, wanted) = (path.to_path_buf(), file.sha256.clone());
        tokio::task::spawn_blocking(move || {
            hash_of(&path).is_ok_and(|hash| hash.eq_ignore_ascii_case(&wanted))
        })
        .await
        .unwrap_or(false)
    }

    async fn download(&self, system: System, file: &ImageFile, to: &Path) -> Result<(), Trouble> {
        let failed = |why: String| {
            let whose = match system {
                System::Bot => "Bot's",
                System::Coding => "chat's",
            };
            Trouble::new(
                "cannot_start",
                format!("The system for a {whose} computer couldn't be downloaded: {why}"),
            )
        };
        if !file.url.starts_with("https://") {
            return Err(Trouble::new("unsupported", system.missing()));
        }
        let client = crate::host::remote::realtime::http_client()
            .redirect(reqwest::redirect::Policy::limited(5))
            .https_only(true)
            .read_timeout(Duration::from_secs(60))
            .build()
            .map_err(|error| failed(error.to_string()))?;
        let mut answer = client
            .get(&file.url)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| failed(error.without_url().to_string()))?;
        let part = to.with_extension("part");
        let mut out = std::fs::File::create(&part).map_err(|error| failed(error.to_string()))?;
        let mut got = 0_u64;
        while let Some(bytes) = answer
            .chunk()
            .await
            .map_err(|error| failed(error.without_url().to_string()))?
        {
            got += bytes.len() as u64;
            if got > file.bytes {
                let _ = std::fs::remove_file(&part);
                return Err(failed("it is larger than it should be.".into()));
            }
            std::io::Write::write_all(&mut out, &bytes)
                .map_err(|error| failed(error.to_string()))?;
            self.getting(system).got.store(got, Ordering::SeqCst);
        }
        out.sync_all().map_err(|error| failed(error.to_string()))?;
        drop(out);
        if !self.is_the_image(&part, file).await {
            let _ = std::fs::remove_file(&part);
            return Err(failed(
                "it isn't the file Misty expects, so it was deleted.".into(),
            ));
        }
        std::fs::rename(&part, to).map_err(|error| failed(error.to_string()))
    }

    /// The computer, started when it isn't on. `hosts` are what the Bot's card or the chat's owner always lets it reach.
    pub(crate) async fn using(
        self: &Arc<Self>,
        whose: impl Into<Owner>,
        hosts: &[String],
    ) -> Result<InUse, Trouble> {
        self.using_it(whose.into(), hosts).await
    }

    async fn using_it(self: &Arc<Self>, bot: Owner, hosts: &[String]) -> Result<InUse, Trouble> {
        let stops = self.stops.load(Ordering::SeqCst);
        if let Some(why) = cannot_run_here() {
            return Err(Trouble::new("unsupported", why));
        }
        // Both go on when the call that waits for them is given up, or something half started would be left.
        let this = Arc::clone(self);
        let system = bot.system();
        let image = tokio::spawn(async move { this.image(system).await })
            .await
            .map_err(Trouble::failed)??;
        let image = Arc::new(image);
        let until = Instant::now() + WAIT_FOR_ROOM;
        let ticket = self.wait_in_line(&bot);
        loop {
            let (this, bot, hosts, image) = (
                Arc::clone(self),
                bot.clone(),
                hosts.to_vec(),
                Arc::clone(&image),
            );
            let number = ticket.number;
            let opened =
                tokio::spawn(async move { this.open(&bot, &hosts, &image, stops, number).await });
            if let Some(used) = opened.await.map_err(Trouble::failed)?? {
                return Ok(used);
            }
            if Instant::now() > until {
                return Err(Trouble::new(
                    "cannot_start",
                    self.why_waiting(ticket.number),
                ));
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    fn wait_in_line(self: &Arc<Self>, whose: &Owner) -> Ticket {
        let number = self.tickets.fetch_add(1, Ordering::Relaxed);
        lock(&self.line).push((number, whose.clone(), String::new()));
        Ticket {
            machines: Arc::clone(self),
            number,
        }
    }

    fn why_waiting(&self, number: u64) -> String {
        let line = lock(&self.line);
        let why = line
            .iter()
            .find(|(ticket, _, _)| *ticket == number)
            .map(|(_, _, why)| why.clone())
            .filter(|why| !why.is_empty());
        why.unwrap_or_else(|| "This computer has no room for another one yet.".to_owned())
    }

    /// Why something waits for room, in words for the owner. Nothing when it doesn't.
    pub(crate) fn waits(&self, whose: &Owner) -> Option<String> {
        lock(&self.line)
            .iter()
            .find(|(_, who, why)| who == whose && !why.is_empty())
            .map(|(_, _, why)| why.clone())
    }

    /// Whether one more computer of this size may start now, or why not.
    async fn has_room(&self, whose: &Owner, room: Room) -> Result<(), String> {
        let (count, bots, taken) = {
            let live = lock(&self.live);
            (
                live.len(),
                live.keys().filter(|whose| whose.is_bot()).count(),
                live.values().map(|live| live.room.memory_mib).sum::<u32>(),
            )
        };
        if whose.is_bot() && bots >= MOST_RUNNING {
            return Err(
                "Two other Bots are working on their computers, and this one can't run a third."
                    .into(),
            );
        }
        if count >= MOST_TOGETHER {
            return Err(format!(
                "{count} computers are running already. This one starts when one of them stops."
            ));
        }
        if taken + room.memory_mib <= ALWAYS_FITS_MIB {
            return Ok(());
        }
        let free = self.free_memory().await;
        if free >= room.memory_mib + KEEPS_FREE_MIB {
            return Ok(());
        }
        Err(format!(
            "It needs {} GB of memory and {} GB is free here now, of which 2 GB stays free for your apps. It starts when there is enough.",
            in_gb(room.memory_mib),
            in_gb(free)
        ))
    }

    /// How much memory this computer has free now.
    pub(crate) async fn free_memory(&self) -> u32 {
        if let Some((at, free)) = *lock(&self.memory) {
            if at.elapsed() < Duration::from_secs(3) {
                return free;
            }
        }
        let free = tokio::task::spawn_blocking(free_memory_mib)
            .await
            .unwrap_or(0);
        *lock(&self.memory) = Some((Instant::now(), free));
        free
    }

    /// How many computers run now, and how many of this size could.
    pub(crate) async fn how_many(&self, room: Room) -> (usize, usize) {
        let free = self.free_memory().await;
        let (count, taken) = {
            let live = lock(&self.live);
            (
                live.len(),
                live.values().map(|live| live.room.memory_mib).sum::<u32>(),
            )
        };
        let size = room.memory_mib.max(1);
        let always = ALWAYS_FITS_MIB.saturating_sub(taken) / size;
        let more = (free.saturating_sub(KEEPS_FREE_MIB) / size).max(always) as usize;
        (count, (count + more).min(MOST_TOGETHER).max(count))
    }

    /// Nothing when there is no room yet.
    async fn open(
        &self,
        bot: &Owner,
        hosts: &[String],
        image: &Image,
        stops: u64,
        number: u64,
    ) -> Result<Option<InUse>, Trouble> {
        let _turn = self.turn.lock().await;
        if bot.is_bot() && self.stops.load(Ordering::SeqCst) != stops {
            return Err(Trouble::stopped());
        }
        let helper = self.helper_in_turn().await?;
        let known = lock(&self.live).get(bot).cloned();
        if let Some(live) = known {
            if !live.over.load(Ordering::SeqCst) {
                Self::clear_sleep_state(&live.folder);
                return InUse::new(live, helper, hosts).map(Some);
            }
            lock(&self.live).remove(bot);
        }
        let ahead = {
            let mut line = lock(&self.line);
            let ahead = line
                .iter()
                .position(|(ticket, _, _)| *ticket == number)
                .map_or(0, |at| {
                    line[..at].iter().filter(|(_, who, _)| who != bot).count()
                });
            if ahead > 0 {
                if let Some(own) = line.iter_mut().find(|(ticket, _, _)| *ticket == number) {
                    own.2 = if ahead == 1 {
                        "One other computer starts first.".to_owned()
                    } else {
                        format!("{ahead} other computers start first.")
                    };
                }
            }
            ahead
        };
        if ahead > 0 {
            return Ok(None);
        }
        let room = self.plan_of(bot).map_or(BOTS_ROOM, |plan| plan.room);
        let mut may = self.has_room(bot, room).await;
        if may.is_err() && self.make_room(bot).await? {
            *lock(&self.memory) = None;
            may = self.has_room(bot, room).await;
        }
        if let Err(why) = may {
            if let Some(own) = lock(&self.line)
                .iter_mut()
                .find(|(ticket, _, _)| *ticket == number)
            {
                own.2 = why;
            }
            return Ok(None);
        }
        lock(&self.starting).insert(bot.clone());
        let started = self.start(bot, image, &helper).await;
        lock(&self.starting).remove(bot);
        InUse::new(started?, helper, hosts).map(Some)
    }

    fn plan_of(&self, whose: &Owner) -> Option<Plan> {
        lock(&self.plans).get(whose).cloned()
    }

    /// Says how a chat's computer is made. What is running keeps its size until it starts again.
    pub(crate) fn plan(&self, whose: &Owner, plan: Plan) {
        if let Some(live) = lock(&self.live).get(whose) {
            *lock(&live.names) = plan.names.clone();
        }
        lock(&self.plans).insert(whose.clone(), plan);
    }

    /// Turns off the computer nobody has used for longest, and says whether there was one. Only with `turn` held.
    async fn make_room(&self, wants: &Owner) -> Result<bool, Trouble> {
        let mut idle: Vec<(Instant, Owner)> = {
            let live = lock(&self.live);
            let bots = live.keys().filter(|whose| whose.is_bot()).count();
            // When there are too many Bots', only one of theirs helps.
            let only_bots = wants.is_bot() && bots >= MOST_RUNNING;
            let idle = live.iter().filter(|(whose, live)| {
                live.is_idle_for(MAKES_ROOM)
                    && !live.is_taken()
                    && !live.holds.load(Ordering::SeqCst)
                    && (!only_bots || whose.is_bot())
            });
            idle.map(|(bot, live)| (*lock(&live.used), bot.clone()))
                .collect()
        };
        idle.sort_by_key(|(used, _)| *used);
        match idle.into_iter().next() {
            Some((_, whose)) => self.stop_now(&whose).await.map(|()| true),
            None => Ok(false),
        }
    }

    /// Only with `turn` held.
    async fn start(
        &self,
        bot: &Owner,
        image: &Image,
        helper: &Arc<Helper>,
    ) -> Result<Arc<Live>, Trouble> {
        let folder = self.folder_of(bot);
        private_folder(&folder)?;
        private_folder(&folder.join("sync"))?;
        let (about_file, mut about) = bot.about();
        let plan = self.plan_of(bot);
        let known: Option<Room> = std::fs::read_to_string(folder.join("room.json"))
            .ok()
            .and_then(|words| serde_json::from_str(&words).ok());
        let mut room = plan.as_ref().map_or(BOTS_ROOM, |plan| plan.room);
        // A disk only ever grows, also when its owner picks a smaller size.
        if let Some(known) = known.filter(|_| !bot.is_bot()) {
            room.disk_mib = room.disk_mib.max(known.disk_mib);
        }
        let had_one = !bot.is_bot() && known.is_some();
        if had_one {
            self.bring_back_disk(bot, &folder).await?;
        } else if bot.is_bot() {
            let (disk, saved) = (self.disk_of(bot), folder.join("sleep-snapshot"));
            if !disk.exists() && saved.exists() {
                tokio::task::spawn_blocking(move || copy_disks(&saved, &disk))
                    .await
                    .map_err(Trouble::failed)??;
            }
        }
        if let (false, Some(words)) = (bot.is_bot(), about.as_object_mut()) {
            words.insert("started_at_ms".into(), json!(now_ms()));
        }
        write_whole(&folder.join(about_file), &about.to_string()).map_err(Trouble::failed)?;
        let socket = folder.join("door.sock");
        let door = BotDoor::open(&socket).map_err(|why| Trouble::new("cannot_start", why))?;
        std::fs::write(self.marker(), "").map_err(Trouble::failed)?;
        let from = plan.as_ref().and_then(|plan| plan.from.clone());
        let from_disk_mib = plan.as_ref().map_or(0, |plan| plan.from_disk_mib);
        if from.is_some() {
            room.disk_mib = room.disk_mib.max(from_disk_mib);
        }
        let mut with = json!({
            "machine": bot.machine(),
            "image": image.reference,
            "door": socket.to_string_lossy(),
            "cpus": room.cpus,
            "memory_mib": room.memory_mib,
            "disk_mib": room.disk_mib,
        });
        if !bot.is_bot() {
            // A new one gets its size as it is made, except for a disk that began as another one.
            with["resize"] = json!(known.filter(|_| self.disk_of(bot).exists()).map_or(
                from.is_some() && from_disk_mib != room.disk_mib,
                |known| known != room
            ));
            with["from"] = json!(from);
        }
        let started = helper.ask("start", with, Duration::from_secs(180)).await?;
        // Once the VM is started, clear any lingering sleep marker and stale sleep snapshot
        // for both Bots and Chats.
        Self::clear_sleep_state(&folder);
        if !bot.is_bot() {
            write_whole(&folder.join("room.json"), &json!(room).to_string())
                .map_err(Trouble::failed)?;
            if had_one && started["made"] == json!(true) {
                // The chat hears of it: whatever wasn't in its own folder here is gone.
                write_whole(&folder.join("lost.json"), &json!(now_ms()).to_string())
                    .map_err(Trouble::failed)?;
            }
        }
        if started["made"] == json!(true) {
            // What is remembered is about a disk that is gone.
            std::fs::remove_dir_all(folder.join("sync")).map_err(Trouble::failed)?;
            private_folder(&folder.join("sync"))?;
        }
        let live = Arc::new(Live {
            machine: bot.machine(),
            room,
            names: Mutex::new(plan.map(|plan| plan.names).unwrap_or_default()),
            holds: AtomicBool::new(false),
            folder,
            door,
            hosts: Mutex::default(),
            next: AtomicU64::new(1),
            busy: AtomicUsize::new(0),
            used: Mutex::new(Instant::now()),
            taken: AtomicBool::new(false),
            watched: Mutex::new(Instant::now()),
            over: AtomicBool::new(false),
        });
        lock(&self.live).insert(bot.clone(), Arc::clone(&live));
        if bot.is_bot() {
            self.forget_old_jobs(&live, helper).await;
        }
        Ok(live)
    }

    /// When a chat's disk is gone, brings back the copy from when it last went to sleep.
    async fn bring_back_disk(&self, whose: &Owner, folder: &Path) -> Result<(), Trouble> {
        let (disk, saved) = (self.disk_of(whose), folder.join("sleep-snapshot"));
        if disk.exists() || !saved.exists() {
            return Ok(());
        }
        tokio::task::spawn_blocking(move || copy_disks(&saved, &disk))
            .await
            .map_err(Trouble::failed)??;
        // The notes about its files are newer than the copy. Without them everything goes in again.
        let sync = folder.join("sync");
        let _ = std::fs::remove_dir_all(&sync);
        private_folder(&sync)?;
        write_whole(&folder.join("lost.json"), &json!(now_ms()).to_string())
            .map_err(Trouble::failed)
    }

    /// The disk doesn't shrink, so what old jobs left on it makes room for new ones.
    async fn forget_old_jobs(&self, live: &Live, helper: &Helper) {
        let Ok(notes) = std::fs::read_dir(live.folder.join("sync")) else {
            return;
        };
        for note in notes.flatten() {
            let old = note
                .metadata()
                .and_then(|about| about.modified())
                .ok()
                .and_then(|changed| SystemTime::now().duration_since(changed).ok())
                .is_some_and(|age| age > KEEPS_JOBS);
            let path = note.path();
            let name = path.file_stem().and_then(|name| name.to_str());
            let Some(name) = name.filter(|name| {
                old && name.len() == 16 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
            }) else {
                continue;
            };
            let there = format!("{WORK}/{name}");
            // Half of a job's files beside notes about all of them would look like the other half was removed.
            if write_whole(&path, "{}").is_err() {
                continue;
            }
            let with = json!({
                "machine": live.machine,
                "run": format!("forget-{name}"),
                "argv": ["/bin/rm", "-rf", "--", there],
                "dir": "/home/bot/",
                "timeout_ms": 60_000,
            });
            let ran = helper.ask("run", with, Duration::from_secs(90)).await;
            if ran.is_ok_and(|ran| ran["code"] == json!(0)) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }

    /// Runs a command in the Bot's computer: the job's files go in, the command runs, and what changed comes back.
    pub(crate) async fn run(
        self: &Arc<Self>,
        whose: impl Into<Owner>,
        always_hosts: &[String],
        command: &JobCommand<'_>,
        stopped: &AtomicBool,
    ) -> Result<Ran, Trouble> {
        self.run_with(&whose.into(), always_hosts, command, &[], &[], stopped)
            .await
    }

    /// The same with the chat's variables, and with its other repositories, which go in before and come back after.
    pub(crate) async fn run_with(
        self: &Arc<Self>,
        bot: &Owner,
        always_hosts: &[String],
        command: &JobCommand<'_>,
        env: &[(String, String)],
        others: &[PathBuf],
        stopped: &AtomicBool,
    ) -> Result<Ran, Trouble> {
        let stops = self.stops.load(Ordering::SeqCst);
        // "Stop all Bots" ends what Bots do. Ordinary chats go on.
        let over = || {
            stopped.load(Ordering::SeqCst)
                || (bot.is_bot() && self.stops.load(Ordering::SeqCst) != stops)
        };
        let mut used = self.using(bot, always_hosts).await?;
        let mut pushed = used.push(command.root, command.always).await;
        // It may have ended since it was last used. Nothing was started in it yet.
        if pushed.as_ref().is_err_and(|why| why.code == "gone") && !over() {
            self.forget(bot, &used);
            drop(used);
            used = self.using(bot, always_hosts).await?;
            pushed = used.push(command.root, command.always).await;
        }
        for other in others {
            if pushed.is_ok() {
                pushed = used.push(other, &[]).await;
            }
        }
        pushed.map_err(|why| {
            // Nothing ran, whatever became of the files.
            Trouble::new(
                if why.code == "stopped" {
                    "stopped"
                } else {
                    "failed"
                },
                format!("The job's files couldn't be copied to this Bot's computer: {why}"),
            )
        })?;
        if over() {
            return Err(Trouble::stopped());
        }
        let place = used.place(command.root)?;
        let dir = match command.dir {
            None => place.there.clone(),
            Some(dir) => {
                let real = std::fs::canonicalize(dir).map_err(Trouble::failed)?;
                let inside = real.strip_prefix(&place.here).map_err(|_| {
                    Trouble::failed("The command would start outside the job's folder.")
                })?;
                format!("{}/{}", place.there, inside.to_string_lossy())
            }
        };
        let mut hosts = always_hosts.to_vec();
        hosts.extend(command.hosts.iter().cloned());
        used.reach(&hosts)?;
        let elsewhere = used.words(others)?;
        let argv: Vec<String> = command
            .argv
            .iter()
            .map(|word| elsewhere.to_there(&place.to_there(word)))
            .collect();
        let run = crate::host::remote::remote_control::random_id("run_");
        let with = json!({
            "run": run,
            "argv": argv,
            "dir": dir,
            "env": env,
            "timeout_ms": u64::try_from(command.timeout.as_millis()).unwrap_or(u64::MAX),
        });
        let ends = async {
            while !over() {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        };
        let running = used.ask("run", with, command.timeout + Duration::from_secs(60));
        tokio::pin!(running, ends);
        let ran = tokio::select! {
            // The command is always sent first, so that there is something to stop.
            biased;
            ran = &mut running => ran,
            () = &mut ends => loop {
                let cancel = json!({ "run": run });
                let asks = async {
                    let _ = used.helper.ask("cancel", cancel, Duration::from_secs(10)).await;
                    tokio::time::sleep(Duration::from_secs(1)).await;
                };
                tokio::select! {
                    biased;
                    ran = &mut running => break ran,
                    () = asks => {}
                }
            },
        };
        // Its hosts were for the command only.
        used.reach(always_hosts).map_err(|why| {
            Trouble::new(
                "unsure",
                format!("The command ran, but its hosts couldn't be closed again: {why}"),
            )
        })?;
        let ran = match ran {
            Ok(ran) => ran,
            Err(why) if over() => {
                tracing::debug!(%why, "a stopped command didn't say how it ended");
                return Err(Trouble::stopped());
            }
            Err(why) if why.code == "gone" => {
                self.forget(bot, &used);
                return Err(Trouble::new(
                    "unsure",
                    "This Bot's computer stopped while the command ran. Nobody knows how far it came, and its changes weren't brought back.",
                ));
            }
            Err(why) => return Err(why),
        };
        let mut pulled = used.pull(command.root, command.always).await;
        let mut notes = String::new();
        for other in others {
            match used.pull(other, &[]).await {
                Ok(said) => notes.push_str(&left_out(&said).unwrap_or_default()),
                Err(why) if pulled.is_ok() => pulled = Err(why),
                Err(_) => {}
            }
        }
        if ran["stopped"] == json!(true) || over() {
            return Err(Trouble::stopped());
        }
        let pulled = pulled.map_err(|why| {
            Trouble::new(
                "unsure",
                format!("The command ran, but its changes couldn't be brought back: {why}"),
            )
        })?;
        let words =
            |name: &str| elsewhere.to_here(&place.to_here(ran[name].as_str().unwrap_or_default()));
        let mut stderr = words("stderr");
        stderr.push_str(&notes);
        if let Some(note) = left_out(&pulled) {
            stderr.push_str(&note);
        }
        let too_long = ran["too_long"] == json!(true);
        if too_long {
            stderr.push_str("\nThe command took too long and was stopped.\n");
        }
        Ok(Ran {
            code: if too_long {
                TOO_LONG
            } else {
                ran["code"]
                    .as_i64()
                    .and_then(|code| i32::try_from(code).ok())
                    .unwrap_or(-1)
            },
            stdout: words("stdout"),
            stderr,
            out_of_memory: ran["out_of_memory"] == json!(true),
            too_long,
        })
    }

    /// The computer when it is on. This never starts one.
    pub(crate) fn if_on(&self, whose: impl Into<Owner>, hosts: &[String]) -> Option<InUse> {
        let live = lock(&self.live).get(&whose.into()).cloned()?;
        let helper = lock(&self.helper).clone()?;
        InUse::new(live, helper, hosts).ok()
    }

    /// Lets go of a computer that isn't running any more, unless another one has taken its place.
    fn forget(&self, bot: &Owner, used: &InUse) {
        let mut live = lock(&self.live);
        if live
            .get(bot)
            .is_some_and(|known| Arc::ptr_eq(known, &used.live))
        {
            live.remove(bot);
        }
    }

    /// Ends everything in every Bot's computer, and the computers too. A chat's isn't a Bot's, and goes on.
    pub(crate) async fn stop_all(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
        let _turn = self.turn.lock().await;
        let all: Vec<Owner> = lock(&self.live)
            .keys()
            .filter(|whose| whose.is_bot())
            .cloned()
            .collect();
        for bot in all {
            if let Err(why) = self.stop_now(&bot).await {
                tracing::warn!(%why, "a Bot's computer didn't stop");
            }
        }
    }

    /// Erases a computer. The next job starts with a new one.
    pub(crate) async fn reset(&self, whose: impl Into<Owner>) -> Result<(), Trouble> {
        self.erase(&whose.into(), false).await
    }

    /// `anyway` also when something still uses it.
    pub(crate) async fn erase(&self, bot: &Owner, anyway: bool) -> Result<(), Trouble> {
        let folder = self.folder_of(bot);
        let _turn = self.turn.lock().await;
        let busy = lock(&self.live)
            .get(bot)
            .is_some_and(|live| live.busy.load(Ordering::SeqCst) > 0);
        if busy && !anyway {
            return Err(Trouble::new(
                "busy",
                "This Bot is working on its computer. Stop its job first.",
            ));
        }
        if !folder.exists() {
            return Ok(());
        }
        let helper = self.helper_in_turn().await?;
        lock(&self.live).remove(bot);
        // First, what is remembered about its files. Beside an empty disk it would say that they all were removed.
        match std::fs::remove_dir_all(folder.join("sync")) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(Trouble::failed(error));
            }
            _ => {}
        }
        helper
            .ask(
                "reset",
                json!({ "machine": bot.machine() }),
                Duration::from_secs(120),
            )
            .await?;
        std::fs::remove_dir_all(&folder).map_err(Trouble::failed)
    }

    /// Erases the computers of Bots that this account no longer has.
    pub(crate) async fn forget_missing(&self, account: &str, bots: &HashSet<String>) {
        let Ok(folders) = std::fs::read_dir(&self.folder) else {
            return;
        };
        for folder in folders.flatten() {
            let Ok(about) = std::fs::read_to_string(folder.path().join("bot.json")) else {
                continue;
            };
            let about: Value = serde_json::from_str(&about).unwrap_or_default();
            let words = |name: &str| about[name].as_str().unwrap_or_default().to_owned();
            let bot = BotKey {
                account: words("account"),
                bot_id: words("bot_id"),
            };
            let is_its_own = folder.file_name().to_string_lossy() == bot.short();
            if is_its_own && bot.account == account && !bots.contains(&bot.bot_id) {
                if let Err(why) = self.reset(&bot).await {
                    tracing::warn!(%why, "a deleted Bot's computer couldn't be erased");
                }
            }
        }
    }

    /// Gets everything ready ahead of the first job, once the owner turned this on.
    pub(crate) fn prepare(self: &Arc<Self>) {
        let this = Arc::clone(self);
        self.runtime.spawn(async move {
            if let Err(why) = this.image(System::Bot).await {
                tracing::warn!(%why, "the system for Bots' computers isn't ready yet");
            }
        });
    }

    /// What the settings of a Bot and the window of a chat show.
    pub(crate) async fn state(&self, whose: impl Into<Owner>) -> Value {
        let bot = &whose.into();
        let system = bot.system();
        let getting = self.getting(system);
        let image = Image::of(system).ok();
        let file = image.as_ref().and_then(Image::file);
        let reason = cannot_run_here().or_else(|| {
            let missing = match system {
                System::Bot => file.is_none(),
                // One without an address can't be had, so the choice says so instead of failing later.
                System::Coding => image.as_ref().is_none_or(|image| {
                    image.published().is_none() && !self.has_image(system, image)
                }),
            };
            missing.then(|| system.missing().to_owned())
        });
        let disk = self.disk_of(bot);
        let bytes = tokio::task::spawn_blocking(move || disk_use(&disk))
            .await
            .unwrap_or(0);
        let sleep_info = self.read_sleep_marker(bot);
        let live = lock(&self.live).get(bot).cloned();
        let state = if live.is_some() {
            "running"
        } else if lock(&self.starting).contains(bot) {
            "starting"
        } else if getting.now.load(Ordering::SeqCst) {
            "getting"
        } else if sleep_info.is_some() {
            "sleeping"
        } else if bytes > 0 {
            "stopped"
        } else {
            "none"
        };
        json!({
            "available": reason.is_none(),
            "reason": reason.unwrap_or_default(),
            "state": state,
            "bytes": bytes,
            "got_bytes": getting.got.load(Ordering::SeqCst),
            "download_bytes": file.map_or(0, |file| file.bytes),
            "taken_over": live.is_some_and(|live| live.is_taken()),
            "slept_at_ms": sleep_info.as_ref().and_then(|v| v["slept_at_ms"].as_u64()),
        })
    }

    fn read_sleep_marker(&self, bot: &Owner) -> Option<Value> {
        let raw = std::fs::read_to_string(self.folder_of(bot).join("sleep.json")).ok()?;
        serde_json::from_str(&raw).ok()
    }

    /// Puts a Bot's computer to sleep, saving a sparse/reflink snapshot of its disk and runtime metadata so Wake restores where it was.
    pub(crate) async fn sleep(&self, whose: impl Into<Owner>) -> Result<Value, Trouble> {
        self.put_to_sleep(&whose.into()).await
    }

    async fn put_to_sleep(&self, bot: &Owner) -> Result<Value, Trouble> {
        let folder = self.folder_of(bot);
        private_folder(&folder)?;
        let _turn = self.turn.lock().await;
        let busy = lock(&self.live)
            .get(bot)
            .is_some_and(|live| live.busy.load(Ordering::SeqCst) > 0);
        if busy {
            return Err(Trouble::new(
                "busy",
                "This Bot is working on its computer. Stop its job before putting it to sleep.",
            ));
        }
        self.stop_now(bot).await?;
        let disk = self.disk_of(bot);
        let snap = folder.join("sleep-snapshot");
        let has_snapshot = if disk.exists() {
            let (from, to) = (disk.clone(), snap.clone());
            tokio::task::spawn_blocking(move || copy_disks(&from, &to))
                .await
                .map_err(Trouble::failed)??;
            true
        } else {
            false
        };
        let marker = json!({
            "slept_at_ms": now_ms(),
            "machine": bot.machine(),
            "has_snapshot": has_snapshot,
        });
        write_whole(&folder.join("sleep.json"), &marker.to_string()).map_err(Trouble::failed)?;
        drop(_turn);
        Ok(self.state(bot).await)
    }

    /// Wakes a sleeping or stopped Bot computer, restoring its saved snapshot if needed and bringing it back online.
    pub(crate) async fn wake(self: &Arc<Self>, whose: impl Into<Owner>) -> Result<Value, Trouble> {
        self.wake_up(&whose.into()).await
    }

    fn clear_sleep_state(folder: &Path) {
        let _ = std::fs::remove_file(folder.join("sleep.json"));
        let snap = folder.join("sleep-snapshot");
        if snap.exists() {
            if snap.is_dir() {
                let _ = std::fs::remove_dir_all(&snap);
            } else {
                let _ = std::fs::remove_file(&snap);
            }
        }
    }

    fn normalize_domain_pattern(raw: &str) -> Option<String> {
        let pattern = raw
            .trim()
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap_or("")
            .split(':')
            .next()
            .unwrap_or("")
            .trim_end_matches('.')
            .to_ascii_lowercase();
        if pattern.is_empty()
            || pattern == "*"
            || pattern == "*.*"
            || pattern.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return None;
        }
        Some(pattern)
    }

    fn domain_covered_by_card(requested: &str, card_hosts: &[String]) -> bool {
        let Some(req) = Self::normalize_domain_pattern(requested) else {
            return false;
        };
        let normalized_card: Vec<String> = card_hosts
            .iter()
            .filter_map(|h| Self::normalize_domain_pattern(h))
            .collect();
        if normalized_card.is_empty() {
            return false;
        }
        if let Some(req_suffix) = req.strip_prefix("*.") {
            if req_suffix.is_empty() {
                return false;
            }
            normalized_card.iter().any(|card| {
                card.strip_prefix("*.").is_some_and(|card_suffix| {
                    !card_suffix.is_empty()
                        && (req_suffix == card_suffix
                            || (req_suffix.len() > card_suffix.len()
                                && req_suffix.ends_with(card_suffix)
                                && req_suffix.as_bytes()[req_suffix.len() - card_suffix.len() - 1]
                                    == b'.'))
                })
            })
        } else {
            crate::workflows::web::host_matches_allowed_domains(&req, &normalized_card)
        }
    }

    async fn wake_up(self: &Arc<Self>, bot: &Owner) -> Result<Value, Trouble> {
        let folder = self.folder_of(bot);
        let snap = folder.join("sleep-snapshot");
        let disk = self.disk_of(bot);
        if snap.exists() && !disk.exists() {
            let (from, to) = (snap.clone(), disk.clone());
            tokio::task::spawn_blocking(move || copy_disks(&from, &to))
                .await
                .map_err(Trouble::failed)??;
        }
        let _used = self.using(bot, &[]).await?;
        Self::clear_sleep_state(&folder);
        Ok(self.state(bot).await)
    }

    fn setup_path(&self, bot: &BotKey) -> PathBuf {
        self.folder_of(bot).join("setup_versions.json")
    }

    fn read_setup_store(&self, bot: &BotKey) -> SetupScriptStore {
        std::fs::read_to_string(self.setup_path(bot))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    fn write_setup_store(&self, bot: &BotKey, store: &SetupScriptStore) -> Result<(), Trouble> {
        private_folder(&self.folder_of(bot))?;
        let text = serde_json::to_string_pretty(store).map_err(Trouble::failed)?;
        write_whole(&self.setup_path(bot), &text).map_err(Trouble::failed)
    }

    pub(crate) fn setup_get(&self, bot: &BotKey) -> Value {
        json!(self.read_setup_store(bot))
    }

    pub(crate) fn setup_save(
        &self,
        bot: &BotKey,
        repo: &str,
        script: &str,
        note: &str,
    ) -> Result<Value, Trouble> {
        let mut store = self.read_setup_store(bot);
        let next_version = store.versions.iter().map(|v| v.version).max().unwrap_or(0) + 1;
        store.current_version = Some(next_version);
        store.versions.insert(
            0,
            SetupScriptVersion {
                version: next_version,
                repo: if repo.trim().is_empty() {
                    "default".into()
                } else {
                    repo.trim().to_owned()
                },
                script: script.to_owned(),
                note: if note.trim().is_empty() {
                    format!("Version {next_version}")
                } else {
                    note.trim().to_owned()
                },
                created_at_ms: now_ms(),
                last_build_log: None,
                last_exit_code: None,
            },
        );
        if store.versions.len() > 30 {
            store.versions.truncate(30);
        }
        self.write_setup_store(bot, &store)?;
        Ok(json!(store))
    }

    pub(crate) fn setup_rollback(&self, bot: &BotKey, version: u32) -> Result<Value, Trouble> {
        let mut store = self.read_setup_store(bot);
        if !store.versions.iter().any(|v| v.version == version) {
            return Err(Trouble::new(
                "not_found",
                format!("Setup script version v{version} was not found."),
            ));
        }
        store.current_version = Some(version);
        self.write_setup_store(bot, &store)?;
        Ok(json!(store))
    }

    pub(crate) async fn setup_run(
        self: &Arc<Self>,
        bot: &BotKey,
        allowed_network_hosts: &[String],
    ) -> Result<Value, Trouble> {
        let mut store = self.read_setup_store(bot);
        let current = store
            .current_version
            .and_then(|ver| store.versions.iter().find(|v| v.version == ver).cloned())
            .or_else(|| store.versions.first().cloned())
            .ok_or_else(|| {
                Trouble::new(
                    "not_found",
                    "Save a setup script version first before running it in the Bot's computer.",
                )
            })?;
        let used = self.using(bot, allowed_network_hosts).await?;
        let run_id = crate::host::remote::remote_control::random_id("setup_");
        let with = json!({
            "run": run_id,
            "argv": ["/bin/sh", "-lc", current.script],
            "dir": "/home/bot/",
            "timeout_ms": 300_000,
        });
        let ran = used.ask("run", with, Duration::from_secs(330)).await?;
        let stdout = ran["stdout"].as_str().unwrap_or_default();
        let stderr = ran["stderr"].as_str().unwrap_or_default();
        let code = ran["code"].as_i64().unwrap_or(-1) as i32;
        let combined = if stderr.is_empty() {
            stdout.to_owned()
        } else if stdout.is_empty() {
            stderr.to_owned()
        } else {
            format!("{stdout}\n--- stderr ---\n{stderr}")
        };
        if let Some(entry) = store
            .versions
            .iter_mut()
            .find(|v| v.version == current.version)
        {
            entry.last_build_log = Some(combined);
            entry.last_exit_code = Some(code);
        }
        self.write_setup_store(bot, &store)?;
        Ok(json!(store))
    }

    fn refused_path(&self, bot: &BotKey) -> PathBuf {
        self.folder_of(bot).join("refused_requests.json")
    }

    fn persist_refused_events(
        &self,
        bot: &BotKey,
        incoming: &[RefusedRequest],
    ) -> Result<Vec<RefusedRequest>, Trouble> {
        let mut stored: Vec<RefusedRequest> = std::fs::read_to_string(self.refused_path(bot))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        if !incoming.is_empty() {
            for event in incoming {
                if !stored.iter().any(|old| {
                    old.at_ms == event.at_ms && old.host == event.host && old.port == event.port
                }) {
                    stored.push(event.clone());
                }
            }
            stored.sort_by(|a, b| b.at_ms.cmp(&a.at_ms));
            stored.truncate(200);
            private_folder(&self.folder_of(bot))?;
            let text = serde_json::to_string_pretty(&stored).map_err(Trouble::failed)?;
            write_whole(&self.refused_path(bot), &text).map_err(Trouble::failed)?;
        }
        Ok(stored)
    }

    fn broker_secrets_path(&self, bot: &BotKey) -> PathBuf {
        self.folder_of(bot).join("secret_broker.json")
    }

    fn read_broker_secrets(&self, bot: &BotKey) -> Vec<BrokeredSecretRule> {
        std::fs::read_to_string(self.broker_secrets_path(bot))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub(crate) fn egress_info(&self, bot: &BotKey) -> Value {
        let live_events = lock(&self.live)
            .get(&Owner::from(bot))
            .map(|live| live.door.refused_requests())
            .unwrap_or_default();
        let refused = self
            .persist_refused_events(bot, &live_events)
            .unwrap_or(live_events);
        let broker_secrets = self.read_broker_secrets(bot);
        json!({
            "refused": refused,
            "broker_secrets": broker_secrets,
        })
    }

    pub(crate) fn egress_clear(&self, bot: &BotKey) -> Result<(), Trouble> {
        if let Some(live) = lock(&self.live).get(&Owner::from(bot)) {
            live.door.clear_refused_requests();
        }
        match std::fs::remove_file(self.refused_path(bot)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(Trouble::failed(error))
            }
            _ => Ok(()),
        }
    }

    pub(crate) fn broker_secrets_set(
        &self,
        bot: &BotKey,
        rules: Vec<BrokeredSecretRule>,
        card_allowed_network_hosts: &[String],
    ) -> Result<Value, Trouble> {
        let mut clean = Vec::with_capacity(rules.len());
        for mut rule in rules {
            rule.secret_name = rule.secret_name.trim().to_owned();
            rule.header_name = rule.header_name.trim().to_owned();
            if rule.secret_name.is_empty() {
                return Err(Trouble::failed("Secret name is required."));
            }
            if rule.header_name.is_empty() {
                rule.header_name = "Authorization".to_owned();
            }
            rule.allowed_domains = rule
                .allowed_domains
                .into_iter()
                .map(|d| d.trim().to_ascii_lowercase())
                .filter(|d| !d.is_empty())
                .collect();
            if rule.allowed_domains.is_empty() {
                return Err(Trouble::failed(format!(
                    "Brokered secret {} must list at least one allowed domain.",
                    rule.secret_name
                )));
            }
            for domain in &rule.allowed_domains {
                if domain == "*" || domain == "*.*" || domain.contains('/') || domain.contains(':')
                {
                    return Err(Trouble::failed(format!(
                        "Brokered secret {} has invalid domain `{domain}`.",
                        rule.secret_name
                    )));
                }
                let bare = domain.trim_start_matches("*.");
                if let Some(why) = misty_core::files::sandbox::never_for_bots(bare) {
                    return Err(Trouble::failed(why));
                }
                if !Self::domain_covered_by_card(domain, card_allowed_network_hosts) {
                    return Err(Trouble::failed(format!(
                        "Domain `{domain}` for brokered secret {} is not permitted by this Bot's signed card allowed_network_hosts.",
                        rule.secret_name
                    )));
                }
            }
            clean.push(rule);
        }
        private_folder(&self.folder_of(bot))?;
        let text = serde_json::to_string_pretty(&clean).map_err(Trouble::failed)?;
        write_whole(&self.broker_secrets_path(bot), &text).map_err(Trouble::failed)?;
        Ok(json!({ "broker_secrets": clean }))
    }

    pub(crate) fn broker_rule_for_secret(
        &self,
        bot: &BotKey,
        secret_name: &str,
    ) -> Option<BrokeredSecretRule> {
        self.read_broker_secrets(bot)
            .into_iter()
            .find(|r| r.secret_name == secret_name)
    }

    pub(crate) fn record_broker_refusal(&self, bot: &BotKey, host: &str, port: u16, reason: &str) {
        let ev = RefusedRequest {
            host: host.to_owned(),
            port,
            rule: "secret_domain_not_allowed".to_owned(),
            reason: reason.to_owned(),
            at_ms: now_ms(),
        };
        let _ = self.persist_refused_events(bot, &[ev]);
    }

    /// Asks a computer that is on for something, without that counting as using it.
    pub(crate) async fn ask_quietly(
        &self,
        whose: &Owner,
        op: &str,
        mut with: Value,
        wait: Duration,
    ) -> Result<Value, Trouble> {
        let (live, helper) = self.running(whose)?;
        with["machine"] = json!(live.machine);
        let said = helper.ask(op, with, wait).await;
        if said.as_ref().is_err_and(|why| why.code == "gone") && helper.is_dead() {
            live.over.store(true, Ordering::SeqCst);
        }
        said
    }

    /// Brings back what changed there and puts in what changed here, without that counting as using the computer.
    pub(crate) async fn sync_quietly(&self, whose: &Owner, root: &Path) -> Result<Value, Trouble> {
        let (live, _) = self.running(whose)?;
        let before = *lock(&live.used);
        let used = self
            .if_on(whose, &[])
            .ok_or_else(|| Trouble::new("gone", "This Bot's computer isn't on."))?;
        let began = *lock(&live.used);
        let mut pulled = used.pull(root, &[]).await;
        if pulled.is_ok() {
            if let Err(why) = used.push(root, &[]).await {
                pulled = Err(why);
            }
        }
        // Unless someone really used it meanwhile.
        let only_this = *lock(&live.used) == began;
        drop(used);
        if only_this && live.busy.load(Ordering::SeqCst) == 0 {
            *lock(&live.used) = before;
        }
        pulled
    }

    /// Whether it has a disk here already, or the copy from when it last went to sleep.
    pub(crate) fn has_disk(&self, whose: &Owner) -> bool {
        self.disk_of(whose).exists() || self.folder_of(whose).join("sleep-snapshot").exists()
    }

    /// Where the recordings of chats' screens are, the only place their videos are ever played from.
    pub(crate) fn recordings(&self) -> Result<PathBuf, Trouble> {
        let folder = self.folder.join("recordings");
        private_folder(&folder)?;
        Ok(folder)
    }

    pub(crate) fn is_on(&self, whose: &Owner) -> bool {
        lock(&self.live)
            .get(whose)
            .is_some_and(|live| !live.over.load(Ordering::SeqCst))
    }

    pub(crate) fn is_idle(&self, whose: &Owner, after: Duration) -> bool {
        lock(&self.live)
            .get(whose)
            .is_some_and(|live| live.is_idle_for(after) && !live.is_taken())
    }

    /// Someone looked at it or typed in it, so it isn't idle.
    pub(crate) fn touch(&self, whose: &Owner) {
        if let Some(live) = lock(&self.live).get(whose) {
            live.touch();
        }
    }

    /// Says whether something the chat started goes on in it.
    pub(crate) fn holds(&self, whose: &Owner, holds: bool) {
        if let Some(live) = lock(&self.live).get(whose) {
            live.holds.store(holds, Ordering::SeqCst);
        }
    }

    /// The size a running computer really has.
    pub(crate) fn room_of(&self, whose: &Owner) -> Option<Room> {
        lock(&self.live).get(whose).map(|live| live.room)
    }

    /// Turns a computer off, whatever runs in it. Its disk stays.
    pub(crate) async fn turn_off(&self, whose: &Owner) -> Result<(), Trouble> {
        let _turn = self.turn.lock().await;
        self.stop_now(whose).await
    }

    /// When its disk was lost, once.
    pub(crate) fn was_lost(&self, whose: &Owner) -> bool {
        std::fs::remove_file(self.folder_of(whose).join("lost.json")).is_ok()
    }

    /// Asks the helper for something that isn't about one computer that is on.
    pub(crate) async fn ask_helper(
        &self,
        op: &str,
        with: Value,
        wait: Duration,
    ) -> Result<Value, Trouble> {
        self.helper().await?.ask(op, with, wait).await
    }

    /// Saves a computer's disk for others to start from. It is turned off for that.
    pub(crate) async fn save_disk(&self, whose: &Owner, disk: &str) -> Result<u64, Trouble> {
        let _turn = self.turn.lock().await;
        self.stop_now(whose).await?;
        let helper = self.helper_in_turn().await?;
        let with = json!({ "machine": whose.machine(), "disk": disk });
        let saved = helper.ask("save", with, Duration::from_secs(600)).await?;
        Ok(saved["bytes"].as_u64().unwrap_or(0))
    }

    fn running(&self, whose: impl Into<Owner>) -> Result<(Arc<Live>, Arc<Helper>), Trouble> {
        let bot = &whose.into();
        let off = || Trouble::new("gone", "This Bot's computer isn't on.");
        let live = lock(&self.live).get(bot).cloned().ok_or_else(off)?;
        let helper = lock(&self.helper).clone().ok_or_else(off)?;
        Ok((live, helper))
    }

    /// The screen as it is now. Watching never starts a computer and never keeps one on.
    pub(crate) async fn frame(&self, bot: impl Into<Owner>) -> Result<Value, Trouble> {
        let (live, helper) = self.running(bot)?;
        // Looking again later doesn't take over again.
        if !live.is_taken() {
            live.taken.store(false, Ordering::SeqCst);
        }
        *lock(&live.watched) = Instant::now();
        let with = json!({ "machine": live.machine });
        helper.ask("frame", with, Duration::from_secs(20)).await
    }

    /// Gives the mouse and keyboard to the owner, or back to the Bot.
    pub(crate) fn take_over(&self, bot: impl Into<Owner>, taken: bool) -> Result<(), Trouble> {
        let (live, _) = self.running(bot)?;
        *lock(&live.watched) = Instant::now();
        live.taken.store(taken, Ordering::SeqCst);
        live.touch();
        Ok(())
    }

    /// What the owner does on the screen. Only after taking over, or two would use one mouse.
    pub(crate) async fn owner_does(
        &self,
        bot: impl Into<Owner>,
        input: Value,
    ) -> Result<(), Trouble> {
        let (live, helper) = self.running(bot)?;
        if !live.is_taken() {
            return Err(Trouble::new("refused", "Take over first."));
        }
        live.touch();
        let with = json!({ "machine": live.machine, "input": input });
        helper
            .ask("owner", with, Duration::from_secs(20))
            .await
            .map(drop)
    }
}

/// Changes a folder's path wherever it stands in `words`, and leaves one that only begins the same.
fn moved(words: &str, from: &str, to: &str) -> String {
    if from.is_empty() {
        return words.to_owned();
    }
    let mut out = String::with_capacity(words.len());
    let mut rest = words;
    while let Some(at) = rest.find(from) {
        let after = &rest[at + from.len()..];
        let ends = !after
            .starts_with(|next: char| next.is_alphanumeric() || matches!(next, '-' | '_' | '.'));
        out.push_str(&rest[..at]);
        out.push_str(if ends { to } else { from });
        rest = after;
    }
    out.push_str(rest);
    out
}

/// What a command made that wasn't brought back, for the Bot to know.
fn left_out(pulled: &Value) -> Option<String> {
    let named = |name: &str| -> Vec<&str> {
        pulled[name]
            .as_array()
            .map(|all| all.iter().filter_map(Value::as_str).take(20).collect())
            .unwrap_or_default()
    };
    let mut note = String::new();
    let kept = named("kept");
    if !kept.is_empty() {
        note.push_str(&format!(
            "\nThese changed on both sides, and the job's own version was kept: {}\n",
            kept.join(", ")
        ));
    }
    let left: Vec<&str> = pulled["left_out"]
        .as_array()
        .map(|all| {
            all.iter()
                .filter_map(|part| part["path"].as_str())
                .take(20)
                .collect()
        })
        .unwrap_or_default();
    if !left.is_empty() {
        note.push_str(&format!(
            "\nThese stayed in the Bot's computer: {}\n",
            left.join(", ")
        ));
    }
    (!note.is_empty()).then_some(note)
}

/// Copies the engine's folder with its holes, without taking the space twice where the file system can share it.
fn copy_disks(from: &Path, to: &Path) -> Result<(), Trouble> {
    match std::fs::remove_dir_all(to) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            return Err(Trouble::failed(error))
        }
        _ => {}
    }
    let mut copy = std::process::Command::new("/bin/cp");
    if cfg!(target_os = "macos") {
        copy.args(["-c", "-R", "-p"]);
    } else {
        copy.args(["-a", "--sparse=always", "--reflink=auto"]);
    }
    let copied = copy
        .arg(from)
        .arg(to)
        .stdin(Stdio::null())
        .output()
        .map_err(Trouble::failed)?;
    if copied.status.success() {
        return Ok(());
    }
    let _ = std::fs::remove_dir_all(to);
    Err(Trouble::new(
        "cannot_start",
        format!(
            "Misty couldn't copy the Bots' disks before updating them, so they weren't opened: {}",
            String::from_utf8_lossy(&copied.stderr).trim()
        ),
    ))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct SetupScriptVersion {
    pub version: u32,
    pub repo: String,
    pub script: String,
    pub note: String,
    pub created_at_ms: u64,
    pub last_build_log: Option<String>,
    pub last_exit_code: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct SetupScriptStore {
    pub current_version: Option<u32>,
    pub versions: Vec<SetupScriptVersion>,
}

/// Domain-scoped secret injection rule for a Bot's computer. Stores ONLY names and domains; values stay sealed in the local vault.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct BrokeredSecretRule {
    pub secret_name: String,
    #[serde(alias = "env_var", default = "default_secret_header")]
    pub header_name: String,
    pub allowed_domains: Vec<String>,
}

fn default_secret_header() -> String {
    "Authorization".to_owned()
}

/// One Bot's computer, for code that isn't async.
#[derive(Clone)]
pub(crate) struct BotComputer {
    pub machines: Arc<Machines>,
    pub bot: BotKey,
    /// The hosts its card always lets it reach.
    pub hosts: Vec<String>,
}

impl std::fmt::Debug for BotComputer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BotComputer")
            .field("bot", &self.bot.bot_id)
            .finish_non_exhaustive()
    }
}

impl BotComputer {
    /// Waits for the command on the calling thread, which must not be one that runs async code.
    pub(crate) fn run(
        &self,
        command: &JobCommand<'_>,
        stopped: &AtomicBool,
    ) -> Result<Ran, Trouble> {
        self.machines
            .runtime
            .block_on(self.machines.run(&self.bot, &self.hosts, command, stopped))
    }

    pub(crate) async fn using(&self) -> Result<InUse, Trouble> {
        self.machines.using(&self.bot, &self.hosts).await
    }
}

#[cfg(all(test, unix))]
#[path = "bot_machine_live_tests.rs"]
mod live;

#[cfg(test)]
mod tests {
    use super::*;

    fn key(bot: &str) -> BotKey {
        BotKey {
            account: "account".into(),
            bot_id: bot.into(),
        }
    }

    #[test]
    fn every_bot_has_a_computer_with_a_name_the_helper_takes() {
        let name = key("bot_1").machine();
        let rest = name.strip_prefix("bot-").unwrap();
        assert_eq!(rest.len(), 16);
        assert!(rest.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_ne!(name, key("bot_2").machine());
        let other = BotKey {
            account: "accountb".into(),
            bot_id: "ot_1".into(),
        };
        assert_ne!(name, other.machine());
    }

    #[test]
    fn a_chats_computer_is_never_a_bots() {
        let chat = Owner::Chat {
            account: "account".into(),
            conversation: "bot_1".into(),
        };
        assert!(chat.machine().starts_with("chat-"));
        assert_ne!(chat.folder(), Owner::from(&key("bot_1")).folder());
        assert_eq!(Owner::from(&key("bot_1")).folder(), key("bot_1").short());
    }

    #[test]
    fn free_memory_is_read_from_what_a_mac_says() {
        let said = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free:            65536.\nPages active: 9.\nPages inactive:        65536.\nPages speculative:     0.\nPages purgeable:       0.\n";
        assert_eq!(free_of_vm_stat(said), 2048);
        assert_eq!((in_gb(2048), in_gb(2560)), ("2".into(), "2.5".into()));
    }

    #[test]
    fn an_answer_is_read_with_its_number() {
        assert_eq!(
            answer_of(r#"{"id":3,"ok":{"made":true}}"#),
            Some((3, Ok(json!({ "made": true }))))
        );
        assert_eq!(
            answer_of(r#"{"id":4,"error":{"code":"gone","message":"It stopped."}}"#),
            Some((4, Err(Trouble::new("gone", "It stopped."))))
        );
        assert_eq!(answer_of("not an answer"), None);
    }

    #[test]
    fn paths_are_told_the_way_each_side_knows_them() {
        let place = Place {
            here: "/private/var/job/repo".into(),
            given: "/var/job/repo".into(),
            there: "/home/bot/work/0123456789abcdef".into(),
            notes: String::new(),
        };
        assert_eq!(
            place.to_there("--config=/private/var/job/repo/a.json"),
            "--config=/home/bot/work/0123456789abcdef/a.json"
        );
        assert_eq!(
            place.to_there("/var/job/repo/b"),
            "/home/bot/work/0123456789abcdef/b"
        );
        assert_eq!(place.to_there("/var/job/repo2/b"), "/var/job/repo2/b");
        assert_eq!(
            place.to_here("error in /home/bot/work/0123456789abcdef/src/main.rs"),
            "error in /var/job/repo/src/main.rs"
        );
    }

    #[test]
    fn what_stayed_behind_is_said() {
        assert_eq!(
            left_out(&json!({ "brought": 3, "kept": [], "left_out": [] })),
            None
        );
        let note = left_out(&json!({ "kept": ["a.txt"], "left_out": [{ "path": "big.bin", "why": "it is too large" }] })).unwrap();
        assert!(note.contains("a.txt") && note.contains("big.bin"));
    }

    #[test]
    fn the_image_is_described_for_both_processors() {
        let image = Image::ours().unwrap();
        assert!(image.reference.starts_with("misty-bot:"));
        for processor in ["arm64", "x86_64"] {
            let file = &image.files[processor];
            // Until an image is published, both are empty together and the switch says so.
            assert_eq!(file.sha256.is_empty(), file.bytes == 0);
            assert!(file.url.is_empty() || file.url.starts_with("https://"));
        }
    }

    #[test]
    fn a_new_engine_never_opens_disks_without_a_copy() {
        let folder = tempfile::tempdir().unwrap();
        let engine = folder.path().join("engine");
        std::fs::create_dir_all(engine.join("sandboxes/bot-1")).unwrap();
        std::fs::write(engine.join("sandboxes/bot-1/disk"), "a disk").unwrap();
        std::fs::write(folder.path().join("engine-version"), "0.8.6").unwrap();
        std::fs::create_dir_all(folder.path().join("engine-0.8.5")).unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let machines = Machines::new(folder.path().to_path_buf(), runtime.handle().clone());
        runtime.block_on(machines.keep_old_disks()).unwrap();
        let kept = folder.path().join("engine-0.8.6/sandboxes/bot-1/disk");
        assert_eq!(std::fs::read_to_string(kept).unwrap(), "a disk");
        assert!(!folder.path().join("engine-0.8.5").exists());
        let version = std::fs::read_to_string(folder.path().join("engine-version")).unwrap();
        assert_eq!(version, ENGINE);
    }
}
