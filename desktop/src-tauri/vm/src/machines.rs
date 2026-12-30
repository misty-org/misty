//! The machines themselves: made from Misty's image, one for each Bot or Build chat, with no network but Misty's door.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use microsandbox::sandbox::{PullPolicy, SandboxStatus};
use microsandbox::{Checkpoint, ExecEvent, Image, MicrosandboxError, Sandbox};
use serde_json::json;
use tokio::sync::{Notify, OwnedRwLockReadGuard, RwLock};

use crate::desktop::Desktop;
use crate::files;
use crate::wire::{Answer, Ask, Run, Start, Trouble};
use crate::work::{self, Work};

/// The port in the machine's private channel that Misty's door is on.
const DOOR_PORT: u32 = 3128;
/// How much of what a command says is kept, from its start and from its end.
const MOST_KEPT: usize = 512 * 1024;
const DESKTOP_WAIT: Duration = Duration::from_secs(60);
const STOP_WAIT: Duration = Duration::from_secs(15);

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Machine {
    pub name: String,
    pub sandbox: Sandbox,
    pub desktop: Desktop,
    /// Copying in and out of one machine goes one at a time.
    pub copies: tokio::sync::Mutex<()>,
    /// What a chat keeps running in it. A Bot's stays empty: its commands end when they are over.
    pub work: Work,
    /// Whether it was turned off. Asking a sandbox for anything turns it on again, so nothing asks after this.
    over: AtomicBool,
    /// Held by everything that asks it for something.
    uses: Arc<RwLock<()>>,
}

impl Machine {
    /// Turns it off, and makes sure that nothing that was already on its way turned it on again.
    async fn end(&self) -> Result<(), Trouble> {
        self.over.store(true, Ordering::SeqCst);
        let _ = tokio::time::timeout(Duration::from_secs(5), self.uses.write()).await;
        halt(&self.sandbox).await?;
        let _ = tokio::time::timeout(Duration::from_secs(15), self.uses.write()).await;
        if is_running(&self.sandbox).await {
            halt(&self.sandbox).await?;
        }
        Ok(())
    }
}

/// A machine that is on, and that is being used.
struct Used {
    machine: Arc<Machine>,
    _use: OwnedRwLockReadGuard<()>,
}

struct Running {
    stop: Notify,
    asked: AtomicBool,
}

#[derive(Default)]
pub struct Machines {
    up: Mutex<HashMap<String, Arc<Machine>>>,
    runs: Mutex<HashMap<String, Arc<Running>>>,
    /// Starting, stopping and erasing go one at a time.
    turn: tokio::sync::Mutex<()>,
    closing: AtomicBool,
}

/// Only names that misty-agents makes. A machine's name is also the name of its folder.
fn is_name(name: &str) -> bool {
    ["bot-", "chat-", "setup-"]
        .iter()
        .filter_map(|kind| name.strip_prefix(kind))
        .any(|rest| {
            (8..=40).contains(&rest.len()) && rest.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
}

/// A saved disk's name is a file's name too.
fn is_disk(name: &str) -> bool {
    name.strip_prefix("disk-").is_some_and(|rest| {
        (8..=60).contains(&rest.len())
            && rest
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
    })
}

/// A chat's commands share one room that stays, and a Bot's each get one of their own.
fn is_for_work(name: &str) -> bool {
    !name.starts_with("bot-")
}

impl Machines {
    pub async fn answer(&self, ask: Ask) -> Answer {
        match ask {
            Ask::Hello => hello(),
            Ask::Sweep => self.sweep().await,
            Ask::Load { archive, image } => load(Path::new(&archive), &image).await,
            Ask::Start(start) => self.start(start).await,
            Ask::Run(run) => self.run(run).await,
            Ask::Cancel { run } => {
                let found = lock(&self.runs).get(&run).cloned();
                if let Some(running) = &found {
                    running.asked.store(true, Ordering::SeqCst);
                    running.stop.notify_one();
                }
                Ok(json!({ "found": found.is_some() }))
            }
            Ask::Push(sync) => {
                let Used { machine, _use } = self.machine(&sync.machine).await?;
                let _turn = machine.copies.lock().await;
                files::push(&machine, &sync).await
            }
            Ask::Pull(sync) => {
                let Used { machine, _use } = self.machine(&sync.machine).await?;
                let _turn = machine.copies.lock().await;
                files::pull(&machine, &sync).await
            }
            Ask::Screen { machine, act } => {
                let Used { machine, _use } = self.machine(&machine).await?;
                machine.desktop.act(&machine.sandbox, act).await
            }
            Ask::Frame { machine } => {
                let Used { machine, _use } = self.machine(&machine).await?;
                machine.desktop.frame(&machine.sandbox).await
            }
            Ask::Owner { machine, input } => {
                let Used { machine, _use } = self.machine(&machine).await?;
                machine.desktop.owner(&machine.sandbox, input).await
            }
            Ask::Spawn(spawn) => {
                let Used { machine, _use } = self.machine(&spawn.machine).await?;
                for_work(&machine)?;
                work::spawn(&machine, spawn).await
            }
            Ask::Read {
                run,
                offset,
                wait_ms,
            } => {
                let machine = self.with_run(&run)?;
                machine.work.read(&run, offset, wait_ms).await
            }
            Ask::Write { run, data } => self.with_run(&run)?.work.write(&run, &data).await,
            Ask::Resize { run, cols, rows } => {
                self.with_run(&run)?.work.resize(&run, cols, rows).await
            }
            Ask::Kill { run } => self.with_run(&run)?.work.kill(&run).await,
            Ask::Ports { machine } => {
                let Used { machine, _use } = self.machine(&machine).await?;
                for_work(&machine)?;
                work::ports(&machine).await
            }
            Ask::Forward { machine, port } => {
                let Used { machine, _use } = self.machine(&machine).await?;
                for_work(&machine)?;
                work::forward(&machine, port).await
            }
            Ask::Unforward { machine, port } => {
                let Used { machine, _use } = self.machine(&machine).await?;
                machine.work.unforward(port).await
            }
            Ask::Usage { machine } => {
                let Used { machine, _use } = self.machine(&machine).await?;
                work::usage(&machine).await
            }
            Ask::Record { machine, name, to } => {
                let Used { machine, _use } = self.machine(&machine).await?;
                for_work(&machine)?;
                match to {
                    None => work::record(&machine, &name).await,
                    Some(to) => work::end_record(&machine, &name, Path::new(&to)).await,
                }
            }
            Ask::Clear { machine, to } => {
                let Used { machine, _use } = self.machine(&machine).await?;
                for_work(&machine)?;
                let _turn = machine.copies.lock().await;
                work::clear(&machine, &to).await
            }
            Ask::Save { machine, disk } => self.save(&machine, &disk).await,
            Ask::Unsave { disk } => {
                if !is_disk(&disk) {
                    return Err(Trouble::new("unknown", "This isn't the name of a disk."));
                }
                let _turn = self.turn.lock().await;
                match Checkpoint::remove_by_reference(&disk, true).await {
                    Ok(()) => Ok(json!({ "erased": true })),
                    // One that is gone already is what was asked for.
                    Err(_) if Checkpoint::get(&disk).await.is_err() => {
                        Ok(json!({ "erased": false }))
                    }
                    Err(error) => Err(Trouble::failed(error)),
                }
            }
            Ask::Stop { machine } => self.stop(&machine).await,
            Ask::Reset { machine } => self.reset(&machine).await,
        }
    }

    async fn machine(&self, name: &str) -> Result<Used, Trouble> {
        let found = lock(&self.up).get(name).cloned();
        let machine = found.ok_or_else(Trouble::gone)?;
        let used = Arc::clone(&machine.uses).read_owned().await;
        if machine.over.load(Ordering::SeqCst) {
            return Err(Trouble::gone());
        }
        // One that broke would be turned on again without its door and its desktop.
        if !is_running(&machine.sandbox).await {
            self.lost(&machine);
            return Err(Trouble::gone());
        }
        Ok(Used {
            machine,
            _use: used,
        })
    }

    /// The machine a spawned command runs in. Asking about one never turns a machine on.
    fn with_run(&self, run: &str) -> Result<Arc<Machine>, Trouble> {
        lock(&self.up)
            .values()
            .find(|machine| machine.work.has(run))
            .cloned()
            .ok_or_else(|| Trouble::new("gone", "This isn't running any more."))
    }

    /// Saves a machine's disk. It is off meanwhile, so nothing in it is halfway through writing.
    async fn save(&self, name: &str, disk: &str) -> Answer {
        if !is_name(name) || !is_disk(disk) {
            return Err(Trouble::new("unknown", "This isn't the name of a machine."));
        }
        let _turn = self.turn.lock().await;
        let up = lock(&self.up).remove(name);
        if let Some(machine) = up {
            machine.end().await?;
        }
        let saved = Checkpoint::builder(disk)
            .from_sandbox(name)
            .create()
            .await
            .map_err(Trouble::failed)?;
        Ok(json!({ "bytes": saved.size_bytes().unwrap_or(0) }))
    }

    /// Forgets a machine that isn't running any more, unless another one has its name by now.
    fn lost(&self, machine: &Arc<Machine>) {
        machine.over.store(true, Ordering::SeqCst);
        let mut up = lock(&self.up);
        if up
            .get(&machine.name)
            .is_some_and(|known| Arc::ptr_eq(known, machine))
        {
            up.remove(&machine.name);
        }
    }

    async fn start(&self, asked: Start) -> Answer {
        if !is_name(&asked.machine) {
            return Err(Trouble::new("unknown", "This isn't the name of a machine."));
        }
        let _turn = self.turn.lock().await;
        if self.closing.load(Ordering::SeqCst) {
            return Err(Trouble::gone());
        }
        let known = lock(&self.up).get(&asked.machine).cloned();
        if let Some(machine) = known {
            if is_running(&machine.sandbox).await {
                return Ok(json!({ "made": false, "ms": 0 }));
            }
            self.lost(&machine);
        }
        let began = Instant::now();
        let (sandbox, made) = match Sandbox::get(&asked.machine).await {
            Ok(found) => {
                // One that an earlier run left on has a door that leads nowhere now.
                if is_running(&found).await {
                    halt(&found).await?;
                }
                if asked.resize {
                    resize(&found, &asked).await?;
                }
                let sandbox = Sandbox::start_detached(&asked.machine)
                    .await
                    .map_err(cannot_start)?;
                (sandbox, false)
            }
            Err(MicrosandboxError::SandboxNotFound(_)) if asked.from.is_some() => {
                (from_disk(&asked).await?, true)
            }
            Err(MicrosandboxError::SandboxNotFound(_)) => {
                let sandbox = Sandbox::builder(&asked.machine)
                    .image(asked.image.as_str())
                    .pull_policy(PullPolicy::Never)
                    .cpus(asked.cpus)
                    .memory(asked.memory_mib)
                    .root_disk(asked.disk_mib)
                    .vsock(&asked.door, DOOR_PORT)
                    // Rules about addresses still let a connection open. Without a network card there is none.
                    .disable_network()
                    .create_detached()
                    .await
                    .map_err(cannot_start)?;
                (sandbox, true)
            }
            Err(error) => return Err(cannot_start(error)),
        };
        let opened = match open_desktop(&sandbox).await {
            Ok(()) if is_for_work(&asked.machine) => work::open_room(&sandbox).await,
            opened => opened,
        };
        if let Err(trouble) = opened {
            let _ = halt(&sandbox).await;
            if made {
                // The next start has to make it again, and say so.
                let _ = Sandbox::remove(&asked.machine).await;
            }
            return Err(trouble);
        }
        let machine = Machine {
            name: asked.machine.clone(),
            sandbox,
            desktop: Desktop::default(),
            copies: tokio::sync::Mutex::new(()),
            work: Work::default(),
            over: AtomicBool::new(false),
            uses: Arc::default(),
        };
        lock(&self.up).insert(asked.machine, Arc::new(machine));
        Ok(json!({ "made": made, "ms": began.elapsed().as_millis() as u64 }))
    }

    async fn run(&self, asked: Run) -> Answer {
        let Used { machine, _use } = self.machine(&asked.machine).await?;
        if asked.argv.is_empty() || !asked.dir.starts_with("/home/bot/") {
            return Err(Trouble::new("unknown", "There is no command to run."));
        }
        let running = Arc::new(Running {
            stop: Notify::new(),
            asked: AtomicBool::new(false),
        });
        lock(&self.runs).insert(asked.run.clone(), Arc::clone(&running));
        let answer = ran(&machine, &asked, &running).await;
        lock(&self.runs).remove(&asked.run);
        // A machine that broke under the command isn't a command that failed.
        if answer.is_err() && !is_running(&machine.sandbox).await {
            self.lost(&machine);
            return Err(Trouble::gone());
        }
        answer
    }

    async fn stop(&self, name: &str) -> Answer {
        let _turn = self.turn.lock().await;
        let up = lock(&self.up).remove(name);
        let Some(machine) = up else {
            return Ok(json!({ "stopped": false }));
        };
        machine.end().await?;
        Ok(json!({ "stopped": true }))
    }

    async fn reset(&self, name: &str) -> Answer {
        if !is_name(name) {
            return Err(Trouble::new("unknown", "This isn't the name of a machine."));
        }
        let _turn = self.turn.lock().await;
        let up = lock(&self.up).remove(name);
        if let Some(machine) = up {
            machine.end().await?;
        }
        match Sandbox::get(name).await {
            Ok(found) => {
                if is_running(&found).await {
                    halt(&found).await?;
                }
                Sandbox::remove(name).await.map_err(Trouble::failed)?;
                Ok(json!({ "erased": true }))
            }
            Err(MicrosandboxError::SandboxNotFound(_)) => Ok(json!({ "erased": false })),
            Err(error) => Err(Trouble::failed(error)),
        }
    }

    async fn sweep(&self) -> Answer {
        let _turn = self.turn.lock().await;
        let mut stopped = 0;
        let mut after: Option<String> = None;
        loop {
            let from = after.take();
            let page = Sandbox::list_with(|list| match from {
                Some(cursor) => list.cursor(cursor),
                None => list,
            })
            .await
            .map_err(Trouble::failed)?;
            for sandbox in &page.sandboxes {
                let ours = lock(&self.up).contains_key(sandbox.name());
                if !ours && is_running(sandbox).await {
                    halt(sandbox).await?;
                    stopped += 1;
                }
            }
            match page.next_cursor {
                Some(cursor) => after = Some(cursor),
                None => break,
            }
        }
        Ok(json!({ "stopped": stopped }))
    }

    /// Stops everything. Nothing starts any more.
    pub async fn close(&self) {
        self.closing.store(true, Ordering::SeqCst);
        for running in lock(&self.runs).values() {
            running.asked.store(true, Ordering::SeqCst);
            running.stop.notify_one();
        }
        let _turn = self.turn.lock().await;
        let up: Vec<_> = lock(&self.up).drain().map(|(_, machine)| machine).collect();
        for machine in up {
            if let Err(trouble) = machine.end().await {
                eprintln!("{} didn't stop: {}", machine.name, trouble.message);
            }
        }
    }
}

fn hello() -> Answer {
    microsandbox::config::resolve_msb_path().map_err(cannot_start)?;
    microsandbox::config::resolve_libkrunfw_path().map_err(cannot_start)?;
    #[cfg(target_os = "linux")]
    {
        // Being there isn't enough: often only a group may open it.
        if let Err(error) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/kvm")
        {
            return Err(Trouble::new(
                "unsupported",
                format!("This computer's virtual machines (/dev/kvm) can't be used: {error}."),
            ));
        }
    }
    Ok(json!({ "engine": "0.8.7" }))
}

async fn load(archive: &Path, image: &str) -> Answer {
    if Image::get(image).await.is_ok() {
        return Ok(json!({ "loaded": false }));
    }
    Image::load(archive, vec![image.to_owned()])
        .await
        .map_err(Trouble::failed)?;
    Ok(json!({ "loaded": true }))
}

/// Only a chat's machine keeps things running. A Bot's commands end with their room.
fn for_work(machine: &Machine) -> Result<(), Trouble> {
    if is_for_work(&machine.name) {
        return Ok(());
    }
    Err(Trouble::new("unknown", "A Bot's computer doesn't do this."))
}

/// Gives a machine that is off another size. A disk only ever grows.
async fn resize(sandbox: &Sandbox, asked: &Start) -> Result<(), Trouble> {
    sandbox
        .modify()
        .cpus(asked.cpus)
        .memory(asked.memory_mib)
        .root_disk_size(asked.disk_mib)
        .next_start()
        .apply()
        .await
        .map(drop)
        .map_err(cannot_start)
}

/// Makes a machine from a saved disk, with a door of its own and no network.
async fn from_disk(asked: &Start) -> Result<Sandbox, Trouble> {
    let disk = asked.from.as_deref().unwrap_or_default();
    if !is_disk(disk) {
        return Err(Trouble::new("unknown", "This isn't the name of a disk."));
    }
    let made = Sandbox::restore(disk)
        .name(&asked.machine)
        .cpus(asked.cpus)
        .memory(asked.memory_mib)
        .max_cpus(asked.cpus)
        .max_memory(asked.memory_mib)
        .pull_policy(PullPolicy::Never)
        .vsock(&asked.door, DOOR_PORT)
        .disable_network()
        .restore()
        .await
        .map_err(cannot_start)?;
    if !asked.resize {
        return Ok(made);
    }
    // Its disk has the size of the machine it was saved from until it is off.
    let grown = async {
        halt(&made).await?;
        resize(&made, asked).await?;
        Sandbox::start_detached(&asked.machine)
            .await
            .map_err(cannot_start)
    };
    let grown = grown.await;
    if grown.is_err() {
        let _ = halt(&made).await;
        let _ = Sandbox::remove(&asked.machine).await;
    }
    grown
}

fn cannot_start(error: MicrosandboxError) -> Trouble {
    Trouble::new("cannot_start", error.to_string())
}

async fn is_running(sandbox: &Sandbox) -> bool {
    matches!(sandbox.status().await, Ok(SandboxStatus::Running))
}

/// Asks it to stop, and ends it when it doesn't.
async fn halt(sandbox: &Sandbox) -> Result<(), Trouble> {
    if sandbox.stop_with_timeout(STOP_WAIT).await.is_ok() {
        return Ok(());
    }
    match sandbox.kill().await {
        Ok(()) => Ok(()),
        Err(_) if !is_running(sandbox).await => Ok(()),
        Err(error) => Err(Trouble::failed(error)),
    }
}

async fn open_desktop(sandbox: &Sandbox) -> Result<(), Trouble> {
    let made = sandbox
        .exec(
            "/bin/sh",
            [
                "-c",
                "install -d -o bot -g bot -m 700 /run/bot && install -d -m 1777 /tmp/.X11-unix && rm -f /run/bot/ready",
            ],
        )
        .await
        .map_err(Trouble::failed)?;
    if !made.status().success {
        return Err(Trouble::new(
            "cannot_start",
            "This Bot's computer started, but its desktop couldn't be prepared.",
        ));
    }
    let mut desktop = sandbox
        .exec_stream_with("/usr/local/lib/misty/start-desktop", |run| run.user("bot"))
        .await
        .map_err(Trouble::failed)?;
    // It runs as long as the machine. What it says is read away, or it would wait for a reader.
    tokio::spawn(async move { while desktop.recv().await.is_some() {} });
    let until = Instant::now() + DESKTOP_WAIT;
    loop {
        let ready = sandbox
            .exec("/usr/bin/test", ["-e", "/run/bot/ready"])
            .await;
        if ready.is_ok_and(|said| said.status().success) {
            return Ok(());
        }
        if Instant::now() > until {
            return Err(Trouble::new(
                "cannot_start",
                "This Bot's computer started, but its desktop didn't.",
            ));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The start and the end of what a command says. What is between them is counted.
#[derive(Default)]
struct Kept {
    start: Vec<u8>,
    end: Vec<u8>,
    left_out: usize,
}

impl Kept {
    fn add(&mut self, mut part: &[u8]) {
        let room = MOST_KEPT.saturating_sub(self.start.len()).min(part.len());
        self.start.extend_from_slice(&part[..room]);
        part = &part[room..];
        self.end.extend_from_slice(part);
        // Cutting only now and then keeps a long output from being moved with every line.
        if self.end.len() > MOST_KEPT * 2 {
            self.cut();
        }
    }

    fn cut(&mut self) {
        let over = self.end.len().saturating_sub(MOST_KEPT);
        self.end.drain(..over);
        self.left_out += over;
    }

    fn words(mut self) -> String {
        self.cut();
        let mut words = String::from_utf8_lossy(&self.start).into_owned();
        if self.left_out > 0 {
            words.push_str(&format!("\n[{} bytes left out]\n", self.left_out));
        }
        words.push_str(&String::from_utf8_lossy(&self.end));
        words
    }
}

const NOT_ENDED: u8 = 0;
const STOPPED: u8 = 1;
const TOO_LONG: u8 = 2;

async fn ran(machine: &Machine, asked: &Run, running: &Arc<Running>) -> Answer {
    let began = Instant::now();
    let for_work = is_for_work(&machine.name);
    // What ran out of memory before this command isn't its fault.
    let ran_out_before = if for_work { work::ran_out(machine).await } else { 0 };
    let tool = if for_work {
        "/usr/local/lib/misty/chat-run"
    } else {
        "/usr/local/lib/misty/run"
    };
    let mut args = vec![asked.dir.clone()];
    args.extend(asked.argv.iter().cloned());
    let env = asked.env.clone();
    // It starts as root only to put the command in a room of its own. The command itself is the Bot's user.
    let mut command = machine
        .sandbox
        .exec_stream_with(tool, |run| {
            run.args(args).envs(env).user("root").stdin_null()
        })
        .await
        .map_err(Trouble::failed)?;

    let ended_by = Arc::new(AtomicU8::new(NOT_ENDED));
    let watch = {
        let (control, running, ended_by) = (
            command.control(),
            Arc::clone(running),
            Arc::clone(&ended_by),
        );
        let longest = Duration::from_millis(asked.timeout_ms);
        tokio::spawn(async move {
            let why = tokio::select! {
                _ = running.stop.notified() => STOPPED,
                _ = tokio::time::sleep(longest) => TOO_LONG,
            };
            ended_by.store(why, Ordering::SeqCst);
            // Its room ends with it, and with the room everything the command started.
            let _ = control.kill().await;
            tokio::time::sleep(Duration::from_secs(10)).await;
        })
    };

    let (mut out, mut err) = (Kept::default(), Kept::default());
    let (mut code, mut why_not) = (None, None);
    loop {
        // Nothing may wait for a command that was ended and still doesn't say so.
        let event = if watch.is_finished() {
            None
        } else {
            match tokio::time::timeout(Duration::from_secs(1), command.recv()).await {
                Ok(event) => event,
                Err(_) => continue,
            }
        };
        match event {
            Some(ExecEvent::Stdout(part)) => out.add(&part),
            Some(ExecEvent::Stderr(part)) => err.add(&part),
            Some(ExecEvent::Exited { code: exited }) => code = Some(exited),
            Some(ExecEvent::Failed(failed)) => why_not = Some(format!("{failed:?}")),
            Some(_) => {}
            None => break,
        }
    }
    watch.abort();
    let ended_by = ended_by.load(Ordering::SeqCst);
    if let Some(why) = why_not {
        return Err(Trouble::failed(why));
    }
    if code.is_none() && ended_by == NOT_ENDED {
        return Err(Trouble::new(
            "unsure",
            "The command ended without saying how. Nobody knows how far it came.",
        ));
    }
    let out_of_memory = for_work && work::ran_out(machine).await > ran_out_before;
    Ok(json!({
        "code": if ended_by == NOT_ENDED { code } else { None },
        "out_of_memory": out_of_memory,
        "stopped": ended_by == STOPPED || running.asked.load(Ordering::SeqCst),
        "too_long": ended_by == TOO_LONG,
        "stdout": out.words(),
        "stderr": err.words(),
        "ms": began.elapsed().as_millis() as u64,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_bots_name_names_a_machine() {
        assert!(is_name("bot-0123456789abcdef"));
        assert!(is_name("chat-0123456789abcdef"));
        assert!(is_disk("disk-0123456789abcdef-3"));
        assert!(!is_disk("disk-../../etc/passwd"));
        for wrong in [
            "",
            "bot-",
            "bot-../../etc",
            "bot-xyz12345",
            "other-0123456789",
            "bot-0123/567",
        ] {
            assert!(!is_name(wrong), "{wrong}");
        }
    }

    #[test]
    fn a_long_output_keeps_its_start_and_its_end() {
        let mut kept = Kept::default();
        kept.add(b"first ");
        for _ in 0..40 {
            kept.add(&vec![b'x'; 100 * 1024]);
        }
        kept.add(b" last");
        let words = kept.words();
        assert!(words.starts_with("first "));
        assert!(words.ends_with(" last"));
        assert!(words.contains("bytes left out]"));
        assert!(words.len() < MOST_KEPT * 2 + 200);
    }

    #[test]
    fn a_short_output_stays_whole() {
        let mut kept = Kept::default();
        kept.add(b"one\n");
        kept.add(b"two\n");
        assert_eq!(kept.words(), "one\ntwo\n");
    }
}
