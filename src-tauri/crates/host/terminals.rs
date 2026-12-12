use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use protocol::{AgentState, HostError, HostEvent, TerminalInfo};
use portable_pty::{native_pty_system, MasterPty, PtySize};

use crate::clients::Clients;
use crate::herdr::detect;
use crate::herdr::osc::AgentOscStateTracker;
use crate::herdr::terminal::title::stripped_terminal_title;

pub(crate) const MOST_OPEN: usize = 32;
const RING_BYTES: usize = 1024 * 1024;
const SCROLLBACK_LINES: usize = 10_000;
const READ_CHUNK: usize = 64 * 1024;
const DETECT_SETTLE: Duration = Duration::from_millis(300);
const DETECT_AT_LEAST: Duration = Duration::from_secs(1);
const DETECT_ROWS: usize = 40;
const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";
const BRACKETED_PASTE: u16 = 2004;
const AUTOWRAP: u16 = 7;
const KEPT_MODES: &[u16] = &[1, 66, 1000, 1002, 1003, 1004, 1005, 1006, 1015, 1016, 2004];
const SNAPSHOT_MOST: usize = protocol::wire::MAX_FRAME - 64 * 1024;
const KEPT_AFTER_EXIT: Duration = Duration::from_secs(5);

pub(crate) struct OpenRequest {
    pub id: String,
    pub window: String,
    pub folder: PathBuf,
    pub lent: Vec<(PathBuf, bool)>,
    pub engine_folders: Vec<PathBuf>,
    pub env: Vec<(String, String)>,
    pub cols: u16,
    pub rows: u16,
}

type Seen = (Option<String>, AgentState, Option<String>, Option<PathBuf>);

struct Screen {
    vt: Option<ghostty_vt::Terminal>,
    ring: VecDeque<u8>,
    ring_start: u64,
    seq: u64,
    subscribers: HashSet<u64>,
    cwd: Option<PathBuf>,
    osc: AgentOscStateTracker,
    title: Option<String>,
    seen: Option<Seen>,
    closed: bool,
    code: Option<i32>,
}

impl Screen {
    fn push(&mut self, bytes: &[u8]) -> u64 {
        let start = self.seq;
        if let Some(vt) = self.vt.as_mut() {
            vt.write(bytes);
            for change in vt.take_pwd_changes() {
                if let Some(cwd) = cwd_from_osc7(&change) {
                    self.cwd = Some(cwd);
                }
            }
        }
        if self.osc.observe(bytes) {
            self.title = self.osc.terminal_title().and_then(stripped_terminal_title);
        }
        self.ring.extend(bytes);
        let over = self.ring.len().saturating_sub(RING_BYTES);
        if over > 0 {
            self.ring.drain(..over);
            self.ring_start += over as u64;
        }
        self.seq += bytes.len() as u64;
        start
    }

    fn snapshot(&self) -> Vec<u8> {
        if self.ring_start == 0 {
            return self.ring.iter().copied().collect();
        }
        let Some(vt) = self.vt.as_ref() else {
            return self.newest_ring();
        };
        draw(vt).unwrap_or_else(|_| self.newest_ring())
    }

    fn newest_ring(&self) -> Vec<u8> {
        let skip = self.ring.len().saturating_sub(SNAPSHOT_MOST);
        self.ring.iter().skip(skip).copied().collect()
    }

    fn tail_text(&self) -> String {
        let Some(vt) = self.vt.as_ref() else {
            return String::new();
        };
        (|| -> Result<String, ghostty_vt::Error> {
            let total = vt.total_rows()?;
            let cols = vt.cols()?;
            if total == 0 || cols == 0 {
                return Ok(String::new());
            }
            let start = total.saturating_sub(DETECT_ROWS);
            vt.read_text_screen((0, start as u32), (cols - 1, (total - 1) as u32), false)
        })()
        .unwrap_or_default()
    }
}

fn cursor(vt: &ghostty_vt::Terminal) -> Result<ghostty_vt::RenderCursor, ghostty_vt::Error> {
    let mut render = ghostty_vt::RenderState::new()?;
    render.update(vt)?;
    render.cursor()
}

fn cursor_column(vt: &ghostty_vt::Terminal) -> Result<u16, ghostty_vt::Error> {
    Ok(cursor(vt)?.viewport.map_or(0, |place| place.x))
}

fn draw(vt: &ghostty_vt::Terminal) -> Result<Vec<u8>, ghostty_vt::Error> {
    let total = vt.total_rows()?;
    let cols = vt.cols()?;
    let alternate = vt.active_screen()? == ghostty_vt::ActiveScreen::Alternate;
    let mut out = Vec::new();
    if alternate {
        out.extend_from_slice(b"\x1b[?1049h\x1b[H\x1b[2J");
    }
    if total > 0 && cols > 0 {
        let rows = usize::from(vt.rows()?.max(1));
        let mut start = 0_usize;
        let body = loop {
            let text = vt.read_ansi_screen(
                (0, start as u32),
                (cols - 1, (total - 1) as u32),
                false,
                false,
            )?;
            let left = total - start;
            if text.len() <= SNAPSHOT_MOST || left <= rows {
                break text;
            }
            start += ((left - rows) / 2).max(1);
        };
        let body = body.replace("\r\n", "\n").replace('\n', "\r\n");
        let drawn = body.matches("\r\n").count() + 1;
        out.extend_from_slice(body.as_bytes());
        for _ in drawn..(total - start) {
            out.extend_from_slice(b"\r\n");
        }
    }
    out.extend_from_slice(b"\x1b[0m");
    out.extend_from_slice(
        format!("\x1b[{};{}H", vt.cursor_y()? + 1, cursor_column(vt)? + 1).as_bytes(),
    );
    for mode in KEPT_MODES {
        if vt.mode_get(*mode).unwrap_or(false) {
            out.extend_from_slice(format!("\x1b[?{mode}h").as_bytes());
        }
    }
    if !vt.mode_get(AUTOWRAP).unwrap_or(true) {
        out.extend_from_slice(b"\x1b[?7l");
    }
    if !cursor(vt).map(|cursor| cursor.visible).unwrap_or(true) {
        out.extend_from_slice(b"\x1b[?25l");
    }
    Ok(out)
}

fn cwd_from_osc7(raw: &[u8]) -> Option<PathBuf> {
    let text = std::str::from_utf8(raw).ok()?;
    let rest = text.strip_prefix("file://")?;
    let path = &rest[rest.find('/')?..];
    let mut decoded = Vec::with_capacity(path.len());
    let bytes = path.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let Ok(byte) =
                u8::from_str_radix(std::str::from_utf8(&bytes[index + 1..index + 3]).ok()?, 16)
            {
                decoded.push(byte);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    Some(PathBuf::from(String::from_utf8(decoded).ok()?))
}

enum Input {
    Bytes(Vec<u8>),
}

enum Running {
    #[cfg(target_os = "macos")]
    Sandboxed(std::process::Child),
    #[cfg(not(target_os = "macos"))]
    Pty(Box<dyn portable_pty::Child + Send + Sync>),
    #[cfg(unix)]
    Adopted(u32),
}

impl Running {
    fn pid(&self) -> Option<u32> {
        match self {
            #[cfg(target_os = "macos")]
            Self::Sandboxed(child) => Some(child.id()),
            #[cfg(not(target_os = "macos"))]
            Self::Pty(child) => child.process_id(),
            #[cfg(unix)]
            Self::Adopted(pid) => Some(*pid),
        }
    }

    fn wait(&mut self) -> Option<i32> {
        match self {
            #[cfg(target_os = "macos")]
            Self::Sandboxed(child) => child.wait().ok().and_then(|status| status.code()),
            #[cfg(not(target_os = "macos"))]
            Self::Pty(child) => child.wait().ok().map(|status| status.exit_code() as i32),
            #[cfg(unix)]
            Self::Adopted(_) => None,
        }
    }
}

#[derive(Default)]
struct Pause {
    paused: bool,
    parked: usize,
    reading: usize,
}

struct Gate {
    pause: Mutex<Pause>,
    changed: Condvar,
    #[cfg(unix)]
    wake: Option<(std::os::fd::OwnedFd, std::os::fd::OwnedFd)>,
}

impl Gate {
    fn new() -> Self {
        Self {
            pause: Mutex::new(Pause::default()),
            changed: Condvar::new(),
            #[cfg(unix)]
            wake: wake_pipe(),
        }
    }

    fn hold_while_paused(&self) {
        let mut pause = lock(&self.pause);
        if !pause.paused {
            return;
        }
        pause.parked += 1;
        self.changed.notify_all();
        while pause.paused {
            pause = self
                .changed
                .wait(pause)
                .unwrap_or_else(PoisonError::into_inner);
        }
        pause.parked -= 1;
    }
}

#[cfg(unix)]
fn wake_pipe() -> Option<(std::os::fd::OwnedFd, std::os::fd::OwnedFd)> {
    use std::os::fd::FromRawFd as _;
    let mut fds = [0; 2];
    // SAFETY: pipe writes two new descriptors into the array, which are then owned here.
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        return None;
    }
    // SAFETY: both descriptors were just made by pipe and nothing else owns them.
    unsafe {
        libc::fcntl(fds[0], libc::F_SETFD, libc::FD_CLOEXEC);
        libc::fcntl(fds[1], libc::F_SETFD, libc::FD_CLOEXEC);
        libc::fcntl(fds[0], libc::F_SETFL, libc::O_NONBLOCK);
        Some((
            std::os::fd::OwnedFd::from_raw_fd(fds[0]),
            std::os::fd::OwnedFd::from_raw_fd(fds[1]),
        ))
    }
}

#[cfg(unix)]
fn readable(master: std::os::fd::RawFd, wake: Option<std::os::fd::RawFd>) -> bool {
    let mut polled = [
        libc::pollfd {
            fd: master,
            events: libc::POLLIN,
            revents: 0,
        },
        libc::pollfd {
            fd: wake.unwrap_or(-1),
            events: libc::POLLIN,
            revents: 0,
        },
    ];
    loop {
        // SAFETY: polled is a live array of two pollfd entries for the length passed.
        let ready = unsafe { libc::poll(polled.as_mut_ptr(), 2, -1) };
        if ready >= 0 {
            return polled[0].revents != 0;
        }
        if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            return true;
        }
    }
}

#[cfg(unix)]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct TerminalRecord {
    pub id: String,
    pub folder: PathBuf,
    pub window: String,
    pub cols: u16,
    pub rows: u16,
    pub pid: Option<u32>,
    pub seq: u64,
    pub screen: String,
    pub cwd: Option<PathBuf>,
    #[serde(default)]
    pub title: Option<String>,
}

#[cfg(unix)]
struct AdoptedMaster(std::os::fd::OwnedFd);

#[cfg(unix)]
impl MasterPty for AdoptedMaster {
    fn resize(&self, size: PtySize) -> Result<(), anyhow::Error> {
        use std::os::fd::AsRawFd as _;
        let size = libc::winsize {
            ws_row: size.rows,
            ws_col: size.cols,
            ws_xpixel: size.pixel_width,
            ws_ypixel: size.pixel_height,
        };
        // SAFETY: the descriptor is this terminal's master and size is a live winsize.
        if unsafe { libc::ioctl(self.0.as_raw_fd(), libc::TIOCSWINSZ as _, &size as *const _) } != 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(())
    }

    fn get_size(&self) -> Result<PtySize, anyhow::Error> {
        use std::os::fd::AsRawFd as _;
        // SAFETY: winsize is plain data that ioctl fills in for this terminal's master.
        let mut size: libc::winsize = unsafe { std::mem::zeroed() };
        if unsafe {
            libc::ioctl(
                self.0.as_raw_fd(),
                libc::TIOCGWINSZ as _,
                &mut size as *mut _,
            )
        } != 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(PtySize {
            rows: size.ws_row,
            cols: size.ws_col,
            pixel_width: size.ws_xpixel,
            pixel_height: size.ws_ypixel,
        })
    }

    #[allow(
        clippy::disallowed_types,
        reason = "a terminal's own PTY descriptor, handed over by the host before it, not a path"
    )]
    fn try_clone_reader(&self) -> Result<Box<dyn Read + Send>, anyhow::Error> {
        Ok(Box::new(std::fs::File::from(self.0.try_clone()?)))
    }

    #[allow(
        clippy::disallowed_types,
        reason = "a terminal's own PTY descriptor, handed over by the host before it, not a path"
    )]
    fn take_writer(&self) -> Result<Box<dyn Write + Send>, anyhow::Error> {
        Ok(Box::new(std::fs::File::from(self.0.try_clone()?)))
    }

    fn process_group_leader(&self) -> Option<libc::pid_t> {
        use std::os::fd::AsRawFd as _;
        // SAFETY: tcgetpgrp only reads the terminal's foreground group.
        let group = unsafe { libc::tcgetpgrp(self.0.as_raw_fd()) };
        (group > 0).then_some(group)
    }

    fn as_raw_fd(&self) -> Option<std::os::fd::RawFd> {
        use std::os::fd::AsRawFd as _;
        Some(self.0.as_raw_fd())
    }

    fn tty_name(&self) -> Option<PathBuf> {
        None
    }
}

struct Terminal {
    id: String,
    folder: PathBuf,
    window: Mutex<String>,
    screen: Mutex<Screen>,
    input: Mutex<Option<mpsc::Sender<Input>>>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    size: Mutex<(u16, u16)>,
    pid: Option<u32>,
    killer: Mutex<Option<Box<dyn portable_pty::ChildKiller + Send + Sync>>>,
    detect: Mutex<Option<mpsc::Sender<()>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn pty_size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        cols: cols.max(2),
        rows: rows.max(2),
        pixel_width: 0,
        pixel_height: 0,
    }
}

impl Terminal {
    fn info(&self, created: bool) -> TerminalInfo {
        let screen = lock(&self.screen);
        TerminalInfo {
            id: self.id.clone(),
            window: lock(&self.window).clone(),
            folder: self.folder.clone(),
            seq: screen.seq,
            created,
            running: !screen.closed,
            title: screen.title.clone(),
        }
    }

    fn end(&self) {
        #[cfg(unix)]
        if let Some(pid) = self.pid.and_then(|pid| i32::try_from(pid).ok()) {
            // SAFETY: the shell leads its own session and process group; this only signals that group.
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
        if let Some(mut killer) = lock(&self.killer).take() {
            let _ = killer.kill();
        }
        self.release();
    }

    fn release(&self) {
        lock(&self.killer).take();
        lock(&self.input).take();
        lock(&self.detect).take();
    }
}

pub(crate) struct Terminals {
    clients: Arc<Clients>,
    open: Mutex<HashMap<String, Arc<Terminal>>>,
    home: PathBuf,
    gate: Arc<Gate>,
}

impl Terminals {
    pub(crate) fn new(clients: Arc<Clients>) -> Arc<Self> {
        Arc::new(Self {
            clients,
            open: Mutex::new(HashMap::new()),
            home: home_folder(),
            gate: Arc::new(Gate::new()),
        })
    }

    fn get(&self, id: &str) -> Result<Arc<Terminal>, HostError> {
        lock(&self.open)
            .get(id)
            .cloned()
            .ok_or_else(|| HostError::NotFound(format!("terminal {id}")))
    }

    pub(crate) fn count(&self) -> u32 {
        lock(&self.open).len() as u32
    }

    pub(crate) fn list(&self) -> Vec<TerminalInfo> {
        lock(&self.open)
            .values()
            .map(|terminal| terminal.info(false))
            .collect()
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "only resolves the thread's folder to start the shell in it; the shell's own sandbox decides what it may write"
    )]
    pub(crate) fn open(
        self: &Arc<Self>,
        client: u64,
        request: OpenRequest,
    ) -> Result<TerminalInfo, HostError> {
        if request.id.is_empty() || request.id.len() > 128 {
            return Err(HostError::Denied("that isn't a terminal".into()));
        }
        if let Ok(existing) = self.get(&request.id) {
            *lock(&existing.window) = request.window;
            lock(&existing.screen).subscribers.insert(client);
            return Ok(existing.info(false));
        }
        if lock(&self.open).len() >= MOST_OPEN {
            return Err(HostError::Denied(
                "Close a terminal before opening another.".into(),
            ));
        }
        let folder = std::fs::canonicalize(&request.folder)
            .ok()
            .filter(|folder| folder.is_dir())
            .ok_or_else(|| HostError::NotFound("That folder is gone.".into()))?;
        let writable = writable_folders(&request, &self.home);
        let pair = native_pty_system()
            .openpty(pty_size(request.cols, request.rows))
            .map_err(|error| {
                HostError::Failed(format!("A terminal could not be opened: {error}"))
            })?;
        let env = terminal_env(&request.env, &self.home);
        let running = start(&pair, &folder, &writable, &self.home, &env)?;
        drop(pair.slave);
        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|error| HostError::Failed(error.to_string()))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|error| HostError::Failed(error.to_string()))?;
        let killer = match &running {
            #[cfg(not(target_os = "macos"))]
            Running::Pty(child) => Some(child.clone_killer()),
            #[cfg(target_os = "macos")]
            Running::Sandboxed(_) => None,
            #[cfg(unix)]
            Running::Adopted(_) => None,
        };
        let vt =
            ghostty_vt::Terminal::new(request.cols.max(2), request.rows.max(2), SCROLLBACK_LINES)
                .map_err(|error| tracing::warn!(?error, "the terminal emulator didn't start"))
                .ok();
        let (input, inputs) = mpsc::channel();
        let (detect, detects) = mpsc::channel();
        let terminal = Arc::new(Terminal {
            id: request.id.clone(),
            folder,
            window: Mutex::new(request.window),
            screen: Mutex::new(Screen {
                vt,
                ring: VecDeque::new(),
                ring_start: 0,
                seq: 0,
                subscribers: HashSet::from([client]),
                cwd: None,
                osc: AgentOscStateTracker::default(),
                title: None,
                seen: None,
                closed: false,
                code: None,
            }),
            input: Mutex::new(Some(input)),
            master: Mutex::new(pair.master),
            size: Mutex::new((request.cols.max(2), request.rows.max(2))),
            pid: running.pid(),
            killer: Mutex::new(killer),
            detect: Mutex::new(Some(detect)),
        });
        lock(&self.open).insert(request.id.clone(), terminal.clone());
        spawn_writer(&terminal.id, writer, inputs);
        self.spawn_detector(terminal.clone(), detects);
        self.spawn_reader(terminal.clone(), reader, running);
        tracing::info!(event = "host.terminal.open", id = %terminal.id, "a terminal opened");
        Ok(terminal.info(true))
    }

    pub(crate) fn attach(
        &self,
        client: u64,
        id: &str,
        since_seq: Option<u64>,
    ) -> Result<TerminalInfo, HostError> {
        let terminal = self.get(id)?;
        {
            let mut screen = lock(&terminal.screen);
            screen.subscribers.insert(client);
            match since_seq {
                Some(seq) if seq >= screen.ring_start && seq <= screen.seq => {
                    let skip = (seq - screen.ring_start) as usize;
                    let bytes: Vec<u8> = screen.ring.iter().skip(skip).copied().collect();
                    if !bytes.is_empty() {
                        self.clients.send_always(
                            client,
                            HostEvent::TerminalOutput {
                                id: id.to_owned(),
                                seq,
                                bytes,
                            },
                        );
                    }
                }
                _ => {
                    self.clients.send_always(
                        client,
                        HostEvent::TerminalSnapshot {
                            id: id.to_owned(),
                            seq: screen.seq,
                            ansi: screen.snapshot(),
                        },
                    );
                }
            }
            if let Some((agent, state, title, cwd)) = screen.seen.clone() {
                self.clients.send_always(
                    client,
                    HostEvent::TerminalState {
                        id: id.to_owned(),
                        agent,
                        state,
                        title,
                        cwd,
                    },
                );
            }
            if screen.closed {
                self.clients.send_always(
                    client,
                    HostEvent::TerminalClosed {
                        id: id.to_owned(),
                        code: screen.code,
                    },
                );
            }
        }
        Ok(terminal.info(false))
    }

    pub(crate) fn detach(&self, client: u64, id: &str) {
        if let Ok(terminal) = self.get(id) {
            lock(&terminal.screen).subscribers.remove(&client);
        }
    }

    pub(crate) fn client_gone(&self, client: u64) {
        for terminal in lock(&self.open).values() {
            lock(&terminal.screen).subscribers.remove(&client);
        }
    }

    pub(crate) fn write(&self, id: &str, bytes: Vec<u8>) -> Result<(), HostError> {
        let terminal = self.get(id)?;
        let sent = lock(&terminal.input)
            .as_ref()
            .is_some_and(|input| input.send(Input::Bytes(bytes)).is_ok());
        if sent {
            Ok(())
        } else {
            Err(HostError::NotFound(format!("terminal {id}")))
        }
    }

    pub(crate) fn paste(&self, id: &str, text: String) -> Result<(), HostError> {
        let terminal = self.get(id)?;
        let bracketed = lock(&terminal.screen)
            .vt
            .as_ref()
            .and_then(|vt| vt.mode_get(BRACKETED_PASTE).ok())
            .unwrap_or(false);
        self.write(id, paste_payload(&text, bracketed))
    }

    pub(crate) fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<(), HostError> {
        let terminal = self.get(id)?;
        let size = pty_size(cols, rows);
        *lock(&terminal.size) = (size.cols, size.rows);
        if let Some(vt) = lock(&terminal.screen).vt.as_mut() {
            let _ = vt.resize(size.cols, size.rows, 1, 1);
        }
        let resized = lock(&terminal.master).resize(size);
        resized.map_err(|error| HostError::Failed(error.to_string()))
    }

    pub(crate) fn close(&self, id: &str) {
        let removed = lock(&self.open).remove(id);
        if let Some(terminal) = removed {
            terminal.end();
            tracing::info!(event = "host.terminal.close", %id, "a terminal was closed");
        }
    }

    pub(crate) fn close_all(&self) {
        let all: Vec<Arc<Terminal>> = lock(&self.open).drain().map(|(_, t)| t).collect();
        for terminal in all {
            terminal.end();
        }
    }

    fn spawn_reader(
        self: &Arc<Self>,
        terminal: Arc<Terminal>,
        mut reader: Box<dyn Read + Send>,
        mut running: Running,
    ) {
        let terminals = Arc::downgrade(self);
        let name = "misty-host-terminal-read";
        let gate = self.gate.clone();
        #[cfg(unix)]
        let master_fd = lock(&terminal.master).as_raw_fd();
        lock(&gate.pause).reading += 1;
        let spawned = crate::herdr::thread_spawn::spawn_named(name, move || {
            let mut chunk = vec![0_u8; READ_CHUNK];
            loop {
                gate.hold_while_paused();
                #[cfg(unix)]
                if let Some(master_fd) = master_fd {
                    use std::os::fd::AsRawFd as _;
                    let wake = gate.wake.as_ref().map(|(read, _)| read.as_raw_fd());
                    if !readable(master_fd, wake) {
                        continue;
                    }
                }
                match reader.read(&mut chunk) {
                    Ok(0) => break,
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => {
                        terminal.end();
                        break;
                    }
                    Ok(read) => {
                        let Some(terminals) = terminals.upgrade() else {
                            break;
                        };
                        let bytes = &chunk[..read];
                        let mut screen = lock(&terminal.screen);
                        let seq = screen.push(bytes);
                        for client in screen.subscribers.iter().copied() {
                            terminals.clients.send(
                                client,
                                HostEvent::TerminalOutput {
                                    id: terminal.id.clone(),
                                    seq,
                                    bytes: bytes.to_vec(),
                                },
                            );
                        }
                        drop(screen);
                        if let Some(detect) = lock(&terminal.detect).as_ref() {
                            let _ = detect.send(());
                        }
                    }
                }
            }
            {
                let mut pause = lock(&gate.pause);
                pause.reading = pause.reading.saturating_sub(1);
                gate.changed.notify_all();
            }
            let code = running.wait();
            terminal.release();
            let subscribers: Vec<u64> = {
                let mut screen = lock(&terminal.screen);
                screen.closed = true;
                screen.code = code;
                screen.subscribers.iter().copied().collect()
            };
            if let Some(terminals) = terminals.upgrade() {
                if terminals.holds(&terminal) {
                    for client in subscribers {
                        terminals.clients.send_always(
                            client,
                            HostEvent::TerminalClosed {
                                id: terminal.id.clone(),
                                code,
                            },
                        );
                    }
                    terminals.forget_later(terminal.clone(), KEPT_AFTER_EXIT);
                }
            }
            tracing::info!(event = "host.terminal.ended", id = %terminal.id, ?code, "a terminal's shell ended");
        });
        if let Err(error) = spawned {
            tracing::warn!(%error, "couldn't read a terminal");
        }
    }

    fn holds(&self, terminal: &Arc<Terminal>) -> bool {
        lock(&self.open)
            .get(&terminal.id)
            .is_some_and(|held| Arc::ptr_eq(held, terminal))
    }

    fn forget_later(self: &Arc<Self>, terminal: Arc<Terminal>, after: Duration) {
        let id = terminal.id.clone();
        let terminals = Arc::downgrade(self);
        let spawned =
            crate::herdr::thread_spawn::spawn_named("misty-host-terminal-closed", move || {
                std::thread::sleep(after);
                let Some(terminals) = terminals.upgrade() else {
                    return;
                };
                let mut open = lock(&terminals.open);
                if open
                    .get(&terminal.id)
                    .is_some_and(|held| Arc::ptr_eq(held, &terminal))
                {
                    open.remove(&terminal.id);
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "couldn't keep a closed terminal for a moment");
            lock(&self.open).remove(&id);
        }
    }

    #[cfg(unix)]
    pub(crate) fn pause_readers(&self, within: Duration) -> bool {
        let deadline = Instant::now() + within;
        let mut pause = lock(&self.gate.pause);
        pause.paused = true;
        #[cfg(unix)]
        if let Some((_, write)) = self.gate.wake.as_ref() {
            use std::os::fd::AsRawFd as _;
            // SAFETY: writes one byte from a live buffer to the gate's own pipe.
            unsafe {
                libc::write(write.as_raw_fd(), b"w".as_ptr().cast(), 1);
            }
        }
        while pause.parked < pause.reading {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            pause = self
                .gate
                .changed
                .wait_timeout(pause, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }

    #[cfg(unix)]
    pub(crate) fn resume_readers(&self) {
        #[cfg(unix)]
        if let Some((read, _)) = self.gate.wake.as_ref() {
            use std::os::fd::AsRawFd as _;
            let mut drained = [0_u8; 64];
            // SAFETY: reads into a live buffer from the gate's own non-blocking pipe.
            while unsafe {
                libc::read(read.as_raw_fd(), drained.as_mut_ptr().cast(), drained.len())
            } > 0
            {}
        }
        lock(&self.gate.pause).paused = false;
        self.gate.changed.notify_all();
    }

    #[cfg(unix)]
    pub(crate) fn export(&self) -> Vec<(TerminalRecord, std::os::fd::OwnedFd)> {
        use base64::Engine as _;
        use std::os::fd::{BorrowedFd, RawFd};
        let open: Vec<Arc<Terminal>> = lock(&self.open).values().cloned().collect();
        open.into_iter()
            .filter_map(|terminal| {
                let raw: RawFd = lock(&terminal.master).as_raw_fd()?;
                // SAFETY: the master stays open in this terminal while it is borrowed to be duplicated.
                let fd = unsafe { BorrowedFd::borrow_raw(raw) }
                    .try_clone_to_owned()
                    .ok()?;
                let screen = lock(&terminal.screen);
                if screen.closed {
                    return None;
                }
                let (cols, rows) = *lock(&terminal.size);
                let record = TerminalRecord {
                    id: terminal.id.clone(),
                    folder: terminal.folder.clone(),
                    window: lock(&terminal.window).clone(),
                    cols,
                    rows,
                    pid: terminal.pid,
                    seq: screen.seq,
                    screen: base64::engine::general_purpose::STANDARD.encode(screen.snapshot()),
                    cwd: screen.cwd.clone(),
                    title: screen.title.clone(),
                };
                Some((record, fd))
            })
            .collect()
    }

    #[cfg(unix)]
    pub(crate) fn adopt(self: &Arc<Self>, record: TerminalRecord, fd: std::os::fd::OwnedFd) {
        use base64::Engine as _;
        let master: Box<dyn MasterPty + Send> = Box::new(AdoptedMaster(fd));
        let (Ok(reader), Ok(writer)) = (master.try_clone_reader(), master.take_writer()) else {
            tracing::warn!(id = %record.id, "couldn't take over a terminal");
            return;
        };
        let mut vt =
            ghostty_vt::Terminal::new(record.cols.max(2), record.rows.max(2), SCROLLBACK_LINES)
                .ok();
        let drawn = base64::engine::general_purpose::STANDARD
            .decode(record.screen.as_bytes())
            .unwrap_or_default();
        if let Some(vt) = vt.as_mut() {
            vt.write(&drawn);
        }
        let (input, inputs) = mpsc::channel();
        let (detect, detects) = mpsc::channel();
        let terminal = Arc::new(Terminal {
            id: record.id.clone(),
            folder: record.folder,
            window: Mutex::new(record.window),
            screen: Mutex::new(Screen {
                vt,
                ring: VecDeque::new(),
                ring_start: record.seq.max(1),
                seq: record.seq,
                subscribers: HashSet::new(),
                cwd: record.cwd,
                osc: AgentOscStateTracker::default(),
                title: record.title,
                seen: None,
                closed: false,
                code: None,
            }),
            input: Mutex::new(Some(input)),
            master: Mutex::new(master),
            size: Mutex::new((record.cols, record.rows)),
            pid: record.pid,
            killer: Mutex::new(None),
            detect: Mutex::new(Some(detect)),
        });
        lock(&self.open).insert(record.id.clone(), terminal.clone());
        spawn_writer(&terminal.id, writer, inputs);
        self.spawn_detector(terminal.clone(), detects);
        let running = Running::Adopted(record.pid.unwrap_or(0));
        self.spawn_reader(terminal.clone(), reader, running);
        tracing::info!(event = "host.terminal.adopt", id = %terminal.id, "took over a terminal");
    }

    fn spawn_detector(self: &Arc<Self>, terminal: Arc<Terminal>, changes: mpsc::Receiver<()>) {
        let terminals = Arc::downgrade(self);
        let spawned =
            crate::herdr::thread_spawn::spawn_named("misty-host-terminal-detect", move || {
                while changes.recv().is_ok() {
                    let began = Instant::now();
                    loop {
                        match changes.recv_timeout(DETECT_SETTLE) {
                            Ok(()) if began.elapsed() < DETECT_AT_LEAST => continue,
                            Ok(()) | Err(mpsc::RecvTimeoutError::Timeout) => break,
                            Err(mpsc::RecvTimeoutError::Disconnected) => return,
                        }
                    }
                    let Some(terminals) = terminals.upgrade() else {
                        return;
                    };
                    terminals.detect(&terminal);
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "couldn't watch a terminal for agents");
        }
    }

    fn detect(&self, terminal: &Terminal) {
        let agent = terminal
            .pid
            .and_then(detect::foreground_job)
            .and_then(|job| detect::identify_agent_in_job(&job))
            .map(|(agent, _)| agent);
        let mut screen = lock(&terminal.screen);
        let text = screen.tail_text();
        let found = detect::detect_agent_with_osc(
            agent,
            &text,
            screen.osc.latest_title(),
            screen.osc.latest_progress(),
        );
        let seen: Seen = (
            agent.map(|agent| detect::agent_label(agent).to_owned()),
            state_of(found.state),
            screen.title.clone(),
            screen.cwd.clone(),
        );
        if screen.seen.as_ref() == Some(&seen) {
            return;
        }
        screen.seen = Some(seen.clone());
        let subscribers: Vec<u64> = screen.subscribers.iter().copied().collect();
        drop(screen);
        for client in subscribers {
            self.clients.send(
                client,
                HostEvent::TerminalState {
                    id: terminal.id.clone(),
                    agent: seen.0.clone(),
                    state: seen.1,
                    title: seen.2.clone(),
                    cwd: seen.3.clone(),
                },
            );
        }
    }
}

fn state_of(state: detect::AgentState) -> AgentState {
    match state {
        detect::AgentState::Idle => AgentState::Idle,
        detect::AgentState::Working => AgentState::Working,
        detect::AgentState::Blocked => AgentState::Blocked,
        detect::AgentState::Unknown => AgentState::Unknown,
    }
}

fn paste_payload(text: &str, bracketed: bool) -> Vec<u8> {
    let cleaned: String = text
        .chars()
        .filter(|character| *character != '\u{1b}')
        .collect();
    if !bracketed {
        return cleaned.into_bytes();
    }
    let mut payload = Vec::with_capacity(cleaned.len() + PASTE_START.len() + PASTE_END.len());
    payload.extend_from_slice(PASTE_START);
    payload.extend_from_slice(cleaned.as_bytes());
    payload.extend_from_slice(PASTE_END);
    payload
}

fn spawn_writer(id: &str, mut writer: Box<dyn Write + Send>, inputs: mpsc::Receiver<Input>) {
    let id = id.to_owned();
    let spawned = crate::herdr::thread_spawn::spawn_named("misty-host-terminal-write", move || {
        for Input::Bytes(bytes) in inputs {
            if writer
                .write_all(&bytes)
                .and_then(|()| writer.flush())
                .is_err()
            {
                tracing::debug!(%id, "a terminal stopped taking input");
                break;
            }
        }
    });
    if let Err(error) = spawned {
        tracing::warn!(%error, "couldn't write to a terminal");
    }
}

fn home_folder() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .unwrap_or_else(|| PathBuf::from("/"))
}

const ENGINE_HOME_FOLDERS: &[&str] = &[
    ".claude",
    ".codex",
    ".grok",
    ".gemini/antigravity-cli",
    ".local/share/claude",
    ".local/state/claude",
    ".cache/claude",
];

#[allow(
    clippy::disallowed_methods,
    reason = "resolves the folders lent to the chat's agent and the engines' own folders to name them in the terminal's sandbox, reading and writing nothing through them"
)]
fn writable_folders(request: &OpenRequest, home: &Path) -> Vec<PathBuf> {
    let mut writable: Vec<PathBuf> = request
        .lent
        .iter()
        .filter(|(_, writes)| *writes)
        .map(|(root, _)| root.clone())
        .chain(request.engine_folders.iter().cloned())
        .chain(ENGINE_HOME_FOLDERS.iter().map(|name| home.join(name)))
        .filter_map(|folder| std::fs::canonicalize(&folder).ok())
        .filter(|folder| folder.is_dir() && folder != home && folder.parent().is_some())
        .collect();
    writable.sort();
    writable.dedup();
    writable
}

fn locale(env: &[(String, String)]) -> String {
    let found = env
        .iter()
        .find(|(name, _)| name == "LANG")
        .map(|(_, value)| value.clone())
        .or_else(|| std::env::var("LANG").ok())
        .unwrap_or_default();
    let lower = found.to_lowercase();
    if lower.contains("utf-8") || lower.contains("utf8") {
        found
    } else {
        "en_US.UTF-8".to_owned()
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "checks that the person's login shell is a program before starting it"
)]
fn shell_of(env: &[(String, String)]) -> PathBuf {
    #[cfg(windows)]
    {
        let _ = env;
        PathBuf::from(std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into()))
    }
    #[cfg(not(windows))]
    {
        env.iter()
            .find(|(name, _)| name == "SHELL")
            .map(|(_, value)| PathBuf::from(value))
            .or_else(|| std::env::var_os("SHELL").map(PathBuf::from))
            .filter(|shell| shell.is_absolute() && shell.is_file())
            .unwrap_or_else(|| PathBuf::from("/bin/zsh"))
    }
}

const PASSED_ON: &[&str] = &[
    "PATH", "SHELL", "LANG", "LC_ALL", "LC_CTYPE", "USER", "LOGNAME",
];

fn terminal_env(given: &[(String, String)], home: &Path) -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = given
        .iter()
        .filter(|(name, _)| PASSED_ON.contains(&name.as_str()))
        .cloned()
        .collect();
    for name in ["USER", "LOGNAME", "TMPDIR"] {
        if !env.iter().any(|(have, _)| have == name) {
            if let Ok(value) = std::env::var(name) {
                env.push((name.to_owned(), value));
            }
        }
    }
    env.retain(|(name, _)| name != "LANG");
    env.push(("LANG".into(), locale(given)));
    env.push(("HOME".into(), home.to_string_lossy().into_owned()));
    env.push((
        "SHELL".into(),
        shell_of(given).to_string_lossy().into_owned(),
    ));
    env.push(("TERM".into(), "xterm-256color".into()));
    env.push(("COLORTERM".into(), "truecolor".into()));
    env.push(("TERM_PROGRAM".into(), "Misty".into()));
    let mut seen = HashSet::new();
    let mut deduped: Vec<(String, String)> = env
        .into_iter()
        .rev()
        .filter(|(name, _)| seen.insert(name.clone()))
        .collect();
    deduped.reverse();
    deduped
}

#[cfg(target_os = "macos")]
fn start(
    pair: &portable_pty::PtyPair,
    folder: &Path,
    writable: &[PathBuf],
    home: &Path,
    env: &[(String, String)],
) -> Result<Running, HostError> {
    let master = pair
        .master
        .as_raw_fd()
        .ok_or_else(|| HostError::Failed("A terminal could not be opened.".into()))?;
    let shell = shell_of(env);
    let mut command =
        ::files::sandbox::seatbelt::person_terminal_command(&::files::sandbox::seatbelt::PersonTerminal {
            shell: &shell,
            workspace: folder,
            writable,
            home,
            env,
            master,
        })
        .map_err(HostError::Failed)?;
    let child = command
        .spawn()
        .map_err(|error| HostError::Failed(format!("The shell could not be started: {error}")))?;
    Ok(Running::Sandboxed(child))
}

#[cfg(not(target_os = "macos"))]
fn start(
    pair: &portable_pty::PtyPair,
    folder: &Path,
    _writable: &[PathBuf],
    _home: &Path,
    env: &[(String, String)],
) -> Result<Running, HostError> {
    let mut command = portable_pty::CommandBuilder::new(shell_of(env));
    #[cfg(not(windows))]
    {
        command.arg("-l");
        command.arg("-i");
    }
    command.cwd(folder);
    for (name, value) in env {
        command.env(name, value);
    }
    let child = pair
        .slave
        .spawn_command(command)
        .map_err(|error| HostError::Failed(format!("The shell could not be started: {error}")))?;
    Ok(Running::Pty(child))
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "tests build their fixtures in their own temporary folders"
)]
mod tests {
    use super::*;

    #[test]
    fn a_paste_is_bracketed_only_when_the_program_asked() {
        assert_eq!(paste_payload("ls\n", false), b"ls\n");
        assert_eq!(
            paste_payload("a\u{1b}[201~b", true),
            b"\x1b[200~a[201~b\x1b[201~"
        );
    }

    #[test]
    fn the_working_folder_comes_from_osc7() {
        assert_eq!(
            cwd_from_osc7(b"file://mac.local/Users/me/My%20Docs"),
            Some(PathBuf::from("/Users/me/My Docs"))
        );
        assert_eq!(cwd_from_osc7(b"nonsense"), None);
    }

    #[test]
    fn the_title_comes_from_osc_0_and_2_without_an_agent_s_activity_glyph() {
        let mut screen = screen_with(ghostty_vt::Terminal::new(40, 10, SCROLLBACK_LINES).unwrap());
        screen.push(b"\x1b]0;zsh\x07$ ");
        assert_eq!(screen.title.as_deref(), Some("zsh"));
        screen.push(b"\x1b]2;\xe2\x9c\xb3 Fixing the ");
        assert_eq!(
            screen.title.as_deref(),
            Some("zsh"),
            "a title cut across reads waits for its end"
        );
        screen.push(b"login page\x1b\\");
        assert_eq!(screen.title.as_deref(), Some("Fixing the login page"));
        screen.push(b"\x1b]0;\x07");
        assert_eq!(screen.title, None);
    }

    #[test]
    fn the_ring_keeps_the_newest_megabyte_and_counts_every_byte() {
        let mut screen = Screen {
            vt: None,
            ring: VecDeque::new(),
            ring_start: 0,
            seq: 0,
            subscribers: HashSet::new(),
            cwd: None,
            osc: AgentOscStateTracker::default(),
            title: None,
            seen: None,
            closed: false,
            code: None,
        };
        assert_eq!(screen.push(b"hello"), 0);
        assert_eq!(screen.snapshot(), b"hello");
        let big = vec![b'x'; RING_BYTES];
        assert_eq!(screen.push(&big), 5);
        assert_eq!(screen.seq, (RING_BYTES + 5) as u64);
        assert_eq!(screen.ring_start, 5);
        assert_eq!(screen.ring.len(), RING_BYTES);
    }

    fn screen_with(vt: ghostty_vt::Terminal) -> Screen {
        Screen {
            vt: Some(vt),
            ring: VecDeque::new(),
            ring_start: 1,
            seq: 1,
            subscribers: HashSet::new(),
            cwd: None,
            osc: AgentOscStateTracker::default(),
            title: None,
            seen: None,
            closed: false,
            code: None,
        }
    }

    #[test]
    fn a_snapshot_keeps_the_alternate_screen_the_cursor_and_the_modes() {
        let mut vt = ghostty_vt::Terminal::new(40, 10, SCROLLBACK_LINES).unwrap();
        vt.write(b"before\r\n\x1b[?1049h\x1b[?1h\x1b[?2004h\x1b[?1000h\x1b[?1006h\x1b[?25l");
        vt.write(b"\x1b[2;1Hin the editor\x1b[3;5H");
        let snapshot = String::from_utf8(screen_with(vt).snapshot()).unwrap();
        assert!(snapshot.starts_with("\x1b[?1049h"), "{snapshot:?}");
        assert!(snapshot.contains("in the editor"));
        assert!(!snapshot.contains("before"));
        let tail = &snapshot[snapshot.rfind("\x1b[0m").unwrap()..];
        assert!(tail.starts_with("\x1b[0m\x1b[3;5H"), "{tail:?}");
        for mode in [
            "\x1b[?1h",
            "\x1b[?1000h",
            "\x1b[?1006h",
            "\x1b[?2004h",
            "\x1b[?25l",
        ] {
            assert!(tail.contains(mode), "{mode:?} in {tail:?}");
        }
        assert!(!tail.contains("?7l"));
    }

    #[test]
    fn a_snapshot_of_the_main_screen_puts_the_cursor_back_on_its_row() {
        let mut vt = ghostty_vt::Terminal::new(20, 5, SCROLLBACK_LINES).unwrap();
        for line in 0..12 {
            vt.write(format!("line {line}\r\n").as_bytes());
        }
        vt.write(b"$ ");
        let snapshot = String::from_utf8(screen_with(vt).snapshot()).unwrap();
        assert!(!snapshot.contains("?1049h"));
        assert!(snapshot.contains("line 0"));
        assert!(snapshot.ends_with("\x1b[0m\x1b[5;3H"), "{snapshot:?}");
        let body = &snapshot[..snapshot.rfind("\x1b[0m").unwrap()];
        let mut replayed = ghostty_vt::Terminal::new(20, 5, SCROLLBACK_LINES).unwrap();
        replayed.write(snapshot.as_bytes());
        assert_eq!(replayed.cursor_y().unwrap(), 4);
        assert_eq!(cursor_column(&replayed).unwrap(), 2);
        assert!(body.matches("\r\n").count() >= 12);
        assert!(!body.contains("\r\r"));
    }

    #[test]
    fn a_huge_scrollback_is_cut_to_fit_one_frame() {
        let mut vt = ghostty_vt::Terminal::new(400, 10, SCROLLBACK_LINES).unwrap();
        let row = format!("\x1b[31m{}\x1b[0m\r\n", "y".repeat(399));
        for _ in 0..SCROLLBACK_LINES {
            vt.write(row.as_bytes());
        }
        let snapshot = screen_with(vt).snapshot();
        assert!(snapshot.len() <= SNAPSHOT_MOST + 4096);
        assert!(protocol::wire::encode_frame(&HostEvent::TerminalSnapshot {
            id: "t".into(),
            seq: 0,
            ansi: snapshot,
        })
        .is_ok());
    }

    #[test]
    fn a_terminal_writes_only_to_the_engines_own_folders_in_home() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path().canonicalize().unwrap();
        for folder in [
            ".claude",
            ".codex",
            ".config/git",
            ".local/bin",
            ".local/share/claude",
            "Library/Keychains",
            "Library/Application Support/Claude",
        ] {
            std::fs::create_dir_all(home.join(folder)).unwrap();
        }
        let request = OpenRequest {
            id: "t".into(),
            window: "w".into(),
            folder: home.clone(),
            lent: Vec::new(),
            engine_folders: Vec::new(),
            env: Vec::new(),
            cols: 80,
            rows: 24,
        };
        let writable = writable_folders(&request, &home);
        assert_eq!(
            writable,
            [".claude", ".codex", ".local/share/claude"]
                .map(|folder| home.join(folder))
                .to_vec()
        );
    }

    #[test]
    fn a_terminal_gets_the_persons_shell_and_misty_names_itself() {
        let env = terminal_env(
            &[
                ("PATH".into(), "/opt/bin:/usr/bin".into()),
                ("LANG".into(), "C".into()),
                ("SECRET".into(), "no".into()),
            ],
            Path::new("/Users/me"),
        );
        let get = |name: &str| {
            env.iter()
                .find(|(have, _)| have == name)
                .map(|(_, value)| value.as_str())
        };
        assert_eq!(get("PATH"), Some("/opt/bin:/usr/bin"));
        assert_eq!(get("LANG"), Some("en_US.UTF-8"));
        assert_eq!(get("HOME"), Some("/Users/me"));
        assert_eq!(get("TERM_PROGRAM"), Some("Misty"));
        assert_eq!(get("SECRET"), None);
    }
}
