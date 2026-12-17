use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use portable_pty::{native_pty_system, MasterPty, PtySize};
use protocol::{AgentState, HostError, HostEvent, TerminalInfo};

use crate::clients::Clients;
use crate::herdr::agent_resume;
use crate::herdr::background_agent::{AgentJobStatus, AgentJobTracker};
use crate::herdr::detect;
use crate::herdr::osc::{AgentOscStateTracker, ProgramStatusQuery};
use crate::herdr::persist::writer::PersistenceWriter;
use crate::herdr::terminal::state::TerminalState as HerdrTerminalState;
use crate::herdr::terminal::title::stripped_terminal_title;
use crate::herdr::terminal::TerminalId;
use crate::notify::Notices;

#[path = "terminal_agent.rs"]
mod workspace_agent;

#[path = "terminal_cursor.rs"]
mod terminal_cursor;
use terminal_cursor::TuiCursor;

#[path = "terminal_tui.rs"]
mod tui;

pub(crate) const MOST_OPEN: usize = 32;
// A sibling namespace of tui-UUID. It is excluded from shared inventories,
// snapshots, shell APIs and desktop TUI attachment by the same prefix checks.
pub(crate) const PAIRED_PREFIX: &str = "tui-paired-";

pub(crate) fn paired_tui(id: &str) -> bool {
    let Some((owner, client)) = id
        .strip_prefix(PAIRED_PREFIX)
        .and_then(|s| s.split_once("-herdr-"))
    else {
        return false;
    };
    [owner, client].iter().all(|s| {
        s.len() == 32 && s.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    })
}

pub(crate) fn bundled_tui_available() -> bool {
    tui::program().is_ok()
}

#[cfg(all(test, unix))]
pub(crate) fn isolated_tui(
    owner: &protocol::TuiOwner,
    folder: &Path,
) -> (PathBuf, Vec<(String, String)>) {
    let home = PathBuf::from(std::env::var_os("MISTY_TEST_PAIRED_HOME").unwrap());
    assert_eq!(std::env::current_dir().unwrap(), home);
    let mut env = terminal_env(&[], &home);
    let program = tui::prepare(owner, folder, &mut env, &mut Vec::new()).unwrap();
    assert_eq!(program, home.join("misty-tui"));
    (program, env)
}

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
    pub account: Option<String>,
    pub window: String,
    pub folder: PathBuf,
    pub lent: Vec<(PathBuf, bool)>,
    pub engine_folders: Vec<PathBuf>,
    pub env: Vec<(String, String)>,
    pub cols: u16,
    pub rows: u16,
}

type Seen = (
    Option<String>,
    AgentState,
    Option<String>,
    Option<PathBuf>,
    Option<String>,
    Option<Vec<String>>,
);

#[derive(Debug, Clone)]
pub(crate) enum TerminalApiEvent {
    Opened {
        id: String,
        folder: PathBuf,
    },
    State {
        id: String,
        agent: Option<String>,
        state: AgentState,
        title: Option<String>,
        custom_label: Option<String>,
        cwd: Option<PathBuf>,
        resume_command: Option<Vec<String>>,
    },
    Output {
        id: String,
        seq: u64,
        text: String,
    },
    Closed {
        id: String,
        code: Option<i32>,
    },
}

struct Screen {
    vt: Option<ghostty_vt::Terminal>,
    tui_cursor: Option<TuiCursor>,
    ring: VecDeque<u8>,
    ring_start: u64,
    seq: u64,
    subscribers: HashSet<u64>,
    cwd: Option<PathBuf>,
    osc: AgentOscStateTracker,
    herdr_state: HerdrTerminalState,
    job_tracker: AgentJobTracker,
    title: Option<String>,
    seen: Option<Seen>,
    resume_command: Option<Vec<String>>,
    // Unlike the restorable command, this is only evidence for the current foreground job.
    // Never persist it or infer it from the terminal title, OSC state or scrollback.
    foreground_resume: Option<Vec<String>>,
    closed: bool,
    code: Option<i32>,
}

impl Screen {
    fn push(
        &mut self,
        bytes: &[u8],
    ) -> (
        u64,
        Vec<ProgramStatusQuery>,
        Vec<Option<detect::ProgramStatus>>,
    ) {
        let start = self.seq;
        if let Some(cursor) = self.tui_cursor.as_mut() {
            cursor.observe(bytes);
        }
        if let Some(vt) = self.vt.as_mut() {
            vt.write(bytes);
            for change in vt.take_pwd_changes() {
                if let Some(cwd) = cwd_from_osc7(&change) {
                    self.cwd = Some(cwd.clone());
                    self.herdr_state.cwd = cwd;
                }
            }
        }
        if self.osc.observe(bytes) {
            self.title = self.osc.terminal_title().and_then(stripped_terminal_title);
            self.herdr_state
                .set_terminal_title(self.osc.terminal_title().map(str::to_owned));
        }
        let queries = self.osc.take_status_queries();
        let reports = self.osc.take_status_reports();
        self.ring.extend(bytes);
        let over = self.ring.len().saturating_sub(RING_BYTES);
        if over > 0 {
            self.ring.drain(..over);
            self.ring_start += over as u64;
        }
        self.seq += bytes.len() as u64;
        (start, queries, reports)
    }

    fn effective_agent(&self) -> Option<String> {
        self.herdr_state
            .effective_agent_label()
            .map(str::to_owned)
            .or_else(|| self.seen.as_ref().and_then(|s| s.0.clone()))
    }

    fn effective_state(&self) -> AgentState {
        let herdr = state_of(self.herdr_state.state);
        if herdr != AgentState::Unknown {
            herdr
        } else {
            self.seen
                .as_ref()
                .map(|s| s.1)
                .unwrap_or(AgentState::Unknown)
        }
    }

    fn custom_label(&self) -> Option<String> {
        self.herdr_state.manual_label.clone()
    }

    fn snapshot(&self) -> Vec<u8> {
        if self.ring_start == 0 {
            return self.ring.iter().copied().collect();
        }
        let Some(vt) = self.vt.as_ref() else {
            return self.newest_ring();
        };
        draw(vt, self.tui_cursor.as_ref()).unwrap_or_else(|_| self.newest_ring())
    }

    // Like Herdr's src/pane/kitty_keyboard.rs, restore negotiated keyboard
    // state during a host handoff. The outer Herdr client replaces a single
    // entry (src/terminal_modes.rs). Its server owns the child pane stacks.
    fn herdr_frame(&self, id: &str) -> Option<Vec<u8>> {
        let local = protocol::valid_tui_id(id);
        if !local && !paired_tui(id) {
            return None;
        }
        let vt = self.vt.as_ref()?;
        if vt.active_screen().ok()? != ghostty_vt::ActiveScreen::Alternate {
            return None;
        }
        let mut frame = draw(vt, self.tui_cursor.as_ref()).ok()?;
        if let Ok(flags @ 1..=31) = vt.kitty_keyboard_flags() {
            // Paired viewers accept only Herdr's normal and report-all modes.
            if local || matches!(flags, 7 | 31) {
                frame.extend_from_slice(format!("\x1b[>{flags}u").as_bytes());
            }
        }
        Some(frame)
    }

    #[cfg(unix)]
    fn handoff_snapshot(&self, id: &str) -> Vec<u8> {
        // An intact ring already contains the original mode changes.
        if self.ring_start != 0 {
            if let Some(frame) = self.herdr_frame(id) {
                return frame;
            }
        }
        self.snapshot()
    }

    #[cfg(unix)]
    fn restore_handoff(
        id: &str,
        cols: u16,
        rows: u16,
        bytes: &[u8],
    ) -> (Option<ghostty_vt::Terminal>, Option<TuiCursor>) {
        let mut vt = ghostty_vt::Terminal::new(cols.max(2), rows.max(2), SCROLLBACK_LINES).ok();
        if let Some(vt) = vt.as_mut() {
            vt.write(bytes);
        }
        let mut tui_cursor = TuiCursor::new(id);
        if let Some(cursor) = tui_cursor.as_mut() {
            cursor.observe(bytes);
        }
        (vt, tui_cursor)
    }

    // Replaying a whole Herdr session into xterm would also replay startup device
    // queries. Once its full-screen client has drawn, send only the current frame
    // and active input modes. The initial probe must still reach the first viewer.
    fn attach_snapshot(&self, id: &str) -> Vec<u8> {
        if let Some(frame) = self.herdr_frame(id) {
            // Appearance queries belong only to a viewer, never to a host handoff.
            #[cfg(unix)]
            let frame = [frame, b"\x1b[?2031h\x1b[?996n".to_vec()].concat();
            return frame;
        }
        if id.starts_with(PAIRED_PREFIX) && !paired_tui(id) {
            return self
                .vt
                .as_ref()
                .and_then(|vt| draw(vt, None).ok())
                .unwrap_or_else(|| self.snapshot());
        }
        self.snapshot()
    }

    fn newest_ring(&self) -> Vec<u8> {
        let skip = self.ring.len().saturating_sub(SNAPSHOT_MOST);
        self.ring.iter().skip(skip).copied().collect()
    }

    fn tail_text(&self) -> String {
        self.tail_lines(DETECT_ROWS)
    }

    fn tail_lines(&self, max_lines: usize) -> String {
        let Some(vt) = self.vt.as_ref() else {
            return String::from_utf8_lossy(&self.ring.iter().copied().collect::<Vec<_>>())
                .into_owned();
        };
        (|| -> Result<String, ghostty_vt::Error> {
            let total = vt.total_rows()?;
            let cols = vt.cols()?;
            if total == 0 || cols == 0 {
                return Ok(String::new());
            }
            let start = total.saturating_sub(max_lines.max(1));
            vt.read_text_screen((0, start as u32), (cols - 1, (total - 1) as u32), false)
        })()
        .unwrap_or_default()
    }
}

const PERSIST_SCROLLBACK_LINES: usize = 500;
const PERSIST_MAX_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct PersistedTerminalSnapshot {
    pub id: String,
    pub folder: PathBuf,
    pub cols: u16,
    pub rows: u16,
    pub title: Option<String>,
    pub cwd: Option<PathBuf>,
    pub scrollback_text: String,
    #[serde(default)]
    pub screen_ansi: Option<String>,
    #[serde(default)]
    pub custom_label: Option<String>,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub state: AgentState,
    #[serde(default)]
    pub resume_command: Option<Vec<String>>,
    pub saved_at_ms: u64,
}

fn snapshot_filename(id: &str) -> String {
    let mut encoded = String::with_capacity(id.len() + 5);
    for byte in id.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("_{byte:02x}"));
        }
    }
    if encoded.is_empty() {
        encoded.push_str("terminal");
    }
    encoded.push_str(".json");
    encoded
}

fn save_snapshot(dir: &Path, snapshot: &PersistedTerminalSnapshot) {
    let path = dir.join(snapshot_filename(&snapshot.id));
    if let Err(error) = crate::herdr::persist::io::save_json_to_path(&path, snapshot) {
        tracing::warn!(id = %snapshot.id, %error, "couldn't persist terminal snapshot");
    }
}

#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "terminal snapshots live in the host's own session folder"
)]
fn load_snapshot(dir: &Path, id: &str) -> Option<PersistedTerminalSnapshot> {
    let path = dir.join(snapshot_filename(id));
    let bytes = std::fs::read(&path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn restore_banner(snapshot: &PersistedTerminalSnapshot) -> Vec<u8> {
    let trimmed = snapshot.scrollback_text.trim_end();
    if trimmed.is_empty() && snapshot.resume_command.is_none() {
        return Vec::new();
    }
    let mut out = String::new();
    if !trimmed.is_empty() {
        out.push_str("\x1b[2m--- Restored scrollback ---\x1b[0m\r\n");
        for line in trimmed.lines() {
            out.push_str(line);
            out.push_str("\r\n");
        }
        out.push_str("\x1b[2m--- End restored scrollback ---\x1b[0m\r\n");
    }
    if let Some(cmd) = &snapshot.resume_command {
        out.push_str(&format!(
            "\x1b[2m[Agent resume available: {}]\x1b[0m\r\n",
            cmd.join(" ")
        ));
    }
    out.into_bytes()
}

fn official_source_and_name(agent: detect::Agent) -> Option<(&'static str, &'static str)> {
    match agent {
        detect::Agent::Claude => Some(("herdr:claude", "claude")),
        detect::Agent::Codex => Some(("herdr:codex", "codex")),
        detect::Agent::GithubCopilot => Some(("herdr:copilot", "copilot")),
        detect::Agent::Devin => Some(("herdr:devin", "devin")),
        detect::Agent::Droid => Some(("herdr:droid", "droid")),
        detect::Agent::Kimi => Some(("herdr:kimi", "kimi")),
        detect::Agent::Mastracode => Some(("herdr:mastracode", "mastracode")),
        detect::Agent::Pi => Some(("herdr:pi", "pi")),
        detect::Agent::Omp => Some(("herdr:omp", "omp")),
        detect::Agent::Hermes => Some(("herdr:hermes", "hermes")),
        detect::Agent::OpenCode => Some(("herdr:opencode", "opencode")),
        detect::Agent::Qodercli => Some(("herdr:qodercli", "qodercli")),
        detect::Agent::Qwen => Some(("herdr:qwen", "qwen")),
        detect::Agent::Kilo => Some(("herdr:kilo", "kilo")),
        detect::Agent::Cursor => Some(("herdr:cursor", "cursor")),
        detect::Agent::Antigravity => Some(("herdr:antigravity_cli", "agy")),
        detect::Agent::Grok => Some(("herdr:grok", "grok")),
        detect::Agent::Letta => Some(("herdr:letta", "letta")),
        _ => None,
    }
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    let prefix = format!("{flag}=");
    for (idx, arg) in args.iter().enumerate() {
        if let Some(rest) = arg.strip_prefix(&prefix) {
            if !rest.is_empty() && !rest.starts_with('-') {
                return Some(rest.to_owned());
            }
        }
        if arg == flag {
            if let Some(next) = args.get(idx + 1) {
                if !next.is_empty() && !next.starts_with('-') {
                    return Some(next.clone());
                }
            }
        }
    }
    None
}

pub(crate) fn detect_resume_command(agent: detect::Agent, args: &[String]) -> Option<Vec<String>> {
    if let Some(persisted) = agent_resume::persisted_session_from_launch_args(agent, args) {
        if let Some(plan) =
            agent_resume::plan(&persisted.source, &persisted.agent, &persisted.session_ref)
        {
            if agent_resume::validate_resume_argv(&plan.argv).is_ok() {
                return Some(plan.argv);
            }
        }
    }
    let (source, name) = official_source_and_name(agent)?;
    let session_value = flag_value(args, "--resume")
        .or_else(|| flag_value(args, "--session"))
        .or_else(|| flag_value(args, "--conversation"))
        .or_else(|| flag_value(args, "--thread"))?;
    let session_path = Path::new(&session_value)
        .is_absolute()
        .then(|| session_value.clone());
    let session_ref =
        agent_resume::session_ref_from_report(source, name, Some(session_value), session_path)?;
    let plan = agent_resume::plan(source, name, &session_ref)?;
    agent_resume::validate_resume_argv(&plan.argv).ok()?;
    Some(plan.argv)
}

fn foreground_resume(agent: detect::Agent, args: &[String]) -> Option<Vec<String>> {
    let plan = detect_resume_command(agent, args)?;
    // Only exact, unambiguous Herdr launch forms qualify. Forks and --last aren't identities.
    (plan.get(1..) == Some(args)).then_some(plan)
}

fn cursor(vt: &ghostty_vt::Terminal) -> Result<ghostty_vt::RenderCursor, ghostty_vt::Error> {
    let mut render = ghostty_vt::RenderState::new()?;
    render.update(vt)?;
    render.cursor()
}

fn cursor_column(vt: &ghostty_vt::Terminal) -> Result<u16, ghostty_vt::Error> {
    Ok(cursor(vt)?.viewport.map_or(0, |place| place.x))
}

fn draw(
    vt: &ghostty_vt::Terminal,
    tui_cursor: Option<&TuiCursor>,
) -> Result<Vec<u8>, ghostty_vt::Error> {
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
    if let Some(style) = tui_cursor {
        style.append(&mut out);
    }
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
    #[serde(default)]
    pub account: Option<String>,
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
    #[serde(default)]
    pub resume_command: Option<Vec<String>>,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub state: AgentState,
    #[serde(default)]
    pub custom_label: Option<String>,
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
    account: Option<String>,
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

fn pty_size(cols: u16, rows: u16, pixels: Option<protocol::TerminalPixels>) -> PtySize {
    let pixels = pixels.filter(|p| p.valid_for(cols, rows));
    PtySize {
        cols: cols.max(2),
        rows: rows.max(2),
        pixel_width: pixels.map_or(0, |p| p.width),
        pixel_height: pixels.map_or(0, |p| p.height),
    }
}

impl Terminal {
    fn info(&self, created: bool) -> TerminalInfo {
        let screen = lock(&self.screen);
        TerminalInfo {
            id: self.id.clone(),
            account: self.account.clone(),
            window: lock(&self.window).clone(),
            folder: self.folder.clone(),
            seq: screen.seq,
            created,
            running: !screen.closed,
            title: screen.title.clone(),
            resume_command: if self.id.starts_with("mode-terminal-") {
                screen.foreground_resume.clone()
            } else {
                screen.resume_command.clone()
            },
            agent: screen.effective_agent(),
            state: screen.effective_state(),
            custom_label: screen.custom_label(),
            cwd: screen.cwd.clone(),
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
    snapshot_dir: Option<PathBuf>,
    persist_writer: Option<PersistenceWriter>,
    notices: Option<Arc<Notices>>,
    events: tokio::sync::broadcast::Sender<TerminalApiEvent>,
}

impl Terminals {
    #[cfg(test)]
    pub(crate) fn new(clients: Arc<Clients>) -> Arc<Self> {
        let (events, _) = tokio::sync::broadcast::channel(512);
        Arc::new(Self {
            clients,
            open: Mutex::new(HashMap::new()),
            home: home_folder(),
            gate: Arc::new(Gate::new()),
            snapshot_dir: None,
            persist_writer: None,
            notices: None,
            events,
        })
    }

    #[allow(dead_code)]
    pub(crate) fn with_persistence(clients: Arc<Clients>, snapshot_dir: PathBuf) -> Arc<Self> {
        let (events, _) = tokio::sync::broadcast::channel(512);
        Arc::new(Self {
            clients,
            open: Mutex::new(HashMap::new()),
            home: home_folder(),
            gate: Arc::new(Gate::new()),
            snapshot_dir: Some(snapshot_dir),
            persist_writer: Some(PersistenceWriter::new()),
            notices: None,
            events,
        })
    }

    pub(crate) fn with_persistence_and_notices(
        clients: Arc<Clients>,
        snapshot_dir: PathBuf,
        notices: Arc<Notices>,
    ) -> Arc<Self> {
        let (events, _) = tokio::sync::broadcast::channel(512);
        Arc::new(Self {
            clients,
            open: Mutex::new(HashMap::new()),
            home: home_folder(),
            gate: Arc::new(Gate::new()),
            snapshot_dir: Some(snapshot_dir),
            persist_writer: Some(PersistenceWriter::new()),
            notices: Some(notices),
            events,
        })
    }

    pub(crate) fn subscribe_events(&self) -> tokio::sync::broadcast::Receiver<TerminalApiEvent> {
        self.events.subscribe()
    }

    fn build_snapshot(&self, terminal: &Terminal) -> PersistedTerminalSnapshot {
        use base64::Engine as _;
        let (cols, rows) = *lock(&terminal.size);
        let screen = lock(&terminal.screen);
        let mut text = screen.tail_lines(PERSIST_SCROLLBACK_LINES);
        if text.len() > PERSIST_MAX_BYTES {
            let mut start = text.len() - PERSIST_MAX_BYTES;
            while !text.is_char_boundary(start) {
                start += 1;
            }
            text = text[start..].to_owned();
        }
        let raw_ansi = screen.snapshot();
        let screen_ansi = if raw_ansi.is_empty() {
            None
        } else {
            let start = raw_ansi.len().saturating_sub(PERSIST_MAX_BYTES);
            Some(base64::engine::general_purpose::STANDARD.encode(&raw_ansi[start..]))
        };
        let saved_at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        PersistedTerminalSnapshot {
            id: terminal.id.clone(),
            folder: terminal.folder.clone(),
            cols,
            rows,
            title: screen.title.clone(),
            cwd: screen.cwd.clone(),
            scrollback_text: text,
            screen_ansi,
            custom_label: screen.custom_label(),
            agent: screen.effective_agent(),
            state: screen.effective_state(),
            resume_command: screen.resume_command.clone(),
            saved_at_ms,
        }
    }

    fn schedule_persist(&self, terminal: &Terminal) {
        if protocol::private_terminal_id(&terminal.id) {
            return;
        }
        let (Some(dir), Some(writer)) =
            (self.snapshot_dir.as_deref(), self.persist_writer.as_ref())
        else {
            return;
        };
        let snapshot = self.build_snapshot(terminal);
        writer.schedule(dir.join(snapshot_filename(&snapshot.id)), &snapshot);
    }

    fn persist_terminal(&self, terminal: &Terminal) {
        if protocol::private_terminal_id(&terminal.id) {
            return;
        }
        let Some(dir) = self.snapshot_dir.as_deref() else {
            return;
        };
        let snapshot = self.build_snapshot(terminal);
        let path = dir.join(snapshot_filename(&snapshot.id));
        if let Some(writer) = self.persist_writer.as_ref() {
            writer.save_now(path, &snapshot);
        } else {
            save_snapshot(dir, &snapshot);
        }
    }

    pub(crate) fn info_of(&self, id: &str) -> Result<TerminalInfo, HostError> {
        Ok(self.get(id)?.info(false))
    }

    pub(crate) fn set_label(
        &self,
        id: &str,
        label: Option<String>,
    ) -> Result<TerminalInfo, HostError> {
        let terminal = self.get(id)?;
        let (subscribers, seen) = {
            let mut screen = lock(&terminal.screen);
            match label.map(|l| l.trim().to_owned()).filter(|l| !l.is_empty()) {
                Some(l) => screen.herdr_state.set_manual_label(l),
                None => screen.herdr_state.clear_manual_label(),
            }
            let seen: Seen = (
                screen.effective_agent(),
                screen.effective_state(),
                screen.title.clone(),
                screen.cwd.clone(),
                screen.custom_label(),
                screen.resume_command.clone(),
            );
            screen.seen = Some(seen.clone());
            (screen.subscribers.iter().copied().collect::<Vec<_>>(), seen)
        };
        self.emit_state(&terminal.id, &subscribers, &seen);
        self.schedule_persist(&terminal);
        Ok(terminal.info(false))
    }

    pub(crate) fn report_status(
        &self,
        id: &str,
        state: AgentState,
        agent: Option<String>,
    ) -> Result<TerminalInfo, HostError> {
        let terminal = self.get(id)?;
        let program_status = match state {
            AgentState::Unknown => None,
            other => Some(detect::ProgramStatus {
                state: herdr_state_of(other),
                agent: agent.as_deref().and_then(detect::parse_agent_label),
            }),
        };
        self.apply_program_status(&terminal, program_status);
        Ok(terminal.info(false))
    }

    pub(crate) fn resume_agent(&self, id: &str) -> Result<Vec<String>, HostError> {
        if protocol::private_terminal_id(id) {
            return Err(HostError::Denied("Reconnect from Terminal mode.".into()));
        }
        let terminal = self.get(id)?;
        let argv = lock(&terminal.screen)
            .resume_command
            .clone()
            .ok_or_else(|| {
                HostError::NotFound("no resumable agent session recorded for this terminal".into())
            })?;
        agent_resume::validate_resume_argv(&argv).map_err(HostError::Denied)?;
        let line = shell_join(&argv);
        self.write(id, format!("{line}\n").into_bytes())?;
        Ok(argv)
    }

    fn emit_state(&self, id: &str, subscribers: &[u64], seen: &Seen) {
        for client in subscribers.iter().copied() {
            self.clients.send(
                client,
                HostEvent::TerminalState {
                    id: id.to_owned(),
                    agent: seen.0.clone(),
                    state: seen.1,
                    title: seen.2.clone(),
                    cwd: seen.3.clone(),
                    custom_label: seen.4.clone(),
                    resume_command: seen.5.clone(),
                },
            );
        }
        if protocol::private_terminal_id(id) {
            return;
        }
        let _ = self.events.send(TerminalApiEvent::State {
            id: id.to_owned(),
            agent: seen.0.clone(),
            state: seen.1,
            title: seen.2.clone(),
            custom_label: seen.4.clone(),
            cwd: seen.3.clone(),
            resume_command: seen.5.clone(),
        });
    }

    fn apply_program_status(&self, terminal: &Terminal, status: Option<detect::ProgramStatus>) {
        let now = Instant::now();
        let (subscribers, previous_state, seen_opt) = {
            let mut screen = lock(&terminal.screen);
            let previous_state = screen.effective_state();
            if screen
                .herdr_state
                .set_program_status_at(status, now)
                .is_none()
            {
                return;
            }
            let seen: Seen = (
                screen.effective_agent(),
                screen.effective_state(),
                screen.title.clone(),
                screen.cwd.clone(),
                screen.custom_label(),
                screen.resume_command.clone(),
            );
            if screen.seen.as_ref() == Some(&seen) {
                return;
            }
            screen.seen = Some(seen.clone());
            (
                screen.subscribers.iter().copied().collect::<Vec<_>>(),
                previous_state,
                Some(seen),
            )
        };
        if let Some(seen) = seen_opt {
            self.emit_state(&terminal.id, &subscribers, &seen);
            if let Some(notices) = self.notices.as_ref() {
                notices.terminal_agent_transition(
                    &terminal.id,
                    seen.0.as_deref(),
                    seen.2.as_deref(),
                    previous_state,
                    seen.1,
                    self.clients.apps() > 0,
                );
            }
            self.schedule_persist(terminal);
        }
    }

    pub(crate) fn read_text(&self, id: &str, tail_lines: usize) -> Result<String, HostError> {
        let terminal = self.get(id)?;
        let screen = lock(&terminal.screen);
        Ok(screen.tail_lines(tail_lines.clamp(1, SCROLLBACK_LINES)))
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
            // Only the owning desktop window has a scoped list of its TUI clients.
            .filter(|terminal| !protocol::private_terminal_id(&terminal.id))
            .map(|terminal| terminal.info(false))
            .collect()
    }

    pub(crate) fn list_paired(&self, owner: &str) -> Vec<TerminalInfo> {
        lock(&self.open)
            .values()
            .filter(|term| term.id.starts_with(PAIRED_PREFIX) && term.id.starts_with(owner))
            .map(|term| term.info(false))
            .filter(|info| info.running)
            .collect()
    }

    pub(crate) fn open_paired(
        self: &Arc<Self>,
        client: u64,
        request: OpenRequest,
        owner: Option<protocol::TuiOwner>,
    ) -> Result<TerminalInfo, HostError> {
        if !request.id.starts_with(PAIRED_PREFIX)
            || owner.is_some() != paired_tui(&request.id)
            || owner.as_ref().is_some_and(|owner| {
                owner.account.is_empty()
                    || owner.space.is_some()
                    || owner.window_id != "paired"
                    || !owner.profile.starts_with(PAIRED_PREFIX)
                    || !request.id.starts_with(&owner.profile)
            })
            || request.folder.as_os_str().is_empty()
            || request.window != "remote"
            || !request.lent.is_empty()
            || !request.engine_folders.is_empty()
            || !request.env.is_empty()
        {
            return Err(HostError::Denied("Invalid paired terminal request.".into()));
        }
        self.open_pty(client, request, owner, None, None)
    }

    pub(crate) fn open(
        self: &Arc<Self>,
        client: u64,
        request: OpenRequest,
    ) -> Result<TerminalInfo, HostError> {
        if protocol::private_terminal_id(&request.id) {
            return Err(HostError::Denied(
                "Open this client in Terminal mode.".into(),
            ));
        }
        self.open_pty(client, request, None, None, None)
    }

    #[cfg(test)]
    pub(crate) fn open_tui(
        self: &Arc<Self>,
        client: u64,
        request: OpenRequest,
        owner: protocol::TuiOwner,
    ) -> Result<TerminalInfo, HostError> {
        self.open_tui_with_pixels(client, request, owner, None)
    }

    pub(crate) fn open_tui_with_pixels(
        self: &Arc<Self>,
        client: u64,
        request: OpenRequest,
        owner: protocol::TuiOwner,
        pixels: Option<protocol::TerminalPixels>,
    ) -> Result<TerminalInfo, HostError> {
        let scratch = request.folder.as_os_str().is_empty();
        if !(protocol::valid_tui_id(&request.id)
            || (scratch && protocol::valid_scratch_shell_id(&request.id)))
            || (scratch && !request.engine_folders.is_empty())
            || request.window.is_empty()
            || owner.account.is_empty()
            || owner.profile.is_empty()
            || owner.window_id.is_empty()
            || !request.lent.is_empty()
        {
            return Err(HostError::Denied("Invalid local terminal scope.".into()));
        }
        let mut opened = self.open_pty(client, request, Some(owner), None, pixels)?;
        if scratch {
            opened.folder.clear();
            opened.cwd = None;
        }
        Ok(opened)
    }

    #[allow(
        clippy::disallowed_methods,
        reason = "only resolves the thread's folder to start the shell in it; the shell's own sandbox decides what it may write"
    )]
    fn open_pty(
        self: &Arc<Self>,
        client: u64,
        request: OpenRequest,
        tui: Option<protocol::TuiOwner>,
        agent_program: Option<(PathBuf, protocol::TerminalAgent)>,
        pixels: Option<protocol::TerminalPixels>,
    ) -> Result<TerminalInfo, HostError> {
        if request.id.is_empty() || request.id.len() > 128 {
            return Err(HostError::Denied("that isn't a terminal".into()));
        }
        let private = protocol::private_terminal_id(&request.id);
        if let Ok(existing) = self.get(&request.id) {
            if private {
                return Err(HostError::Denied("That terminal already exists.".into()));
            }
            let req_account = request.account.as_deref().filter(|a| !a.is_empty());
            if existing.account.is_some() && existing.account.as_deref() != req_account {
                return Err(HostError::Denied(
                    "That terminal belongs to another account.".into(),
                ));
            }
            *lock(&existing.window) = request.window;
            lock(&existing.screen).subscribers.insert(client);
            return Ok(existing.info(false));
        }
        if lock(&self.open).len() >= MOST_OPEN {
            return Err(HostError::Denied(
                "Close a terminal before opening another.".into(),
            ));
        }
        let scratch = request.folder.as_os_str().is_empty();
        let folder = if scratch {
            tui::scratch(
                tui.as_ref()
                    .ok_or_else(|| HostError::Denied("Choose a terminal scope.".into()))?,
            )?
        } else {
            std::fs::canonicalize(&request.folder)
                .ok()
                .filter(|folder| folder.is_dir())
                .ok_or_else(|| HostError::NotFound("That folder is gone.".into()))?
        };
        if private && !scratch && folder != request.folder {
            return Err(HostError::Denied("The linked folder changed.".into()));
        }
        let restored = self
            .snapshot_dir
            .as_deref()
            .filter(|_| !private)
            .and_then(|dir| load_snapshot(dir, &request.id));
        let start_cwd = restored
            .as_ref()
            .and_then(|snap| snap.cwd.as_deref())
            .and_then(|p| std::fs::canonicalize(p).ok())
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| folder.clone());
        let scope = if scratch {
            LaunchScope::Scratch
        } else if request.id.starts_with(PAIRED_PREFIX) {
            LaunchScope::Paired
        } else {
            LaunchScope::Desktop
        };
        // Terminal-only launchers never inherit write grants for the other
        // engines' state directories, even when installed alongside them.
        let catalog = agent_program.as_ref().is_some_and(|(_, engine)| engine.is_catalog());
        let mut writable = if scope == LaunchScope::Desktop && !catalog {
            writable_folders(&request, &self.home)
        } else {
            Vec::new()
        };
        let pair = native_pty_system()
            .openpty(pty_size(request.cols, request.rows, pixels))
            .map_err(|error| {
                HostError::Failed(format!("A terminal could not be opened: {error}"))
            })?;
        let mut env = terminal_env(&request.env, if scratch { &folder } else { &self.home });
        if agent_program.is_some() {
            env.push(("GIT_TERMINAL_PROMPT".into(), "0".into()));
        }
        if scope == LaunchScope::Paired {
            // The request supplies no environment. Keep the receiver's installed
            // commands discoverable, without searching relative to the project.
            if let Some(path) = std::env::var_os("PATH").as_deref().and_then(paired_path) {
                env.push(("PATH".into(), path));
            }
        }
        if scratch {
            env.retain(|(key, _)| key != "TMPDIR");
            env.push(("TMPDIR".into(), folder.to_string_lossy().into_owned()));
        }
        let program = tui
            .as_ref()
            .filter(|_| protocol::valid_tui_id(&request.id) || paired_tui(&request.id))
            .map(|owner| tui::prepare(owner, &folder, &mut env, &mut writable))
            .transpose()?;
        #[cfg(unix)]
        if program.is_some() && scope != LaunchScope::Paired {
            tui::desktop_keyboard(&request.id, &request.env, &mut env);
        }
        let mut args = &[][..];
        let program = program.or_else(|| {
            agent_program.map(|(path, engine)| {
                args = workspace_agent::flags(engine);
                // Orca's in-process strategy runs one local Claude PTY. This
                // process alone gets the feature switch and Claude state.
                if engine == protocol::TerminalAgent::ClaudeAgentTeams && scope == LaunchScope::Desktop {
                    env.push(("CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS".into(), "1".into()));
                    for dir in [".claude", ".local/share/claude", ".local/state/claude", ".cache/claude"] {
                        let state = self.home.join(dir);
                        if state.is_dir() && std::fs::canonicalize(&state).is_ok_and(|path| path == state) {
                            writable.push(state);
                        }
                    }
                }
                if engine == protocol::TerminalAgent::Gemini && scope == LaunchScope::Desktop {
                    // Only an explicit Gemini session gets its own existing state directory.
                    let state = self.home.join(".gemini");
                    if state.is_dir() && std::fs::canonicalize(&state).is_ok_and(|path| path == state) {
                        writable.push(state);
                    }
                }
                path
            })
        });
        if paired_tui(&request.id) {
            env.push(("HERDR_MANAGED_PAIRED".into(), "1".into()));
        }
        let running = start(
            &pair,
            &start_cwd,
            &writable,
            &self.home,
            &env,
            program.as_deref().map(|path| (path, args)),
            scope,
        )?;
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
        let mut herdr_state = HerdrTerminalState::new(TerminalId::alloc(), start_cwd.clone());
        if let Some(label) = restored.as_ref().and_then(|snap| snap.custom_label.clone()) {
            herdr_state.set_manual_label(label);
        }
        if let Some(title) = restored.as_ref().and_then(|snap| snap.title.clone()) {
            herdr_state.set_terminal_title(Some(title));
        }
        let mut initial_screen = Screen {
            vt,
            tui_cursor: TuiCursor::new(&request.id),
            ring: VecDeque::new(),
            ring_start: 0,
            seq: 0,
            subscribers: if private {
                // Herdr starts producing frames before its xterm is mounted. Subscribe
                // only after that viewer requests its first owner-checked snapshot.
                HashSet::new()
            } else {
                HashSet::from([client])
            },
            cwd: Some(start_cwd),
            osc: AgentOscStateTracker::default(),
            herdr_state,
            job_tracker: AgentJobTracker::default(),
            title: restored.as_ref().and_then(|snap| snap.title.clone()),
            seen: None,
            resume_command: restored
                .as_ref()
                .and_then(|snap| snap.resume_command.clone()),
            foreground_resume: None,
            closed: false,
            code: None,
        };
        if let Some(snap) = restored.as_ref() {
            use base64::Engine as _;
            let restored_ansi = snap
                .screen_ansi
                .as_deref()
                .and_then(|b64| base64::engine::general_purpose::STANDARD.decode(b64).ok())
                .filter(|bytes| !bytes.is_empty());
            if let Some(ansi) = restored_ansi {
                let _ = initial_screen.push(&ansi);
                if let Some(cmd) = &snap.resume_command {
                    let note = format!(
                        "\r\n\x1b[2m[Agent resume available: {}]\x1b[0m\r\n",
                        cmd.join(" ")
                    );
                    let _ = initial_screen.push(note.as_bytes());
                }
            } else {
                let banner = restore_banner(snap);
                if !banner.is_empty() {
                    let _ = initial_screen.push(&banner);
                }
            }
        }
        let (input, inputs) = mpsc::channel();
        let (detect, detects) = mpsc::channel();
        let terminal = Arc::new(Terminal {
            id: request.id.clone(),
            account: request.account.filter(|a| !a.is_empty()),
            folder: folder.clone(),
            window: Mutex::new(request.window),
            screen: Mutex::new(initial_screen),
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
        if !private {
            let _ = self.events.send(TerminalApiEvent::Opened {
                id: terminal.id.clone(),
                folder,
            });
        }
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
            if protocol::private_terminal_id(id) && screen.closed {
                return Err(HostError::NotFound("That terminal has closed.".into()));
            }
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
                            ansi: screen.attach_snapshot(id),
                        },
                    );
                }
            }
            if let Some((agent, state, title, cwd, custom_label, resume_command)) =
                screen.seen.clone()
            {
                self.clients.send_always(
                    client,
                    HostEvent::TerminalState {
                        id: id.to_owned(),
                        agent,
                        state,
                        title,
                        cwd,
                        custom_label,
                        resume_command,
                    },
                );
            } else if screen.custom_label().is_some() || screen.resume_command.is_some() {
                self.clients.send_always(
                    client,
                    HostEvent::TerminalState {
                        id: id.to_owned(),
                        agent: screen.effective_agent(),
                        state: screen.effective_state(),
                        title: screen.title.clone(),
                        cwd: screen.cwd.clone(),
                        custom_label: screen.custom_label(),
                        resume_command: screen.resume_command.clone(),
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

    pub(crate) fn has_terminal(&self, id: &str) -> bool {
        self.get(id).is_ok()
    }

    pub(crate) fn subscribed(&self, client: u64, id: &str) -> bool {
        self.get(id)
            .is_ok_and(|terminal| lock(&terminal.screen).subscribers.contains(&client))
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
        self.resize_with_pixels(id, cols, rows, None)
    }

    pub(crate) fn resize_with_pixels(
        &self,
        id: &str,
        cols: u16,
        rows: u16,
        pixels: Option<protocol::TerminalPixels>,
    ) -> Result<(), HostError> {
        let terminal = self.get(id)?;
        let size = pty_size(cols, rows, pixels);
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
            self.persist_terminal(&terminal);
            terminal.end();
            tracing::info!(event = "host.terminal.close", %id, "a terminal was closed");
        }
    }

    pub(crate) fn close_all(&self) {
        let all: Vec<Arc<Terminal>> = lock(&self.open).drain().map(|(_, t)| t).collect();
        for terminal in all {
            self.persist_terminal(&terminal);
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
                        let (seq, queries, reports) = {
                            let mut screen = lock(&terminal.screen);
                            let (seq, queries, reports) = screen.push(bytes);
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
                            (seq, queries, reports)
                        };
                        if !queries.is_empty() {
                            if let Some(input) = lock(&terminal.input).as_ref() {
                                for query in queries {
                                    let reply: Vec<u8> = if query.bel {
                                        b"\x1b]7501;v=1\x07".to_vec()
                                    } else {
                                        b"\x1b]7501;v=1\x1b\\".to_vec()
                                    };
                                    let _ = input.send(Input::Bytes(reply));
                                }
                            }
                        }
                        for report in reports {
                            terminals.apply_program_status(&terminal, report);
                        }
                        if terminals.events.receiver_count() > 0
                            && !protocol::private_terminal_id(&terminal.id)
                        {
                            let _ = terminals.events.send(TerminalApiEvent::Output {
                                id: terminal.id.clone(),
                                seq,
                                text: String::from_utf8_lossy(bytes).into_owned(),
                            });
                        }
                        terminals.schedule_persist(&terminal);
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
                    terminals.persist_terminal(&terminal);
                    for client in subscribers {
                        terminals.clients.send_always(
                            client,
                            HostEvent::TerminalClosed {
                                id: terminal.id.clone(),
                                code,
                            },
                        );
                    }
                    if !protocol::private_terminal_id(&terminal.id) {
                        let _ = terminals.events.send(TerminalApiEvent::Closed {
                            id: terminal.id.clone(),
                            code,
                        });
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
                    account: terminal.account.clone(),
                    folder: terminal.folder.clone(),
                    window: lock(&terminal.window).clone(),
                    cols,
                    rows,
                    pid: terminal.pid,
                    seq: screen.seq,
                    screen: base64::engine::general_purpose::STANDARD
                        .encode(screen.handoff_snapshot(&terminal.id)),
                    cwd: screen.cwd.clone(),
                    title: screen.title.clone(),
                    resume_command: screen.resume_command.clone(),
                    agent: screen.effective_agent(),
                    state: screen.effective_state(),
                    custom_label: screen.custom_label(),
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
        let drawn = base64::engine::general_purpose::STANDARD
            .decode(record.screen.as_bytes())
            .unwrap_or_default();
        let (vt, tui_cursor) = Screen::restore_handoff(&record.id, record.cols, record.rows, &drawn);
        let (input, inputs) = mpsc::channel();
        let (detect, detects) = mpsc::channel();
        let initial_cwd = record.cwd.clone().unwrap_or_else(|| record.folder.clone());
        let mut herdr_state = HerdrTerminalState::new(TerminalId::alloc(), initial_cwd);
        if let Some(label) = record.custom_label.clone() {
            herdr_state.set_manual_label(label);
        }
        if let Some(title) = record.title.clone() {
            herdr_state.set_terminal_title(Some(title));
        }
        if record.agent.is_some() || record.state != AgentState::Unknown {
            let parsed_agent = record.agent.as_deref().and_then(detect::parse_agent_label);
            herdr_state.set_detected_state_with_screen_signals_at(
                parsed_agent,
                herdr_state_of(record.state),
                record.state == AgentState::Blocked,
                record.state == AgentState::Idle,
                record.state == AgentState::Working,
                false,
                Instant::now(),
            );
        }
        let restored_seen: Option<Seen> = if record.agent.is_some()
            || record.state != AgentState::Unknown
            || record.custom_label.is_some()
            || record.resume_command.is_some()
        {
            Some((
                record.agent.clone(),
                record.state,
                record.title.clone(),
                record.cwd.clone(),
                record.custom_label.clone(),
                record.resume_command.clone(),
            ))
        } else {
            None
        };
        let terminal = Arc::new(Terminal {
            id: record.id.clone(),
            account: record.account.filter(|a| !a.is_empty()),
            folder: record.folder,
            window: Mutex::new(record.window),
            screen: Mutex::new(Screen {
                vt,
                tui_cursor,
                ring: VecDeque::new(),
                ring_start: record.seq.max(1),
                seq: record.seq,
                subscribers: HashSet::new(),
                cwd: record.cwd,
                osc: AgentOscStateTracker::default(),
                herdr_state,
                job_tracker: AgentJobTracker::default(),
                title: record.title,
                seen: restored_seen,
                resume_command: record.resume_command,
                foreground_resume: None,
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
        let now = Instant::now();
        let job = terminal.pid.and_then(detect::foreground_job);
        let matched = job.as_ref().and_then(detect::identify_agent_process_in_job);
        let identified_agent = matched.as_ref().map(|(agent, _, _)| *agent);
        let identified_pid = matched.as_ref().map(|(_, _, pid)| *pid);
        let foreground_group = job.as_ref().map(|j| j.process_group_id);
        let detected_resume = matched.as_ref().and_then(|(agent, _, pid)| {
            // A workspace launch is an explicit desktop action. Restore only live
            // PTYs, never a command inferred from a process or from its arguments.
            if protocol::valid_agent_terminal_id(&terminal.id) {
                return None;
            }
            let proc = job.as_ref()?.processes.iter().find(|p| p.pid == *pid)?;
            let argv = proc.argv.as_deref()?;
            let args = argv.get(1..).unwrap_or(&[]);
            Some((
                detect_resume_command(*agent, args),
                foreground_resume(*agent, args),
            ))
        });
        let (subscribers, previous_state, seen_opt) = {
            let mut screen = lock(&terminal.screen);
            let previous_state = screen.effective_state();
            let (resumable, foreground) = detected_resume.unwrap_or_default();
            screen.foreground_resume = foreground;
            if let Some(cmd) = resumable {
                screen.resume_command = Some(cmd);
            }
            let current_agent = screen.herdr_state.detected_agent;
            let mut job_status = AgentJobStatus::Unknown;
            let mut effective_agent = identified_agent;
            let mut process_exited = false;
            if let Some(shell_pid) = terminal.pid {
                if current_agent.is_some() && identified_agent.is_none() {
                    job_status = screen.job_tracker.status(
                        true,
                        shell_pid,
                        foreground_group,
                        crate::herdr::platform::live_pane_process_group,
                    );
                    match job_status {
                        AgentJobStatus::Background => {
                            // Keep the suspended/backgrounded agent's identity alive.
                            effective_agent = current_agent;
                        }
                        AgentJobStatus::ExitedInBackground | AgentJobStatus::Unknown => {
                            process_exited = true;
                        }
                        AgentJobStatus::ReplacedInFront => {}
                    }
                } else if current_agent.is_some()
                    && identified_agent == current_agent
                    && screen.job_tracker.in_background()
                    && screen.job_tracker.replaced_in_front(
                        identified_pid,
                        crate::herdr::platform::process_start_token,
                    )
                {
                    job_status = AgentJobStatus::ReplacedInFront;
                    screen
                        .herdr_state
                        .set_detected_state_with_screen_signals_at(
                            current_agent,
                            detect::AgentState::Unknown,
                            false,
                            false,
                            false,
                            true,
                            now,
                        );
                    screen.osc.clear_retained();
                } else if current_agent.is_some()
                    && identified_agent.is_some()
                    && identified_agent != current_agent
                {
                    screen.osc.clear_retained();
                }
            }
            let text = screen.tail_text();
            let found = detect::detect_agent_with_osc(
                effective_agent,
                &text,
                screen.osc.latest_title(),
                screen.osc.latest_progress(),
            );
            let mutation = screen
                .herdr_state
                .set_detected_state_with_screen_signals_at(
                    effective_agent,
                    found.state,
                    found.state == detect::AgentState::Blocked,
                    found.state == detect::AgentState::Idle,
                    found.state == detect::AgentState::Working,
                    process_exited,
                    now,
                );
            if mutation.agent_released {
                screen.osc.clear_retained();
            }
            let updated_current_agent = screen.herdr_state.detected_agent;
            screen.job_tracker.observe(
                job_status,
                updated_current_agent,
                identified_agent,
                identified_pid,
                crate::herdr::platform::process_start_token,
            );
            let seen: Seen = (
                screen.effective_agent(),
                screen.effective_state(),
                screen.title.clone(),
                screen.cwd.clone(),
                screen.custom_label(),
                screen.resume_command.clone(),
            );
            if screen.seen.as_ref() == Some(&seen) {
                (Vec::new(), previous_state, None)
            } else {
                screen.seen = Some(seen.clone());
                (
                    screen.subscribers.iter().copied().collect::<Vec<_>>(),
                    previous_state,
                    Some(seen),
                )
            }
        };
        if let Some(seen) = seen_opt {
            self.emit_state(&terminal.id, &subscribers, &seen);
            if let Some(notices) = self.notices.as_ref() {
                notices.terminal_agent_transition(
                    &terminal.id,
                    seen.0.as_deref(),
                    seen.2.as_deref(),
                    previous_state,
                    seen.1,
                    self.clients.apps() > 0,
                );
            }
            self.schedule_persist(terminal);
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

fn herdr_state_of(state: AgentState) -> detect::AgentState {
    match state {
        AgentState::Idle => detect::AgentState::Idle,
        AgentState::Working => detect::AgentState::Working,
        AgentState::Blocked => detect::AgentState::Blocked,
        AgentState::Unknown => detect::AgentState::Unknown,
    }
}

fn shell_join(argv: &[String]) -> String {
    argv.iter()
        .map(|arg| {
            if !arg.is_empty()
                && arg.bytes().all(|b| {
                    b.is_ascii_alphanumeric()
                        || matches!(b, b'-' | b'_' | b'.' | b'/' | b':' | b'=')
                })
            {
                arg.clone()
            } else {
                format!("'{}'", arg.replace('\'', "'\\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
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
        .or_else(|| std::env::var_os("USERPROFILE"))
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

#[derive(PartialEq, Eq)]
enum LaunchScope {
    Desktop,
    Paired,
    Scratch,
}

fn paired_path(value: &std::ffi::OsStr) -> Option<String> {
    std::env::join_paths(std::env::split_paths(value).filter(|p| p.is_absolute()))
        .ok()
        .filter(|path| !path.is_empty())?
        .into_string()
        .ok()
}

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
    program: Option<(&Path, &[&str])>,
    scope: LaunchScope,
) -> Result<Running, HostError> {
    let tui = program.map(|(path, _)| path);
    let master = pair
        .master
        .as_raw_fd()
        .ok_or_else(|| HostError::Failed("A terminal could not be opened.".into()))?;
    let shell = shell_of(env);
    let terminal = ::files::sandbox::seatbelt::PersonTerminal {
        shell: tui.unwrap_or(&shell),
        workspace: folder,
        writable,
        home,
        env,
        master,
    };
    let mut command = if scope == LaunchScope::Scratch {
        ::files::sandbox::seatbelt::scratch_terminal_command(&terminal, tui.is_none())
    } else if tui.is_some() {
        ::files::sandbox::seatbelt::person_tui_command(&terminal)
    } else {
        ::files::sandbox::seatbelt::person_terminal_command(&terminal)
    }
    .map_err(HostError::Failed)?;
    if let Some((_, args)) = program {
        command.args(args);
    }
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
    program: Option<(&Path, &[&str])>,
    scope: LaunchScope,
) -> Result<Running, HostError> {
    let tui = program.map(|(path, _)| path);
    let mut command = portable_pty::CommandBuilder::new(
        tui.map(Path::to_path_buf).unwrap_or_else(|| shell_of(env)),
    );
    if tui.is_some() || scope != LaunchScope::Desktop {
        command.env_clear();
        #[cfg(windows)]
        for name in [
            "SystemRoot",
            "COMSPEC",
            "PATHEXT",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "TEMP",
            "TMP",
        ] {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
    }
    #[cfg(not(windows))]
    if tui.is_none() {
        command.arg("-l");
        command.arg("-i");
    }
    if let Some((_, args)) = program {
        for arg in args { command.arg(*arg); }
    }
    command.cwd(folder);
    for (name, value) in env {
        command.env(name, value);
    }
    #[cfg(windows)]
    if scope == LaunchScope::Scratch {
        // Apply private paths last, after Herdr's normal Windows environment.
        for name in [
            "HOME",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "TEMP",
            "TMP",
        ] {
            command.env(name, folder);
        }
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
    fn unmeasured_or_invalid_grids_keep_cell_only_pty_sizes() {
        for pixels in [
            None,
            Some(protocol::TerminalPixels {
                width: 640,
                height: 0,
            }),
        ] {
            let size = pty_size(80, 24, pixels);
            assert_eq!((size.cols, size.rows), (80, 24));
            assert_eq!((size.pixel_width, size.pixel_height), (0, 0));
        }
    }

    #[cfg(unix)]
    #[test]
    fn herdr_pixels_reach_the_kernel_on_open_and_resize() {
        let measured =
            |width, height| pty_size(80, 24, Some(protocol::TerminalPixels { width, height }));
        // Allocate only a disposable PTY. No command, host session or shell.
        let pty = native_pty_system().openpty(measured(640, 384)).unwrap();
        let size = pty.master.get_size().unwrap();
        assert_eq!((size.cols, size.rows), (80, 24));
        assert_eq!((size.pixel_width, size.pixel_height), (640, 384));
        pty.master.resize(measured(720, 432)).unwrap();
        let size = pty.master.get_size().unwrap();
        assert_eq!((size.cols, size.rows), (80, 24));
        assert_eq!((size.pixel_width, size.pixel_height), (720, 432));
    }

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
            tui_cursor: None,
            ring: VecDeque::new(),
            ring_start: 0,
            seq: 0,
            subscribers: HashSet::new(),
            cwd: None,
            osc: AgentOscStateTracker::default(),
            herdr_state: HerdrTerminalState::new(TerminalId::alloc(), PathBuf::from("/")),
            job_tracker: AgentJobTracker::default(),
            title: None,
            seen: None,
            resume_command: None,
            foreground_resume: None,
            closed: false,
            code: None,
        };
        assert_eq!(screen.push(b"hello").0, 0);
        assert_eq!(screen.snapshot(), b"hello");
        let big = vec![b'x'; RING_BYTES];
        assert_eq!(screen.push(&big).0, 5);
        assert_eq!(screen.seq, (RING_BYTES + 5) as u64);
        assert_eq!(screen.ring_start, 5);
        assert_eq!(screen.ring.len(), RING_BYTES);
    }

    fn screen_with(vt: ghostty_vt::Terminal) -> Screen {
        Screen {
            vt: Some(vt),
            tui_cursor: None,
            ring: VecDeque::new(),
            ring_start: 1,
            seq: 1,
            subscribers: HashSet::new(),
            cwd: None,
            osc: AgentOscStateTracker::default(),
            herdr_state: HerdrTerminalState::new(TerminalId::alloc(), PathBuf::from("/")),
            job_tracker: AgentJobTracker::default(),
            title: None,
            seen: None,
            resume_command: None,
            foreground_resume: None,
            closed: false,
            code: None,
        }
    }

    #[test]
    #[cfg(unix)]
    fn herdr_handoff_preserves_keyboard_and_cursor_after_ring_rollover() {
        for id in [
            "tui-aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
            "tui-paired-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-herdr-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        ] {
            let vt = ghostty_vt::Terminal::new(40, 10, SCROLLBACK_LINES).unwrap();
            let mut screen = screen_with(vt);
            screen.tui_cursor = TuiCursor::new(id);
            screen.ring_start = 0;
            screen.seq = 0;
            let setup = b"\x1b[?1049h\x1b[>7u\x1b[?u\x1b[4 q\x1b[<1u\x1b[>31u";
            screen.push(setup);
            assert_eq!(screen.handoff_snapshot(id), setup.as_slice());
            // Fill the ring with ignored NULs, leaving every mode unchanged.
            screen.push(&vec![0; RING_BYTES]);
            assert!(screen.ring_start > 0);
            let frame = screen.handoff_snapshot(id);
            let text = String::from_utf8_lossy(&frame);
            assert!(text.contains("\x1b[4 q") && text.contains("\x1b[>31u"));
            assert!(!text.contains("\x1b[>7u") && !text.contains("\x1b[?u"));
            assert!(!text.contains("\x1b[?996n"));
            let (vt, tui_cursor) = Screen::restore_handoff(id, 40, 10, &frame);
            let mut next = screen_with(vt.unwrap());
            next.tui_cursor = tui_cursor;
            assert_eq!(next.attach_snapshot(id), screen.attach_snapshot(id));
            next.push(b"\x1b[<1u\x1b[>7u\x1b[0 q");
            let replay = String::from_utf8(next.attach_snapshot(id)).unwrap();
            assert!(replay.contains("\x1b[>7u"));
            assert!(!replay.contains("\x1b[>31u") && !replay.contains("\x1b[4 q"));
        }
    }

    #[test]
    fn herdr_cursor_snapshot_restores_explicit_shape_before_visibility() {
        for id in [
            "tui-aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
            "tui-paired-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-herdr-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        ] {
            let vt = ghostty_vt::Terminal::new(40, 10, SCROLLBACK_LINES).unwrap();
            let mut screen = screen_with(vt);
            screen.tui_cursor = TuiCursor::new(id);
            screen.push(b"\x1b[?1049h\x1b[2;3H\x1b[4");
            assert!(!String::from_utf8_lossy(&screen.attach_snapshot(id)).contains(" q"));
            screen.push(b" q\x1b[?25l");
            let frame = String::from_utf8(screen.attach_snapshot(id)).unwrap();
            assert!(frame.contains("\x1b[2;3H\x1b[4 q"), "{frame:?}");
            assert!(frame.find("\x1b[4 q").unwrap() < frame.find("\x1b[?25l").unwrap());
            screen.push(b"\x1b[0 q\x1b[?25h");
            assert!(!String::from_utf8_lossy(&screen.attach_snapshot(id)).contains(" q"));
        }
    }

    #[test]
    fn local_herdr_snapshot_restores_only_active_keyboard_flags_without_querying() {
        let local = "tui-aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
        let mut vt = ghostty_vt::Terminal::new(40, 10, SCROLLBACK_LINES).unwrap();
        vt.write(b"\x1b[?1049h\x1b[>7u\x1b[?u\x1b[<1u\x1b[>31u");
        let mut screen = screen_with(vt);
        let replay = |s: &Screen, id: &str| String::from_utf8(s.attach_snapshot(id)).unwrap();
        let frame = replay(&screen, local);
        assert!(frame.contains("\x1b[>31u"), "{frame:?}");
        assert!(!frame.contains("\x1b[>7u") && !frame.contains("\x1b[?u"));
        assert!(!replay(&screen, "mode-terminal-abc").contains("\x1b[>31u"));
        screen.vt.as_mut().unwrap().write(b"\x1b[<1u");
        assert!(!replay(&screen, local).contains("\x1b[>31u"));
    }

    #[test]
    fn paired_herdr_snapshot_restores_negotiated_keys_without_shell_or_query_replay() {
        let owner = "a".repeat(32);
        let client = "b".repeat(32);
        let paired = format!("{PAIRED_PREFIX}{owner}-herdr-{client}");
        let shell = format!("{PAIRED_PREFIX}{owner}-{client}");
        let mut vt = ghostty_vt::Terminal::new(40, 10, SCROLLBACK_LINES).unwrap();
        vt.write(b"\x1b[?1049h\x1b[>7u\x1b[?u");
        let mut screen = screen_with(vt);
        let replay = |s: &Screen, id: &str| String::from_utf8(s.attach_snapshot(id)).unwrap();
        let frame = replay(&screen, &paired);
        assert!(frame.contains("\x1b[>7u"), "{frame:?}");
        assert!(!frame.contains("\x1b[?u"));
        for id in [
            &shell[..],
            "tui-paired-owner-herdr-client",
            &format!("{paired}0"),
        ] {
            assert!(!replay(&screen, id).contains("\x1b[>7u"));
        }
        screen.vt.as_mut().unwrap().write(b"\x1b[<1u\x1b[>31u");
        let frame = replay(&screen, &paired);
        assert!(frame.contains("\x1b[>31u") && !frame.contains("\x1b[>7u"));
        screen.vt.as_mut().unwrap().write(b"\x1b[<1u\x1b[>11u");
        assert!(!replay(&screen, &paired).contains("\x1b[>11u"));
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
            account: None,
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
    fn paired_terminal_path_uses_only_absolute_directories_on_the_receiver() {
        let absolute = std::env::temp_dir().join("bin");
        let given =
            std::env::join_paths([Path::new(""), Path::new("."), &absolute, Path::new("bin")])
                .unwrap();
        assert_eq!(paired_path(&given).as_deref(), absolute.to_str());
        assert_eq!(paired_path(std::ffi::OsStr::new(".")), None);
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

    #[test]
    fn a_replay_command_is_not_proof_of_a_live_session_unless_its_launch_matches() {
        let resume = ["--resume".into(), "abc".into()];
        assert_eq!(
            foreground_resume(detect::Agent::Claude, &resume),
            Some(vec!["claude".into(), "--resume".into(), "abc".into()])
        );
        let fork = ["--resume".into(), "abc".into(), "--fork-session".into()];
        assert!(detect_resume_command(detect::Agent::Claude, &fork).is_some());
        assert!(foreground_resume(detect::Agent::Claude, &fork).is_none());
        assert!(
            foreground_resume(detect::Agent::Codex, &["resume".into(), "--last".into()]).is_none()
        );
        assert!(foreground_resume(detect::Agent::Codex, &[]).is_none());
    }

    #[test]
    fn agent_resume_command_is_detected_from_launch_args() {
        assert_eq!(
            detect_resume_command(
                detect::Agent::Codex,
                &["resume".into(), "codex-sess-42".into()]
            ),
            Some(vec![
                "codex".into(),
                "resume".into(),
                "codex-sess-42".into()
            ])
        );
        assert_eq!(
            detect_resume_command(
                detect::Agent::Claude,
                &["--resume".into(), "claude-sess-7".into()]
            ),
            Some(vec![
                "claude".into(),
                "--resume".into(),
                "claude-sess-7".into()
            ])
        );
        assert_eq!(
            detect_resume_command(detect::Agent::OpenCode, &["--session=oc-99".into()]),
            Some(vec!["opencode".into(), "--session".into(), "oc-99".into()])
        );
        assert_eq!(
            detect_resume_command(detect::Agent::Codex, &["resume".into(), "--last".into()]),
            None
        );
    }

    #[test]
    fn terminal_snapshots_persist_scrollback_and_resume_command_to_disk() {
        let dir = tempfile::tempdir().unwrap();
        let mut vt = ghostty_vt::Terminal::new(40, 10, SCROLLBACK_LINES).unwrap();
        vt.write(b"hello from previous session\r\nsecond line\r\n");
        let screen = screen_with(vt);
        let snapshot = PersistedTerminalSnapshot {
            id: "term/with:chars".into(),
            folder: dir.path().to_path_buf(),
            cols: 40,
            rows: 10,
            title: Some("Claude".into()),
            cwd: Some(dir.path().to_path_buf()),
            scrollback_text: screen.tail_lines(PERSIST_SCROLLBACK_LINES),
            screen_ansi: None,
            custom_label: Some("Deploy".into()),
            agent: Some("claude".into()),
            state: AgentState::Working,
            resume_command: Some(vec!["claude".into(), "--resume".into(), "abc".into()]),
            saved_at_ms: 12345,
        };
        save_snapshot(dir.path(), &snapshot);
        let loaded = load_snapshot(dir.path(), "term/with:chars").unwrap();
        assert_eq!(loaded, snapshot);
        let banner = String::from_utf8(restore_banner(&loaded)).unwrap();
        assert!(banner.contains("Restored scrollback"));
        assert!(banner.contains("hello from previous session"));
        assert!(banner.contains("claude --resume abc"));
    }

    #[test]
    fn osc_7501_queries_and_status_reports_arbitrate_herdr_state() {
        let mut screen = screen_with(ghostty_vt::Terminal::new(40, 10, SCROLLBACK_LINES).unwrap());
        let (_, queries, reports) =
            screen.push(b"\x1b]7501;?\x07\x1b]7501;state=working:app=claude\x1b\\");
        assert_eq!(queries.len(), 1);
        assert!(queries[0].bel);
        assert_eq!(reports.len(), 1);
        let status = reports[0].expect("expected program status");
        assert_eq!(status.state, detect::AgentState::Working);
        assert_eq!(status.agent, Some(detect::Agent::Claude));

        screen
            .herdr_state
            .set_program_status_at(Some(status), Instant::now());
        assert_eq!(screen.effective_agent().as_deref(), Some("claude"));
        assert_eq!(screen.effective_state(), AgentState::Working);

        // OSC 7501 clear releases program status authority.
        let (_, _, clear_reports) = screen.push(b"\x1b]7501;state=clear\x07");
        assert_eq!(clear_reports, vec![None]);
        screen
            .herdr_state
            .set_program_status_at(None, Instant::now());
        assert_eq!(screen.effective_state(), AgentState::Unknown);
    }
}
