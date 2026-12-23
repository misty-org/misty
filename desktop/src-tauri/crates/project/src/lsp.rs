//! Shared language server (LSP) lifecycle manager for Misty desktop and `misty-agents`.
//!
//! Runs one server process per `(canonical_project_root, LspLanguage)` with:
//! - Discovery of project binaries and of those a login shell would find (`lsp_programs`)
//! - One setup shared by every page that uses the server, kept over restarts (`lsp_session`)
//! - Explicit opt-in installation using fixed command/argument arrays (never a shell)
//! - Crash recovery with bounded restarts (never blocks editing)
//! - Idle shutdown after 10 minutes, and a quiet start again when a page next needs it

use std::collections::HashMap;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::lsp_framing::{read_lsp_frame, write_lsp_frame};
use crate::lsp_programs::{
    find_formatter, find_server, format_text, install_plan_for, quiet, search_path, Program,
};
use crate::lsp_session::{FormatJob, Out, Session};
use crate::lsp_watch::watch_sources;

const IDLE_SHUTDOWN_SECS: u64 = 10 * 60;
const IDLE_SWEEP_INTERVAL_SECS: u64 = 30;
const MAX_RESTARTS_IN_WINDOW: u32 = 3;
const RESTART_WINDOW_SECS: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LspLanguage {
    Typescript,
    Python,
    Rust,
    Go,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LspState {
    Running,
    Starting,
    Restarting,
    Stopped,
    Crashed,
    Missing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspServerStatus {
    pub language: LspLanguage,
    pub state: LspState,
    pub binary: Option<String>,
    pub install_hint: Option<String>,
    pub can_install: bool,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspInstallResult {
    pub language: LspLanguage,
    pub installed: bool,
    pub binary: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LspEvent {
    Message {
        root: String,
        language: LspLanguage,
        payload: String,
    },
    Status {
        root: String,
        language: LspLanguage,
        state: LspState,
        detail: Option<String>,
    },
}

pub type LspEventSink = Arc<dyn Fn(LspEvent) + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct LspKey {
    root: PathBuf,
    language: LspLanguage,
}

/// The running process of a server.
struct Process {
    input: mpsc::Sender<String>,
    pid: u32,
}

/// One project's server for one language. It outlives its process, so a server that was stopped or
/// crashed can be set up again with the files pages still have open.
struct Server {
    root: PathBuf,
    language: LspLanguage,
    session: Mutex<Session>,
    process: Mutex<Option<Process>>,
    formatter: Mutex<Option<Program>>,
    state: Mutex<LspState>,
    detail: Mutex<Option<String>>,
    binary: Mutex<Option<String>>,
    last_activity: AtomicU64,
    /// Counts starts and stops, so an earlier supervisor knows it is over.
    generation: AtomicU64,
    /// Somebody stopped it on purpose. It stays stopped until it is started again.
    halted: AtomicBool,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn is_active(state: LspState) -> bool {
    matches!(
        state,
        LspState::Running | LspState::Starting | LspState::Restarting
    )
}

fn kill_pid(pid: u32) {
    #[cfg(unix)]
    unsafe {
        libc::kill(pid as libc::pid_t, libc::SIGTERM);
    }
    #[cfg(windows)]
    {
        // A `.cmd` server runs inside a shell, so end what it started too.
        let _ = quiet(Path::new("taskkill"))
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

struct Inner {
    servers: Mutex<HashMap<LspKey, Arc<Server>>>,
    sink: LspEventSink,
    find: fn(&Path, LspLanguage) -> Option<Program>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        for server in lock(&self.servers).values() {
            server.generation.fetch_add(1, Ordering::SeqCst);
            if let Some(process) = lock(&server.process).take() {
                kill_pid(process.pid);
            }
        }
    }
}

/// Manages language server processes across local or remote workspaces.
pub struct LspManager {
    inner: Arc<Inner>,
}

impl LspManager {
    pub fn new(sink: LspEventSink) -> Arc<Self> {
        Self::with_finder(sink, find_server)
    }

    fn with_finder(
        sink: LspEventSink,
        find: fn(&Path, LspLanguage) -> Option<Program>,
    ) -> Arc<Self> {
        let inner = Arc::new(Inner {
            servers: Mutex::new(HashMap::new()),
            sink,
            find,
        });
        spawn_idle_sweeper(Arc::downgrade(&inner));
        Arc::new(Self { inner })
    }

    /// Probes binary availability and running status without starting a process.
    pub fn status(&self, root: &Path, language: LspLanguage) -> LspServerStatus {
        self.inner.status(root, language)
    }

    /// Starts (or returns the already running) language server for `(root, language)`.
    pub fn start(
        self: &Arc<Self>,
        root: &Path,
        language: LspLanguage,
    ) -> Result<LspServerStatus, String> {
        self.inner.start(root, language)?;
        Ok(self.status(root, language))
    }

    /// Takes one JSON-RPC message from a page. Starts a server that was only resting.
    pub fn send(&self, root: &Path, language: LspLanguage, payload: String) -> Result<(), String> {
        const NOT_RUNNING: &str = "Language server is not running.";
        let server = self.inner.server(root, language).ok_or(NOT_RUNNING)?;
        let state = *lock(&server.state);
        if server.halted.load(Ordering::SeqCst) || !(is_active(state) || state == LspState::Stopped)
        {
            return Err(NOT_RUNNING.into());
        }
        server.last_activity.store(now_secs(), Ordering::Relaxed);
        self.inner
            .take_in(&server, |session| session.from_client(&payload));
        if state == LspState::Stopped && lock(&server.session).has_open_files() {
            self.inner.start(root, language)?;
        }
        Ok(())
    }

    /// Stops a running language server cleanly.
    pub fn stop(&self, root: &Path, language: LspLanguage) {
        if let Some(server) = self.inner.server(root, language) {
            server.halted.store(true, Ordering::SeqCst);
            self.inner.halt(&server);
        }
    }

    /// Stops every active language server managed by this instance.
    pub fn stop_all(&self) {
        let servers: Vec<Arc<Server>> = lock(&self.inner.servers).values().cloned().collect();
        for server in servers {
            self.stop(&server.root, server.language);
        }
    }

    /// Explicitly installs a language server binary using its fixed package-manager command.
    /// Must only be invoked after explicit user confirmation.
    pub fn install(&self, root: &Path, language: LspLanguage) -> Result<LspInstallResult, String> {
        let (plan, hint) = install_plan_for(language);
        let failed = |message: String| LspInstallResult {
            language,
            installed: false,
            binary: None,
            message,
        };
        let Some(plan) = plan else {
            return Ok(failed(format!(
                "Required installer not found. Install manually with: {hint}"
            )));
        };
        let output = quiet(&plan.program)
            .args(&plan.args)
            .env("PATH", search_path())
            .stdin(Stdio::null())
            .output()
            .map_err(|err| format!("Failed running `{}`: {err}", plan.display))?;
        if !output.status.success() {
            let message = [&output.stderr, &output.stdout]
                .map(|bytes| String::from_utf8_lossy(bytes).trim().to_string())
                .into_iter()
                .find(|text| !text.is_empty());
            return Ok(failed(message.unwrap_or_else(|| {
                format!(
                    "Command `{}` exited with status {}.",
                    plan.display, output.status
                )
            })));
        }
        Ok(match (self.inner.find)(root, language) {
            Some(found) => LspInstallResult {
                language,
                installed: true,
                binary: Some(found.program.to_string_lossy().into_owned()),
                message: format!("Installed using `{}`.", plan.display),
            },
            None => failed(format!(
                "`{}` finished, but Misty can't find the language server.",
                plan.display
            )),
        })
    }
}

fn spawn_idle_sweeper(inner: Weak<Inner>) {
    std::thread::Builder::new()
        .name("misty-lsp-sweeper".into())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_secs(IDLE_SWEEP_INTERVAL_SECS));
            let Some(inner) = inner.upgrade() else { return };
            let now = now_secs();
            let idle: Vec<Arc<Server>> = lock(&inner.servers)
                .values()
                .filter(|server| {
                    let last = server.last_activity.load(Ordering::Relaxed);
                    is_active(*lock(&server.state))
                        && now.saturating_sub(last) >= IDLE_SHUTDOWN_SECS
                })
                .cloned()
                .collect();
            for server in idle {
                inner.halt(&server);
            }
        })
        .ok();
}

impl Inner {
    fn server(&self, root: &Path, language: LspLanguage) -> Option<Arc<Server>> {
        let key = LspKey {
            root: root.to_path_buf(),
            language,
        };
        lock(&self.servers).get(&key).cloned()
    }

    fn status(&self, root: &Path, language: LspLanguage) -> LspServerStatus {
        let (plan, hint) = install_plan_for(language);
        let status = |state, binary, detail| LspServerStatus {
            language,
            state,
            binary,
            install_hint: Some(hint),
            can_install: plan.is_some(),
            detail,
        };
        if let Some(server) = self.server(root, language) {
            let state = *lock(&server.state);
            if is_active(state) || state == LspState::Crashed {
                let binary = lock(&server.binary).clone();
                let detail = lock(&server.detail).clone();
                return status(state, binary, detail);
            }
        }
        match (self.find)(root, language) {
            Some(found) => status(
                LspState::Stopped,
                Some(found.program.to_string_lossy().into_owned()),
                None,
            ),
            None => status(
                LspState::Missing,
                None,
                Some("Language server binary not found on this computer.".into()),
            ),
        }
    }

    fn start(self: &Arc<Self>, root: &Path, language: LspLanguage) -> Result<(), String> {
        let key = LspKey {
            root: root.to_path_buf(),
            language,
        };
        if self
            .server(root, language)
            .is_some_and(|server| is_active(*lock(&server.state)))
        {
            return Ok(());
        }
        let Some(program) = (self.find)(root, language) else {
            (self.sink)(LspEvent::Status {
                root: root.to_string_lossy().into_owned(),
                language,
                state: LspState::Missing,
                detail: Some("Language server binary not found.".into()),
            });
            return Ok(());
        };
        let server = lock(&self.servers)
            .entry(key)
            .or_insert_with(|| {
                Arc::new(Server {
                    root: root.to_path_buf(),
                    language,
                    session: Mutex::new(Session::new(root)),
                    process: Mutex::new(None),
                    formatter: Mutex::new(None),
                    state: Mutex::new(LspState::Stopped),
                    detail: Mutex::new(None),
                    binary: Mutex::new(None),
                    last_activity: AtomicU64::new(0),
                    generation: AtomicU64::new(0),
                    halted: AtomicBool::new(false),
                })
            })
            .clone();
        {
            // Two pages may start the same server at once.
            let mut state = lock(&server.state);
            if is_active(*state) {
                return Ok(());
            }
            *state = LspState::Starting;
        }
        server.halted.store(false, Ordering::SeqCst);
        server.last_activity.store(now_secs(), Ordering::Relaxed);
        *lock(&server.binary) = Some(program.program.to_string_lossy().into_owned());
        let formatter = find_formatter(root, language);
        lock(&server.session).formats_files = formatter.is_some();
        *lock(&server.formatter) = formatter;

        let generation = server.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let inner = Arc::clone(self);
        std::thread::Builder::new()
            .name(format!("misty-lsp-{language:?}"))
            .spawn(move || inner.supervise(&server, &program, generation))
            .map_err(|err| format!("Failed spawning LSP supervisor thread: {err}"))?;
        Ok(())
    }

    /// Ends the process and leaves what pages had open in place.
    fn halt(&self, server: &Server) {
        server.generation.fetch_add(1, Ordering::SeqCst);
        if let Some(process) = lock(&server.process).take() {
            kill_pid(process.pid);
        }
        let ended = lock(&server.session).ended();
        self.tell_pages(server, ended.clients);
        self.set_state(server, LspState::Stopped, None);
    }

    /// Changes the session and does what follows from it. Messages reach the server in the order
    /// the session made them.
    fn take_in(self: &Arc<Self>, server: &Arc<Server>, change: impl FnOnce(&mut Session) -> Out) {
        let out = {
            let mut session = lock(&server.session);
            let mut out = change(&mut session);
            if let Some(process) = lock(&server.process).as_ref() {
                for message in out.server.drain(..) {
                    let _ = process.input.send(message);
                }
            }
            out
        };
        self.tell_pages(server, out.clients);
        for job in out.format {
            self.format(server, job);
        }
    }

    fn tell_pages(&self, server: &Server, messages: Vec<String>) {
        for payload in messages {
            (self.sink)(LspEvent::Message {
                root: server.root.to_string_lossy().into_owned(),
                language: server.language,
                payload,
            });
        }
    }

    fn format(self: &Arc<Self>, server: &Arc<Server>, job: FormatJob) {
        let (inner, server) = (Arc::clone(self), Arc::clone(server));
        std::thread::spawn(move || {
            let formatter = lock(&server.formatter).clone();
            // The name only tells the formatter which of its settings apply.
            let name = job.uri.rsplit('/').next().unwrap_or("file.py").to_owned();
            let relative = job
                .uri
                .strip_prefix(&crate::lsp_session::path_to_uri(&server.root))
                .map(|rest| rest.trim_start_matches('/'))
                .filter(|rest| !rest.contains('%'))
                .unwrap_or(&name)
                .to_owned();
            let result = formatter
                .ok_or_else(|| "No formatter was found.".to_string())
                .and_then(|program| format_text(&program, &server.root, &relative, &job.text));
            inner.take_in(&server, |session| session.formatted(&job, result));
        });
    }

    fn set_state(&self, server: &Server, state: LspState, detail: Option<String>) {
        *lock(&server.state) = state;
        *lock(&server.detail) = detail.clone();
        (self.sink)(LspEvent::Status {
            root: server.root.to_string_lossy().into_owned(),
            language: server.language,
            state,
            detail,
        });
    }

    fn supervise(self: Arc<Self>, server: &Arc<Server>, program: &Program, generation: u64) {
        let current = || server.generation.load(Ordering::SeqCst) == generation;
        let mut restarts: Vec<u64> = Vec::new();
        while current() {
            if let Err(error) = self.run_once(server, program, &current) {
                if current() {
                    let gone = lock(&server.session).gave_up();
                    self.tell_pages(server, gone.clients);
                    let detail = format!("Failed to start language server: {error}");
                    self.set_state(server, LspState::Crashed, Some(detail));
                }
                return;
            }
            if !current() {
                return;
            }
            let now = now_secs();
            restarts.retain(|at| now.saturating_sub(*at) <= RESTART_WINDOW_SECS);
            if restarts.len() as u32 >= MAX_RESTARTS_IN_WINDOW {
                let gone = lock(&server.session).gave_up();
                self.tell_pages(server, gone.clients);
                let detail = "Language server crashed repeatedly. Restart when ready.";
                self.set_state(server, LspState::Crashed, Some(detail.into()));
                return;
            }
            let ended = lock(&server.session).ended();
            self.tell_pages(server, ended.clients);
            restarts.push(now);
            let attempt = restarts.len() as u64;
            let detail =
                format!("Language server exited unexpectedly; restarting (attempt {attempt})…");
            self.set_state(server, LspState::Restarting, Some(detail));
            std::thread::sleep(Duration::from_millis(400 * attempt));
        }
    }

    /// Runs the process until it ends.
    fn run_once(
        self: &Arc<Self>,
        server: &Arc<Server>,
        program: &Program,
        current: &dyn Fn() -> bool,
    ) -> Result<(), String> {
        let mut command: Command = quiet(&program.program);
        let mut child = command
            .args(&program.args)
            .current_dir(&server.root)
            .env("PATH", search_path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| err.to_string())?;
        let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err("it has no input or output".into());
        };
        let (input, messages) = mpsc::channel::<String>();
        {
            let mut process = lock(&server.process);
            if !current() {
                drop(process);
                let _ = child.kill();
                let _ = child.wait();
                return Ok(());
            }
            *process = Some(Process {
                input,
                pid: child.id(),
            });
        }
        // Ends when the sender is dropped with the process.
        let writer = std::thread::spawn(move || {
            for message in messages {
                if write_lsp_frame(&mut stdin, &message).is_err() {
                    break;
                }
            }
        });
        self.set_state(server, LspState::Running, None);
        self.take_in(server, Session::began);
        let watched = Arc::downgrade(self);
        let watched_server = Arc::downgrade(server);
        let watching = watch_sources(&server.root, server.language, move |changes| {
            if let (Some(inner), Some(server)) = (watched.upgrade(), watched_server.upgrade()) {
                inner.take_in(&server, |session| session.files_changed(&changes));
            }
        });

        let mut reader = BufReader::new(stdout);
        while let Ok(Some(payload)) = read_lsp_frame(&mut reader) {
            server.last_activity.store(now_secs(), Ordering::Relaxed);
            self.take_in(server, |session| session.from_server(&payload));
        }

        drop(watching);
        // It may still run after closing its output or sending something unreadable.
        let _ = child.kill();
        let _ = child.wait();
        if current() {
            lock(&server.process).take();
        }
        let _ = writer.join();
        Ok(())
    }
}

#[cfg(test)]
#[path = "lsp_tests.rs"]
mod tests;
