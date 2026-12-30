//! Projects on the owner's SSH servers, for their other devices.
//!
//! This computer has the connection, so a phone reaches a server through it. The connection uses the owner's own
//! `ssh`, and what may be opened is decided twice: here by the folders linked in Misty, and on the server by itself.
//! When this computer or the server can't be reached the work waits. Nothing goes anywhere else.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use misty_core::protocol::remote::{
    connect_with_options, validate_target, Remote, RemoteHost, Remotes,
};
use misty_core::protocol::{
    ClientMessage, HostError, HostEvent, Reply, SessionPaths, TerminalInfo,
};
use serde::Deserialize;
use tokio::sync::{broadcast, mpsc, Mutex as AsyncMutex};

use crate::host::clients::Clients;
use crate::host::projects::project_folders::Refusal;

const SCHEME: &str = "ssh:";
/// A push or a clone can take many minutes. `ssh` itself notices a lost server within one.
const WORK_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const QUICK_TIMEOUT: Duration = Duration::from_secs(60);
/// A phone goes away without a word, and a connection nobody uses isn't kept.
const IDLE: Duration = Duration::from_secs(10 * 60);
/// Larger requests go in parts, so each fits a frame however it is spelled.
const REQUEST_PART: usize = 512 * 1024;
const MOST_TERMINALS: usize = 32;
const RING_BYTES: usize = 1024 * 1024;
const REDRAWN_LINES: usize = 2000;

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `ssh:<name>:/path`, as the apps write it. A colon in the name is written as %3A.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SshFolder {
    pub server: String,
    pub path: PathBuf,
}

pub(crate) fn is_ssh(raw: &Path) -> bool {
    raw.to_str().is_some_and(|raw| raw.starts_with(SCHEME))
}

fn decoded(name: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(name.len());
    let mut rest = name.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let digits = [rest.next()?, rest.next()?];
        bytes.push(u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?);
    }
    String::from_utf8(bytes).ok()
}

impl SshFolder {
    pub(crate) fn parse(raw: &Path) -> Option<Self> {
        let (name, path) = raw.to_str()?.strip_prefix(SCHEME)?.split_once(':')?;
        let server = decoded(name)?;
        let path = PathBuf::from(path);
        let whole = path.is_absolute()
            && !path
                .components()
                .any(|part| matches!(part, Component::ParentDir));
        let plain = |text: &str| !text.chars().any(char::is_control);
        (whole && !server.trim().is_empty() && plain(&server) && plain(path.to_str()?))
            .then_some(Self { server, path })
    }

    /// Whether this folder is the other one or lies in it.
    pub(crate) fn inside(&self, other: &Self) -> bool {
        self.server == other.server && self.path.starts_with(&other.path)
    }
}

/// The addresses of a list that name a folder on a server.
pub(crate) fn real_addresses(raw: Vec<String>) -> BTreeSet<String> {
    raw.into_iter()
        .filter(|raw| SshFolder::parse(Path::new(raw)).is_some())
        .collect()
}

fn offline(name: &str, why: &str) -> Refusal {
    let why = format!("{name} can\u{2019}t be reached from that computer. {why}");
    ("ssh_offline", why.trim_end().to_owned())
}

/// Says why a server can't be used, and whether waiting could help.
fn unreachable(name: &str, error: &str) -> Refusal {
    let lower = error.to_ascii_lowercase();
    if lower.contains("isn't set up") || lower.contains("isn't running") {
        let why = format!("Misty isn\u{2019}t running on {name} yet. Open it once in Misty on your computer to set it up.");
        ("host_not_ready", why)
    } else if lower.contains("doesn't know that device's key") || lower.contains("couldn't sign in")
    {
        ("ssh_refused", error.to_owned())
    } else {
        offline(name, error)
    }
}

fn outdated(name: &str) -> Refusal {
    (
        "host_outdated",
        format!("Update Misty on {name} to do this."),
    )
}

fn plain(name: &str, error: HostError) -> Refusal {
    match error {
        HostError::Gone => offline(name, "The connection was lost."),
        // The connection still works, so this is only a slow answer.
        HostError::Timeout => (
            "timeout",
            format!("{name} is still busy with that. Look at the project again in a moment."),
        ),
        HostError::Refused { code, message } => match code.as_str() {
            "folder_not_open" => (
                "ssh_folder_not_open",
                format!("Misty isn\u{2019}t allowed to use this folder on {name}. Open it in Misty on your computer to allow it."),
            ),
            "unsupported" => outdated(name),
            "trust_required" => ("trust_required", message),
            "not_found" => ("not_found", message),
            "too_large" => ("too_large", message),
            _ => ("failed", message),
        },
        HostError::Unsupported(_) | HostError::Incompatible(_) => outdated(name),
        other => ("failed", other.to_string()),
    }
}

/// One connection to the `misty-agents` on a server.
struct Connection {
    name: String,
    host: RemoteHost,
    used: Mutex<Instant>,
}

impl Connection {
    async fn ask(&self, message: ClientMessage, timeout: Duration) -> Result<Reply, Refusal> {
        *lock(&self.used) = Instant::now();
        let reply = self.host.client().request_within(message, timeout).await;
        *lock(&self.used) = Instant::now();
        reply.map_err(|error| plain(&self.name, error))
    }

    fn is_closed(&self) -> bool {
        self.host.client().is_closed()
    }
}

type Slot = Arc<AsyncMutex<Option<Arc<Connection>>>>;

/// What a terminal showed, for a device that comes back to it.
struct Screen {
    vt: Option<crate::vt::Terminal>,
    ring: VecDeque<u8>,
    ring_start: u64,
    seq: u64,
    viewers: HashSet<u64>,
    closed: bool,
}

impl Screen {
    fn new(cols: u16, rows: u16) -> Self {
        Self {
            vt: crate::host::terminals::blank_screen(cols, rows),
            ring: VecDeque::new(),
            ring_start: 0,
            seq: 0,
            viewers: HashSet::new(),
            closed: false,
        }
    }

    fn push(&mut self, bytes: &[u8]) -> u64 {
        let start = self.seq;
        if let Some(vt) = self.vt.as_mut() {
            vt.write(bytes);
        }
        self.ring.extend(bytes);
        let over = self.ring.len().saturating_sub(RING_BYTES);
        self.ring.drain(..over);
        self.ring_start += over as u64;
        self.seq += bytes.len() as u64;
        start
    }

    fn redraw(&self) -> Vec<u8> {
        if self.ring_start > 0 {
            if let Some(drawn) = self.vt.as_ref().and_then(crate::host::terminals::drawn) {
                return drawn;
            }
        }
        self.ring.iter().copied().collect()
    }
}

struct SshTerminal {
    /// What the server calls it.
    remote: String,
    folder: PathBuf,
    connection: Arc<Connection>,
    screen: Mutex<Screen>,
    /// What is typed and what else changes it, in order.
    commands: mpsc::UnboundedSender<ClientMessage>,
    gone: tokio::sync::Notify,
}

pub(crate) struct SshProjects {
    paths: SessionPaths,
    ssh: PathBuf,
    runtime: tokio::runtime::Handle,
    clients: Arc<Clients>,
    shared: Mutex<HashMap<String, Slot>>,
    terminals: Mutex<HashMap<String, Arc<SshTerminal>>>,
}

/// An answer that was too large for one frame.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InParts {
    in_parts: String,
    parts: usize,
}

/// Cuts text into parts that are sent one by one, never inside a character.
fn parts_of(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut end = rest.len().min(REQUEST_PART);
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        let (part, after) = rest.split_at(end);
        parts.push(part.to_owned());
        rest = after;
    }
    parts
}

impl SshProjects {
    pub(crate) fn new(
        paths: SessionPaths,
        ssh: PathBuf,
        runtime: tokio::runtime::Handle,
        clients: Arc<Clients>,
    ) -> Arc<Self> {
        Arc::new(Self {
            paths,
            ssh,
            runtime,
            clients,
            shared: Mutex::default(),
            terminals: Mutex::default(),
        })
    }

    fn remote(&self, server: &str) -> Result<Remote, Refusal> {
        let kept = Remotes::at(&self.paths).list().unwrap_or_default();
        let found = kept
            .into_iter()
            .find(|item| item.name == server || item.target == server);
        if let Some(found) = found {
            return Ok(found);
        }
        // A name from the owner's own SSH settings.
        validate_target(server).map_err(|error| ("not_found", error))?;
        Ok(Remote {
            name: server.to_owned(),
            target: server.to_owned(),
            forward_agent: false,
            session: None,
        })
    }

    async fn connect(&self, server: &str) -> Result<Arc<Connection>, Refusal> {
        let remote = self.remote(server)?;
        let host = connect_with_options(
            &self.ssh,
            &self.paths,
            &remote.target,
            crate::host::server::VERSION,
            remote.forward_agent,
            remote.session.as_deref(),
        )
        .await
        .map_err(|error| match error {
            HostError::Incompatible(_) | HostError::Unsupported(_) => plain(&remote.name, error),
            other => unreachable(&remote.name, &other.to_string()),
        })?;
        Ok(Arc::new(Connection {
            name: remote.name,
            host,
            used: Mutex::new(Instant::now()),
        }))
    }

    /// The connection to a server. Two requests never open two.
    async fn shared(&self, server: &str) -> Result<Arc<Connection>, Refusal> {
        let slot = lock(&self.shared)
            .entry(server.to_owned())
            .or_default()
            .clone();
        let mut held = slot.lock().await;
        if let Some(open) = held.as_ref().filter(|open| !open.is_closed()) {
            return Ok(open.clone());
        }
        *held = None;
        let open = self.connect(server).await?;
        *held = Some(open.clone());
        drop(held);
        let (weak, slot) = (Arc::downgrade(&open), Arc::downgrade(&slot));
        self.runtime.spawn(close_when_idle(weak, slot));
        Ok(open)
    }

    /// Runs one request in a project there. Call it only where waiting is fine.
    pub(crate) fn call(&self, at: &SshFolder, request_json: String) -> Result<String, Refusal> {
        self.runtime.block_on(self.call_there(at, request_json))
    }

    async fn call_there(&self, at: &SshFolder, request_json: String) -> Result<String, Refusal> {
        let server = self.shared(&at.server).await?;
        let root = at.path.clone();
        let message = if request_json.len() <= REQUEST_PART {
            ClientMessage::ProjectCall { root, request_json }
        } else {
            let transfer = crate::host::remote::remote_control::random_id("ssh_");
            let parts = parts_of(&request_json);
            let total = parts.len();
            for (index, chunk) in parts.into_iter().enumerate() {
                let transfer = transfer.clone();
                let part = ClientMessage::ProjectPart {
                    transfer,
                    index,
                    total,
                    chunk,
                };
                server.ask(part, QUICK_TIMEOUT).await?;
            }
            ClientMessage::ProjectCallParts { root, transfer }
        };
        let Reply::Json(raw) = server.ask(message, WORK_TIMEOUT).await? else {
            return Err(outdated(&server.name));
        };
        let Ok(InParts { in_parts, parts }) = serde_json::from_str(&raw) else {
            return Ok(raw);
        };
        let mut whole = String::new();
        for part in 0..parts {
            let answer = in_parts.clone();
            let next = ClientMessage::ProjectAnswerPart { answer, part };
            match server.ask(next, QUICK_TIMEOUT).await? {
                Reply::Json(text) => whole.push_str(&text),
                _ => return Err(("failed", "That answer didn\u{2019}t arrive whole.".into())),
            }
        }
        Ok(whole)
    }

    pub(crate) fn stop_all(&self) {
        for id in lock(&self.terminals).keys().cloned().collect::<Vec<_>>() {
            self.close_terminal(&id);
        }
    }

    // Terminals. The shell runs on the server, and this computer keeps what it showed while no device looks.

    pub(crate) fn has_terminal(&self, id: &str) -> bool {
        lock(&self.terminals).contains_key(id)
    }

    fn terminal(&self, id: &str) -> Result<Arc<SshTerminal>, Refusal> {
        let gone = || ("not_found", "That terminal has closed.".to_owned());
        lock(&self.terminals).get(id).cloned().ok_or_else(gone)
    }

    pub(crate) fn info_of(&self, id: &str) -> Result<TerminalInfo, Refusal> {
        let terminal = self.terminal(id)?;
        let screen = lock(&terminal.screen);
        Ok(info(
            id,
            &terminal.folder,
            screen.seq,
            !screen.closed,
            false,
        ))
    }

    pub(crate) fn terminals_of(&self, owner: &str) -> Vec<TerminalInfo> {
        let ids: Vec<String> = lock(&self.terminals)
            .keys()
            .filter(|id| id.starts_with(owner))
            .cloned()
            .collect();
        ids.iter()
            .filter_map(|id| self.info_of(id).ok())
            .filter(|info| info.running)
            .collect()
    }

    /// Opens a shell in a folder there. `address` is the folder as devices write it.
    pub(crate) fn open_terminal(
        self: &Arc<Self>,
        id: &str,
        account: &str,
        address: &Path,
        at: &SshFolder,
        (cols, rows): (u16, u16),
    ) -> Result<TerminalInfo, Refusal> {
        self.runtime
            .block_on(self.open_terminal_there(id, account, address, at, (cols, rows)))
    }

    async fn open_terminal_there(
        self: &Arc<Self>,
        id: &str,
        account: &str,
        address: &Path,
        at: &SshFolder,
        (cols, rows): (u16, u16),
    ) -> Result<TerminalInfo, Refusal> {
        if lock(&self.terminals).len() >= MOST_TERMINALS {
            return Err(("failed", "Close a terminal before opening another.".into()));
        }
        let connection = self.shared(&at.server).await?;
        let events = connection.host.client().events();
        let remote = crate::host::remote::remote_control::random_id("bridge-");
        let open = ClientMessage::TerminalOpen {
            id: remote.clone(),
            account: account.to_owned(),
            window: "remote".into(),
            folder: at.path.clone(),
            lent: Vec::new(),
            engine_folders: Vec::new(),
            env: Vec::new(),
            cols,
            rows,
            pixel_width: 0,
            pixel_height: 0,
        };
        connection.ask(open, QUICK_TIMEOUT).await?;
        let (commands, mut waiting) = mpsc::unbounded_channel::<ClientMessage>();
        let terminal = Arc::new(SshTerminal {
            remote,
            folder: address.to_path_buf(),
            connection: connection.clone(),
            screen: Mutex::new(Screen::new(cols, rows)),
            commands,
            gone: tokio::sync::Notify::new(),
        });
        lock(&self.terminals).insert(id.to_owned(), terminal.clone());
        let this = Arc::downgrade(self);
        self.runtime
            .spawn(show_terminal(events, this, id.to_owned(), terminal));
        self.runtime.spawn(async move {
            while let Some(command) = waiting.recv().await {
                let last = matches!(command, ClientMessage::TerminalClose { .. });
                if connection.ask(command, QUICK_TIMEOUT).await.is_err() || last {
                    return;
                }
            }
        });
        Ok(info(id, address, 0, true, true))
    }

    pub(crate) fn write_terminal(&self, id: &str, bytes: Vec<u8>) -> Result<(), Refusal> {
        let terminal = self.terminal(id)?;
        let id = terminal.remote.clone();
        terminal.tell(ClientMessage::TerminalWrite { id, bytes })
    }

    pub(crate) fn resize_terminal(&self, id: &str, cols: u16, rows: u16) -> Result<(), Refusal> {
        let terminal = self.terminal(id)?;
        if let Some(vt) = lock(&terminal.screen).vt.as_mut() {
            crate::host::terminals::fit(vt, cols, rows);
        }
        let id = terminal.remote.clone();
        terminal.tell(ClientMessage::TerminalResize {
            id,
            cols,
            rows,
            pixel_width: 0,
            pixel_height: 0,
        })
    }

    pub(crate) fn close_terminal(&self, id: &str) {
        let Some(terminal) = lock(&self.terminals).remove(id) else {
            return;
        };
        let remote = terminal.remote.clone();
        let _ = terminal.tell(ClientMessage::TerminalClose { id: remote });
        self.ended(id, &terminal);
    }

    /// Shows a terminal to a device, from what it has on its screen now.
    pub(crate) fn attach_terminal(&self, viewer: u64, id: &str) -> Result<TerminalInfo, Refusal> {
        let terminal = self.terminal(id)?;
        let mut screen = lock(&terminal.screen);
        if screen.closed {
            return Err(("not_found", "That terminal has closed.".into()));
        }
        screen.viewers.insert(viewer);
        let shown = HostEvent::TerminalSnapshot {
            id: id.to_owned(),
            seq: screen.seq,
            ansi: screen.redraw(),
        };
        self.clients.send_always(viewer, shown);
        Ok(info(id, &terminal.folder, screen.seq, true, false))
    }

    pub(crate) fn detach_terminal(&self, viewer: u64, id: &str) {
        if let Ok(terminal) = self.terminal(id) {
            lock(&terminal.screen).viewers.remove(&viewer);
        }
    }

    fn ended(&self, id: &str, terminal: &SshTerminal) {
        let viewers = {
            let mut screen = lock(&terminal.screen);
            screen.closed = true;
            std::mem::take(&mut screen.viewers)
        };
        terminal.gone.notify_one();
        for viewer in viewers {
            let closed = HostEvent::TerminalClosed {
                id: id.to_owned(),
                code: None,
            };
            self.clients.send_always(viewer, closed);
        }
    }
}

impl SshTerminal {
    fn tell(&self, command: ClientMessage) -> Result<(), Refusal> {
        self.commands
            .send(command)
            .map_err(|_| offline(&self.connection.name, "The connection was lost."))
    }
}

fn info(id: &str, folder: &Path, seq: u64, running: bool, created: bool) -> TerminalInfo {
    TerminalInfo {
        id: id.to_owned(),
        account: None,
        window: "remote".into(),
        folder: folder.to_path_buf(),
        seq,
        created,
        running,
        title: None,
        resume_command: None,
        agent: None,
        state: misty_core::protocol::AgentState::default(),
        custom_label: None,
        cwd: None,
    }
}

async fn close_when_idle(
    connection: Weak<Connection>,
    slot: Weak<AsyncMutex<Option<Arc<Connection>>>>,
) {
    loop {
        tokio::time::sleep(IDLE / 10).await;
        let (Some(open), Some(slot)) = (connection.upgrade(), slot.upgrade()) else {
            return;
        };
        let mut held = slot.lock().await;
        // Held here and in the slot. A terminal or a request that is still going holds it too.
        let unused = Arc::strong_count(&open) <= 2 && lock(&open.used).elapsed() >= IDLE;
        if !unused && !open.is_closed() {
            continue;
        }
        if held.as_ref().is_some_and(|kept| Arc::ptr_eq(kept, &open)) {
            *held = None;
        }
        return;
    }
}

async fn show_terminal(
    mut events: broadcast::Receiver<HostEvent>,
    ssh: Weak<SshProjects>,
    id: String,
    terminal: Arc<SshTerminal>,
) {
    use broadcast::error::RecvError;
    loop {
        let event = tokio::select! {
            event = events.recv() => event,
            () = terminal.connection.host.client().closed() => Err(RecvError::Closed),
            () = terminal.gone.notified() => return,
        };
        let Some(ssh) = ssh.upgrade() else {
            return;
        };
        match event {
            Ok(HostEvent::TerminalOutput { id: of, bytes, .. }) if of == terminal.remote => {
                let mut screen = lock(&terminal.screen);
                if screen.closed {
                    return;
                }
                let seq = screen.push(&bytes);
                for viewer in &screen.viewers {
                    let output = HostEvent::TerminalOutput {
                        id: id.clone(),
                        seq,
                        bytes: bytes.clone(),
                    };
                    ssh.clients.send(*viewer, output);
                }
            }
            Ok(HostEvent::TerminalClosed { id: of, .. }) if of == terminal.remote => break,
            Ok(_) => {}
            // Some of what it wrote was lost, so its screen is read again as a whole.
            Err(RecvError::Lagged(_)) => {
                let read = ClientMessage::TerminalRead {
                    id: terminal.remote.clone(),
                    lines: REDRAWN_LINES,
                };
                if let Ok(Reply::TerminalText { text, .. }) =
                    terminal.connection.ask(read, QUICK_TIMEOUT).await
                {
                    let mut screen = lock(&terminal.screen);
                    screen.push(b"\x1bc");
                    screen.push(text.replace('\n', "\r\n").as_bytes());
                    for viewer in &screen.viewers {
                        let shown = HostEvent::TerminalSnapshot {
                            id: id.clone(),
                            seq: screen.seq,
                            ansi: screen.redraw(),
                        };
                        ssh.clients.send_always(*viewer, shown);
                    }
                }
            }
            Err(RecvError::Closed) => break,
        }
    }
    if let Some(ssh) = ssh.upgrade() {
        lock(&ssh.terminals).remove(&id);
        ssh.ended(&id, &terminal);
    }
}

#[cfg(all(test, unix))]
#[path = "ssh_projects_tests.rs"]
mod tests;
