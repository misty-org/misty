//! What a Build chat keeps running in its machine: servers and terminals, the ports they listen on, and how much of the
//! machine they use.
//!
//! All commands of one chat share a room of their own, apart from the desktop's, so a server one command started can be
//! asked by the next. A port in it reaches this computer only over the machine's own control connection, and here only
//! on 127.0.0.1.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use microsandbox::sandbox::exec::ExecSink;
use microsandbox::{ExecControl, ExecEvent, ExecHandle, Sandbox};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, Semaphore};

use crate::machines::Machine;
use crate::wire::{Answer, Spawn, Trouble};

const TOOLS: &str = "/usr/local/lib/misty";
const ROOM_WAIT: Duration = Duration::from_secs(30);
/// How much of what a command says is kept. What came before can't be read any more.
const MOST_KEPT: usize = 1024 * 1024;
/// How much one answer holds.
const MOST_READ: usize = 128 * 1024;
const LONGEST_WAIT: Duration = Duration::from_secs(20);
const MOST_RUNS: usize = 40;
const MOST_VIDEO: u64 = 1024 * 1024 * 1024;
const MOST_CONNECTIONS: usize = 64;

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
struct Said {
    /// The newest part of the output, and how much came before it.
    kept: Vec<u8>,
    before: u64,
    ended: bool,
    code: Option<i32>,
    why: Option<String>,
}

impl Said {
    fn add(&mut self, part: &[u8]) {
        self.kept.extend_from_slice(part);
        // Cutting only now and then keeps a long output from being moved with every line.
        if self.kept.len() > MOST_KEPT * 2 {
            let over = self.kept.len() - MOST_KEPT;
            self.kept.drain(..over);
            self.before += over as u64;
        }
    }

    fn end(&self) -> u64 {
        self.before + self.kept.len() as u64
    }

    fn from(&self, offset: u64) -> (&[u8], u64) {
        let start = offset.clamp(self.before, self.end());
        let at = (start - self.before) as usize;
        let to = (at + MOST_READ).min(self.kept.len());
        (&self.kept[at..to], self.before + to as u64)
    }
}

struct Command {
    control: ExecControl,
    input: Option<ExecSink>,
    said: Mutex<Said>,
    news: Notify,
    began: Instant,
}

/// A port of the machine that this computer can reach.
struct Forward {
    local: u16,
    listens: tokio::task::JoinHandle<()>,
    /// Lets the machine's own browser reach the app too. The desktop is outside the commands' room.
    bridge: Option<ExecControl>,
}

impl Drop for Forward {
    fn drop(&mut self) {
        self.listens.abort();
    }
}

#[derive(Default)]
pub struct Work {
    runs: Mutex<HashMap<String, Arc<Command>>>,
    forwards: tokio::sync::Mutex<HashMap<u16, Forward>>,
}

impl Work {
    pub fn has(&self, run: &str) -> bool {
        lock(&self.runs).contains_key(run)
    }

    fn get(&self, run: &str) -> Result<Arc<Command>, Trouble> {
        lock(&self.runs)
            .get(run)
            .cloned()
            .ok_or_else(|| Trouble::new("gone", "This isn't running any more."))
    }

    pub async fn read(&self, run: &str, offset: u64, wait_ms: u64) -> Answer {
        let command = self.get(run)?;
        let until =
            tokio::time::Instant::now() + Duration::from_millis(wait_ms).min(LONGEST_WAIT);
        loop {
            // Made before looking, so news between the look and the wait isn't missed.
            let news = command.news.notified();
            tokio::pin!(news);
            news.as_mut().enable();
            {
                let said = lock(&command.said);
                if said.ended || said.end() > offset || tokio::time::Instant::now() >= until {
                    let (part, next) = said.from(offset);
                    return Ok(json!({
                        "data": STANDARD.encode(part),
                        "next": next,
                        "ended": said.ended && next == said.end(),
                        "over": said.ended,
                        "code": said.code,
                        "why": said.why,
                        "ms": command.began.elapsed().as_millis() as u64,
                    }));
                }
            }
            let _ = tokio::time::timeout_at(until, news).await;
        }
    }

    pub async fn write(&self, run: &str, data: &str) -> Answer {
        let command = self.get(run)?;
        let bytes = STANDARD
            .decode(data)
            .map_err(|error| Trouble::new("unknown", error.to_string()))?;
        let input = command
            .input
            .as_ref()
            .ok_or_else(|| Trouble::new("refused", "This command takes no input."))?;
        match tokio::time::timeout(Duration::from_secs(10), input.write(bytes)).await {
            Ok(written) => written.map_err(Trouble::failed)?,
            Err(_) => return Err(Trouble::failed("The terminal doesn't listen.")),
        }
        Ok(json!({}))
    }

    pub async fn resize(&self, run: &str, cols: u16, rows: u16) -> Answer {
        let command = self.get(run)?;
        command
            .control
            .resize(rows.max(1), cols.max(1))
            .await
            .map_err(Trouble::failed)?;
        Ok(json!({}))
    }

    pub async fn kill(&self, run: &str) -> Answer {
        let command = self.get(run)?;
        if lock(&command.said).ended {
            return Ok(json!({}));
        }
        command.control.kill().await.map_err(Trouble::failed)?;
        // It is over once the machine says so.
        self.read(run, u64::MAX, 5_000).await.map(|_| json!({}))
    }

    pub async fn unforward(&self, port: u16) -> Answer {
        let gone = self.forwards.lock().await.remove(&port);
        if let Some(bridge) = gone.as_ref().and_then(|forward| forward.bridge.as_ref()) {
            let _ = tokio::time::timeout(Duration::from_secs(5), bridge.kill()).await;
        }
        Ok(json!({ "closed": gone.is_some() }))
    }

    /// Makes room for one more by forgetting what ended first.
    fn make_room(&self) -> Result<(), Trouble> {
        let mut runs = lock(&self.runs);
        while runs.len() >= MOST_RUNS {
            let oldest = runs
                .iter()
                .filter(|(_, command)| lock(&command.said).ended)
                .min_by_key(|(_, command)| command.began)
                .map(|(run, _)| run.clone());
            let Some(oldest) = oldest else {
                return Err(Trouble::new(
                    "too_much",
                    format!("{MOST_RUNS} commands are running in the background. Stop one first."),
                ));
            };
            runs.remove(&oldest);
        }
        Ok(())
    }
}

/// Opens the room the chat's commands share. It stays as long as the machine is on.
pub async fn open_room(sandbox: &Sandbox) -> Result<(), Trouble> {
    let mut room = sandbox
        .exec_stream_with(format!("{TOOLS}/workroom"), |run| {
            run.user("root").stdin_null()
        })
        .await
        .map_err(Trouble::failed)?;
    let said = Arc::new(Mutex::new(Vec::new()));
    tokio::spawn({
        let said = Arc::clone(&said);
        async move {
            while let Some(event) = room.recv().await {
                if let ExecEvent::Stderr(part) = event {
                    let mut said = lock(&said);
                    if said.len() < 4096 {
                        said.extend_from_slice(&part);
                    }
                }
            }
        }
    });
    let until = Instant::now() + ROOM_WAIT;
    loop {
        let ready = sandbox
            .exec("/usr/bin/test", ["-e", "/run/misty/ready"])
            .await;
        if ready.is_ok_and(|said| said.status().success) {
            return Ok(());
        }
        if Instant::now() > until {
            let why = String::from_utf8_lossy(&lock(&said)).trim().to_owned();
            return Err(Trouble::new(
                "cannot_start",
                format!("This chat's computer started, but its commands have no room. {why}"),
            ));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

pub async fn spawn(machine: &Arc<Machine>, asked: Spawn) -> Answer {
    if asked.argv.is_empty() || !asked.dir.starts_with("/home/bot/") {
        return Err(Trouble::new("unknown", "There is no command to run."));
    }
    if machine.work.has(&asked.run) {
        return Err(Trouble::new("unknown", "This is running already."));
    }
    machine.work.make_room()?;
    let mut args = vec![asked.dir];
    args.extend(asked.argv);
    let mut env = asked.env;
    // The machine finds out by it which command listens on a port.
    env.push(("MISTY_RUN".to_owned(), asked.run.clone()));
    let screen = asked.terminal;
    if screen.is_some() {
        env.push(("MISTY_TTY".to_owned(), "1".to_owned()));
        env.push(("TERM".to_owned(), "xterm-256color".to_owned()));
        env.push(("COLORTERM".to_owned(), "truecolor".to_owned()));
    }
    let mut runs = machine
        .sandbox
        .exec_stream_with(format!("{TOOLS}/chat-run"), |run| {
            let run = run.args(args).envs(env).user("root");
            if screen.is_some() {
                run.tty(true).stdin_pipe()
            } else {
                run.stdin_null()
            }
        })
        .await
        .map_err(Trouble::failed)?;
    let control = runs.control();
    if let Some(screen) = screen {
        let _ = control.resize(screen.rows.max(1), screen.cols.max(1)).await;
    }
    let command = Arc::new(Command {
        control,
        input: screen.and_then(|_| runs.take_stdin()),
        said: Mutex::default(),
        news: Notify::new(),
        began: Instant::now(),
    });
    lock(&machine.work.runs).insert(asked.run, Arc::clone(&command));
    tokio::spawn(follow(runs, command));
    Ok(json!({}))
}

/// Keeps what a command says until it is over.
async fn follow(mut runs: ExecHandle, command: Arc<Command>) {
    while let Some(event) = runs.recv().await {
        {
            let mut said = lock(&command.said);
            match event {
                ExecEvent::Stdout(part) | ExecEvent::Stderr(part) => said.add(&part),
                ExecEvent::Exited { code } => said.code = Some(code),
                ExecEvent::Failed(why) => said.why = Some(format!("{why:?}")),
                _ => continue,
            }
        }
        command.news.notify_waiters();
    }
    lock(&command.said).ended = true;
    command.news.notify_waiters();
}

async fn asks(machine: &Machine, tool: &str, args: Vec<String>) -> Result<Vec<u8>, Trouble> {
    let said = machine
        .sandbox
        .exec(format!("{TOOLS}/{tool}"), args)
        .await
        .map_err(Trouble::failed)?;
    if !said.status().success {
        return Err(Trouble::failed(
            String::from_utf8_lossy(said.stderr_bytes()).trim(),
        ));
    }
    Ok(said.stdout_bytes().to_vec())
}

pub async fn ports(machine: &Machine) -> Answer {
    let said = asks(machine, "ports", Vec::new()).await?;
    let ports: Value = serde_json::from_slice(&said).map_err(Trouble::failed)?;
    Ok(json!({ "ports": ports }))
}

pub async fn clear(machine: &Machine, folders: &[String]) -> Answer {
    let inside = folders
        .iter()
        .all(|folder| folder.starts_with("/home/bot/work/") && !folder.contains(".."));
    if !inside {
        return Err(Trouble::new("unknown", "Files can't be removed there."));
    }
    asks(machine, "clear", folders.to_vec()).await?;
    Ok(json!({}))
}

/// How many times the machine ended something for lack of memory since it started.
pub async fn ran_out(machine: &Machine) -> u64 {
    let Ok(said) = machine.sandbox.exec("/bin/cat", ["/proc/vmstat"]).await else {
        return 0;
    };
    let words = String::from_utf8_lossy(said.stdout_bytes()).into_owned();
    words
        .lines()
        .find_map(|line| line.strip_prefix("oom_kill "))
        .and_then(|count| count.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

fn recording(name: &str) -> Result<String, Trouble> {
    let plain = !name.is_empty() && name.len() <= 40 && name.bytes().all(|b| b.is_ascii_alphanumeric());
    plain
        .then(|| format!("record-{name}"))
        .ok_or_else(|| Trouble::new("unknown", "This isn't the name of a recording."))
}

pub async fn record(machine: &Arc<Machine>, name: &str) -> Answer {
    let run = recording(name)?;
    if machine.work.has(&run) {
        return Err(Trouble::new("unknown", "This is recorded already."));
    }
    machine.work.make_room()?;
    let mut runs = machine
        .sandbox
        .exec_stream_with(format!("{TOOLS}/record"), |run| {
            run.args([name.to_owned()]).user("root").stdin_pipe()
        })
        .await
        .map_err(Trouble::failed)?;
    let command = Arc::new(Command {
        control: runs.control(),
        input: runs.take_stdin(),
        said: Mutex::default(),
        news: Notify::new(),
        began: Instant::now(),
    });
    lock(&machine.work.runs).insert(run, Arc::clone(&command));
    tokio::spawn(follow(runs, command));
    Ok(json!({}))
}

/// Ends a recording and writes the video here. The name of the file is misty-agents' own.
pub async fn end_record(machine: &Arc<Machine>, name: &str, to: &std::path::Path) -> Answer {
    let run = recording(name)?;
    let command = machine.work.get(&run)?;
    if let Some(input) = command.input.as_ref() {
        // Asked nicely it writes where each part of the video begins, so that people can jump in it.
        let _ = input.write(b"q".to_vec()).await;
    }
    let until = Instant::now() + Duration::from_secs(20);
    while !lock(&command.said).ended {
        if Instant::now() > until {
            let _ = command.control.kill().await;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    lock(&machine.work.runs).remove(&run);
    let there = format!("/var/lib/misty/recordings/{name}.webm");
    let mut reads = machine
        .sandbox
        .exec_stream_with("/bin/cat", |run| run.args([there.clone()]).user("bot").stdin_null())
        .await
        .map_err(Trouble::failed)?;
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)
        .map_err(Trouble::failed)?;
    let (mut bytes, mut read) = (0_u64, false);
    while let Some(event) = reads.recv().await {
        match event {
            ExecEvent::Stdout(part) => {
                // Every video of this kind begins the same way, and nothing else is kept.
                if bytes == 0 && !part.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
                    break;
                }
                bytes += part.len() as u64;
                if bytes > MOST_VIDEO {
                    bytes = 0;
                    break;
                }
                std::io::Write::write_all(&mut out, &part).map_err(Trouble::failed)?;
            }
            ExecEvent::Exited { code } => read = code == 0,
            _ => {}
        }
    }
    let _ = machine
        .sandbox
        .exec("/bin/rm", ["-f", "--", there.as_str()])
        .await;
    if bytes == 0 || !read {
        drop(out);
        let _ = std::fs::remove_file(to);
        return Err(Trouble::failed("The recording couldn't be read."));
    }
    Ok(json!({ "bytes": bytes }))
}

pub async fn usage(machine: &Machine) -> Answer {
    let now = machine.sandbox.metrics().await.map_err(Trouble::failed)?;
    Ok(json!({
        "busy_ns": now.vcpu_time_ns,
        "memory_bytes": now.memory_bytes,
        "disk_bytes": now.upper_used_bytes,
        "up_ms": now.uptime.as_millis() as u64,
        "ran_out": ran_out(machine).await,
    }))
}

pub async fn forward(machine: &Arc<Machine>, port: u16) -> Answer {
    // The door's own port isn't an app's.
    if port == 0 || port == 3128 {
        return Err(Trouble::new("refused", "No app listens on this port."));
    }
    let mut forwards = machine.work.forwards.lock().await;
    if let Some(known) = forwards.get(&port) {
        return Ok(json!({ "local_port": known.local }));
    }
    // Only for this computer: nothing else on the network reaches it.
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(Trouble::failed)?;
    let local = listener.local_addr().map_err(Trouble::failed)?.port();
    let bridge = machine
        .sandbox
        .exec_stream_with(format!("{TOOLS}/carry"), |run| {
            run.args(["listen".to_owned(), port.to_string()]).user("root").stdin_null()
        })
        .await
        .ok()
        .map(|mut runs| {
            let control = runs.control();
            tokio::spawn(async move { while runs.recv().await.is_some() {} });
            control
        });
    let from = Arc::downgrade(machine);
    let room = Arc::new(Semaphore::new(MOST_CONNECTIONS));
    let listens = tokio::spawn(async move {
        loop {
            let Ok(place) = Arc::clone(&room).acquire_owned().await else {
                return;
            };
            let Ok((stream, _)) = listener.accept().await else {
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            };
            let Some(machine) = from.upgrade() else {
                return;
            };
            tokio::spawn(async move {
                let _place = place;
                let sandbox = machine.sandbox.clone();
                drop(machine);
                let _ = connect(&sandbox, port, stream).await;
            });
        }
    });
    forwards.insert(
        port,
        Forward {
            local,
            listens,
            bridge,
        },
    );
    Ok(json!({ "local_port": local }))
}

/// One connection, carried over the machine's control connection.
async fn connect(sandbox: &Sandbox, port: u16, stream: TcpStream) -> Result<(), Trouble> {
    let mut runs = sandbox
        .exec_stream_with(format!("{TOOLS}/carry"), |run| {
            run.args(["connect".to_owned(), port.to_string()]).user("root").stdin_pipe()
        })
        .await
        .map_err(Trouble::failed)?;
    let control = runs.control();
    let sink = runs
        .take_stdin()
        .ok_or_else(|| Trouble::failed("The machine takes no connection."))?;
    let (mut from_here, mut to_here) = stream.into_split();
    let sends = async {
        let mut part = vec![0; 32 * 1024];
        loop {
            match from_here.read(&mut part).await {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    if sink.write(&part[..count]).await.is_err() {
                        break;
                    }
                }
            }
        }
        let _ = sink.close().await;
        // The app may still answer after the browser said all it had to say.
        std::future::pending::<()>().await;
    };
    let receives = async {
        while let Some(event) = runs.recv().await {
            match event {
                ExecEvent::Stdout(part) => {
                    if to_here.write_all(&part).await.is_err() {
                        break;
                    }
                }
                ExecEvent::Exited { .. } | ExecEvent::Failed(_) => break,
                _ => {}
            }
        }
        let _ = to_here.shutdown().await;
    };
    tokio::select! {
        () = sends => {}
        () = receives => {}
    }
    let _ = control.kill().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_output_is_read_on_from_where_it_was_left() {
        let mut said = Said::default();
        said.add(b"one ");
        let (part, next) = said.from(0);
        assert_eq!((part, next), (&b"one "[..], 4));
        said.add(b"two");
        assert_eq!(said.from(next), (&b"two"[..], 7));
        assert_eq!(said.from(99), (&b""[..], 7));
    }

    #[test]
    fn a_long_output_forgets_its_start_and_keeps_counting() {
        let mut said = Said::default();
        for _ in 0..30 {
            said.add(&vec![b'x'; 100 * 1024]);
        }
        assert_eq!(said.end(), 30 * 100 * 1024);
        assert!(said.kept.len() <= MOST_KEPT * 2);
        let (_, next) = said.from(0);
        assert!(next > said.before);
    }
}
