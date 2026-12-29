//! A Bot's own computer: a small, separate Linux computer on the owner's machine, for Bots whose owner turned it on.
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

use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, oneshot};

/// The Microsandbox version everything here was made for. Bots' disks are copied before another one opens them.
const ENGINE: &str = "0.8.7";
const IMAGE: &str = include_str!("../../../../vm/image/image.json");
/// A running computer keeps its memory until it stops, so there are never more than this at once.
const MOST_RUNNING: usize = 2;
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
use misty_core::files::sandbox::BotDoor;

/// Where no Bot's computer can run there is no door either.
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
    fn ours() -> Result<Self, Trouble> {
        serde_json::from_str(IMAGE).map_err(Trouble::failed)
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

struct Live {
    machine: String,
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
    fn reach(&self, hosts: &[String]) -> Result<(), Trouble> {
        self.live.leads_to(self.number, hosts)
    }

    async fn ask(&self, op: &str, mut with: Value, wait: Duration) -> Result<Value, Trouble> {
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
        let name = short_hash(&[&words]);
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
}

/// What a command that took too long ends with, the same as `timeout` in a shell.
const TOO_LONG: i32 = 124;

#[derive(Default)]
struct Getting {
    now: AtomicBool,
    got: AtomicU64,
    whole: AtomicU64,
}

/// Every Bot's own computer on this machine.
pub(crate) struct Machines {
    folder: PathBuf,
    runtime: tokio::runtime::Handle,
    live: Mutex<HashMap<BotKey, Arc<Live>>>,
    helper: Mutex<Option<Arc<Helper>>>,
    /// Starting, stopping and erasing go one at a time.
    turn: tokio::sync::Mutex<()>,
    image: tokio::sync::Mutex<()>,
    getting: Getting,
    starting: Mutex<HashSet<BotKey>>,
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
            helper: Mutex::default(),
            turn: tokio::sync::Mutex::default(),
            image: tokio::sync::Mutex::default(),
            getting: Getting::default(),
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

    fn folder_of(&self, bot: &BotKey) -> PathBuf {
        self.folder.join(bot.short())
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
        let idle: Vec<BotKey> = lock(&self.live)
            .iter()
            .filter(|(_, live)| live.is_idle_for(after))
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
    async fn stop_now(&self, bot: &BotKey) -> Result<(), Trouble> {
        let Some(live) = lock(&self.live).remove(bot) else {
            return Ok(());
        };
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

    /// Downloads and unpacks the image once. Everything a Bot's computer starts from is in it.
    async fn image(&self) -> Result<Image, Trouble> {
        let image = Image::ours()?;
        let marker = self.folder.join("image");
        let is_there = |image: &Image| {
            std::fs::read_to_string(&marker).is_ok_and(|was| was == image.reference)
        };
        if is_there(&image) {
            return Ok(image);
        }
        let _one = self.image.lock().await;
        if is_there(&image) {
            return Ok(image);
        }
        let Some(file) = image.file() else {
            return Err(Trouble::new(
                "unsupported",
                "The system for a Bot's computer isn't available for this version of Misty yet.",
            ));
        };
        private_folder(&self.folder)?;
        let archive = self
            .folder
            .join(format!("misty-bot-{}-{}.tar", image.version, processor()));
        if !self.is_the_image(&archive, file).await {
            self.getting.got.store(0, Ordering::SeqCst);
            self.getting.whole.store(file.bytes, Ordering::SeqCst);
            self.getting.now.store(true, Ordering::SeqCst);
            let got = self.download(file, &archive).await;
            self.getting.now.store(false, Ordering::SeqCst);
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

    async fn download(&self, file: &ImageFile, to: &Path) -> Result<(), Trouble> {
        let failed = |why: String| {
            Trouble::new(
                "cannot_start",
                format!("The system for a Bot's computer couldn't be downloaded: {why}"),
            )
        };
        if !file.url.starts_with("https://") {
            return Err(Trouble::new(
                "unsupported",
                "The system for a Bot's computer isn't available for this version of Misty yet.",
            ));
        }
        let client = crate::host::realtime::http_client()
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
            self.getting.got.store(got, Ordering::SeqCst);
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

    /// The Bot's computer, started when it isn't on. `hosts` are what the Bot's card always lets it reach.
    pub(crate) async fn using(
        self: &Arc<Self>,
        bot: &BotKey,
        hosts: &[String],
    ) -> Result<InUse, Trouble> {
        let stops = self.stops.load(Ordering::SeqCst);
        if let Some(why) = cannot_run_here() {
            return Err(Trouble::new("unsupported", why));
        }
        // Both go on when the call that waits for them is given up, or something half started would be left.
        let this = Arc::clone(self);
        let image = tokio::spawn(async move { this.image().await })
            .await
            .map_err(Trouble::failed)??;
        let image = Arc::new(image);
        let until = Instant::now() + WAIT_FOR_ROOM;
        loop {
            let (this, bot, hosts, image) = (
                Arc::clone(self),
                bot.clone(),
                hosts.to_vec(),
                Arc::clone(&image),
            );
            let opened = tokio::spawn(async move { this.open(&bot, &hosts, &image, stops).await });
            if let Some(used) = opened.await.map_err(Trouble::failed)?? {
                return Ok(used);
            }
            if Instant::now() > until {
                return Err(Trouble::new(
                    "cannot_start",
                    "Two other Bots are working on their computers, and this one can't run a third.",
                ));
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    /// Nothing when there is no room yet.
    async fn open(
        &self,
        bot: &BotKey,
        hosts: &[String],
        image: &Image,
        stops: u64,
    ) -> Result<Option<InUse>, Trouble> {
        let _turn = self.turn.lock().await;
        if self.stops.load(Ordering::SeqCst) != stops {
            return Err(Trouble::stopped());
        }
        let helper = self.helper_in_turn().await?;
        let known = lock(&self.live).get(bot).cloned();
        if let Some(live) = known {
            if !live.over.load(Ordering::SeqCst) {
                return InUse::new(live, helper, hosts).map(Some);
            }
            lock(&self.live).remove(bot);
        }
        self.make_room().await?;
        if lock(&self.live).len() >= MOST_RUNNING {
            return Ok(None);
        }
        lock(&self.starting).insert(bot.clone());
        let started = self.start(bot, image, &helper).await;
        lock(&self.starting).remove(bot);
        InUse::new(started?, helper, hosts).map(Some)
    }

    /// Only with `turn` held.
    async fn make_room(&self) -> Result<(), Trouble> {
        let mut idle: Vec<(Instant, BotKey)> = {
            let live = lock(&self.live);
            if live.len() < MOST_RUNNING {
                return Ok(());
            }
            let idle = live
                .iter()
                .filter(|(_, live)| live.is_idle_for(MAKES_ROOM) && !live.is_taken());
            idle.map(|(bot, live)| (*lock(&live.used), bot.clone()))
                .collect()
        };
        idle.sort_by_key(|(used, _)| *used);
        match idle.into_iter().next() {
            Some((_, bot)) => self.stop_now(&bot).await,
            None => Ok(()),
        }
    }

    /// Only with `turn` held.
    async fn start(
        &self,
        bot: &BotKey,
        image: &Image,
        helper: &Arc<Helper>,
    ) -> Result<Arc<Live>, Trouble> {
        let folder = self.folder_of(bot);
        private_folder(&folder)?;
        private_folder(&folder.join("sync"))?;
        let about = json!({ "account": bot.account, "bot_id": bot.bot_id }).to_string();
        write_whole(&folder.join("bot.json"), &about).map_err(Trouble::failed)?;
        let socket = folder.join("door.sock");
        let door = BotDoor::open(&socket).map_err(|why| Trouble::new("cannot_start", why))?;
        std::fs::write(self.marker(), "").map_err(Trouble::failed)?;
        let with = json!({
            "machine": bot.machine(),
            "image": image.reference,
            "door": socket.to_string_lossy(),
            "cpus": CPUS,
            "memory_mib": MEMORY_MIB,
            "disk_mib": DISK_MIB,
        });
        let started = helper.ask("start", with, Duration::from_secs(180)).await?;
        if started["made"] == json!(true) {
            // What is remembered is about a disk that is gone.
            std::fs::remove_dir_all(folder.join("sync")).map_err(Trouble::failed)?;
            private_folder(&folder.join("sync"))?;
        }
        let live = Arc::new(Live {
            machine: bot.machine(),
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
        self.forget_old_jobs(&live, helper).await;
        Ok(live)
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
        bot: &BotKey,
        always_hosts: &[String],
        command: &JobCommand<'_>,
        stopped: &AtomicBool,
    ) -> Result<Ran, Trouble> {
        let stops = self.stops.load(Ordering::SeqCst);
        let over = || stopped.load(Ordering::SeqCst) || self.stops.load(Ordering::SeqCst) != stops;
        let mut used = self.using(bot, always_hosts).await?;
        let mut pushed = used.push(command.root, command.always).await;
        // It may have ended since it was last used. Nothing was started in it yet.
        if pushed.as_ref().is_err_and(|why| why.code == "gone") && !over() {
            self.forget(bot, &used);
            drop(used);
            used = self.using(bot, always_hosts).await?;
            pushed = used.push(command.root, command.always).await;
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
        let argv: Vec<String> = command
            .argv
            .iter()
            .map(|word| place.to_there(word))
            .collect();
        let run = crate::host::remote_control::random_id("run_");
        let with = json!({
            "run": run,
            "argv": argv,
            "dir": dir,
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
        let pulled = used.pull(command.root, command.always).await;
        if ran["stopped"] == json!(true) || over() {
            return Err(Trouble::stopped());
        }
        let pulled = pulled.map_err(|why| {
            Trouble::new(
                "unsure",
                format!("The command ran, but its changes couldn't be brought back: {why}"),
            )
        })?;
        let words = |name: &str| place.to_here(ran[name].as_str().unwrap_or_default());
        let mut stderr = words("stderr");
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
        })
    }

    /// The Bot's computer when it is on. This never starts one.
    pub(crate) fn if_on(&self, bot: &BotKey, hosts: &[String]) -> Option<InUse> {
        let live = lock(&self.live).get(bot).cloned()?;
        let helper = lock(&self.helper).clone()?;
        InUse::new(live, helper, hosts).ok()
    }

    /// Lets go of a computer that isn't running any more, unless another one has taken its place.
    fn forget(&self, bot: &BotKey, used: &InUse) {
        let mut live = lock(&self.live);
        if live
            .get(bot)
            .is_some_and(|known| Arc::ptr_eq(known, &used.live))
        {
            live.remove(bot);
        }
    }

    /// Ends everything in every Bot's computer, and the computers too.
    pub(crate) async fn stop_all(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
        let _turn = self.turn.lock().await;
        let all: Vec<BotKey> = lock(&self.live).keys().cloned().collect();
        for bot in all {
            if let Err(why) = self.stop_now(&bot).await {
                tracing::warn!(%why, "a Bot's computer didn't stop");
            }
        }
    }

    /// Erases a Bot's computer. The next job starts with a new one.
    pub(crate) async fn reset(&self, bot: &BotKey) -> Result<(), Trouble> {
        let folder = self.folder_of(bot);
        let _turn = self.turn.lock().await;
        let busy = lock(&self.live)
            .get(bot)
            .is_some_and(|live| live.busy.load(Ordering::SeqCst) > 0);
        if busy {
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
            if let Err(why) = this.image().await {
                tracing::warn!(%why, "the system for Bots' computers isn't ready yet");
            }
        });
    }

    /// What the Bot's settings show.
    pub(crate) async fn state(&self, bot: &BotKey) -> Value {
        let image = Image::ours().ok();
        let file = image.as_ref().and_then(Image::file);
        let reason = cannot_run_here().or_else(|| {
            file.is_none().then(|| {
                "The system for a Bot's computer isn't available for this version of Misty yet."
                    .to_owned()
            })
        });
        let disk = self.engine().join("sandboxes").join(bot.machine());
        let bytes = tokio::task::spawn_blocking(move || disk_use(&disk))
            .await
            .unwrap_or(0);
        let live = lock(&self.live).get(bot).cloned();
        let state = if live.is_some() {
            "running"
        } else if lock(&self.starting).contains(bot) {
            "starting"
        } else if self.getting.now.load(Ordering::SeqCst) {
            "getting"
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
            "got_bytes": self.getting.got.load(Ordering::SeqCst),
            "download_bytes": file.map_or(0, |file| file.bytes),
            "taken_over": live.is_some_and(|live| live.is_taken()),
        })
    }

    fn running(&self, bot: &BotKey) -> Result<(Arc<Live>, Arc<Helper>), Trouble> {
        let off = || Trouble::new("gone", "This Bot's computer isn't on.");
        let live = lock(&self.live).get(bot).cloned().ok_or_else(off)?;
        let helper = lock(&self.helper).clone().ok_or_else(off)?;
        Ok((live, helper))
    }

    /// The screen as it is now. Watching never starts a computer and never keeps one on.
    pub(crate) async fn frame(&self, bot: &BotKey) -> Result<Value, Trouble> {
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
    pub(crate) fn take_over(&self, bot: &BotKey, taken: bool) -> Result<(), Trouble> {
        let (live, _) = self.running(bot)?;
        *lock(&live.watched) = Instant::now();
        live.taken.store(taken, Ordering::SeqCst);
        live.touch();
        Ok(())
    }

    /// What the owner does on the screen. Only after taking over, or two would use one mouse.
    pub(crate) async fn owner_does(&self, bot: &BotKey, input: Value) -> Result<(), Trouble> {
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
