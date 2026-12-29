#[cfg(any(target_os = "macos", windows))]
mod daemon;
#[cfg(target_os = "macos")]
pub mod exit_watcher;
#[cfg(target_os = "macos")]
#[allow(
    clippy::disallowed_methods,
    reason = "resolves the folder the person lent before linking it, and marks the files a command added there as misty_core::files::quarantine does"
)]
mod macos;
#[cfg(any(target_os = "macos", windows))]
mod output;
#[cfg(target_os = "macos")]
mod process_tree;
#[cfg(any(target_os = "macos", windows))]
#[allow(
    clippy::disallowed_methods,
    reason = "stages the host's own tool links in a temporary folder of its own"
)]
mod tools;
#[cfg(windows)]
mod windows;
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "an agent's shell workspace (agent-workspaces/<hash>) is the host's own folder; it replaces only its own shared-folder link and never reads through it"
)]
pub mod workspace;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

pub use workspace::{folder_for, MAX_WORKSPACE_BYTES, SHARED_FOLDER_LINK};

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);
pub const MAX_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_COMMAND_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub struct SharedFolder {
    pub root: PathBuf,
    pub writable: bool,
}

#[derive(Debug, Clone)]
pub struct ShellRequest {
    pub command: String,
    pub timeout: Option<Duration>,
    pub folder: Option<SharedFolder>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellOutcome {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub truncated: bool,
    pub shared_folder: Option<&'static str>,
}

pub async fn run(
    tools_program: &Path,
    workspace: &Path,
    request: ShellRequest,
    stop: Arc<AtomicBool>,
) -> Result<ShellOutcome, String> {
    if request.command.trim().is_empty() {
        return Err("shell_command_empty".into());
    }
    if request.command.len() > MAX_COMMAND_BYTES {
        return Err("shell_command_too_long".into());
    }
    let timeout = request.timeout.unwrap_or(DEFAULT_TIMEOUT).min(MAX_TIMEOUT);
    let workspace = workspace::prepare(workspace)?;
    let linked = workspace::link_folder(&workspace, request.folder.as_ref())?;
    let full = Arc::new(AtomicBool::new(false));
    let size_watch = tokio::spawn(workspace::stop_when_full(
        workspace.clone(),
        MAX_WORKSPACE_BYTES,
        stop.clone(),
        full.clone(),
    ));
    let outcome = platform_run(tools_program, &workspace, &request, timeout, stop).await;
    size_watch.abort();
    let mut outcome = outcome?;
    outcome.shared_folder = linked;
    if full.load(Ordering::Acquire) {
        outcome
            .stderr
            .push_str("\nStopped: this chat's workspace is full. Delete files in it to make room.");
    }
    Ok(outcome)
}

#[allow(
    clippy::disallowed_methods,
    reason = "resolves the host's own workspace folder to find its daemon"
)]
pub fn end(workspace: &Path) {
    #[cfg(any(target_os = "macos", windows))]
    daemon::end(&std::fs::canonicalize(workspace).unwrap_or_else(|_| workspace.to_path_buf()));
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = workspace;
}

pub fn end_all() {
    #[cfg(any(target_os = "macos", windows))]
    daemon::end_all();
}

#[cfg(target_os = "macos")]
async fn platform_run(
    tools_program: &Path,
    workspace: &Path,
    request: &ShellRequest,
    timeout: Duration,
    stop: Arc<AtomicBool>,
) -> Result<ShellOutcome, String> {
    macos::run(tools_program, workspace, request, timeout, stop).await
}

#[cfg(windows)]
async fn platform_run(
    tools_program: &Path,
    workspace: &Path,
    request: &ShellRequest,
    timeout: Duration,
    stop: Arc<AtomicBool>,
) -> Result<ShellOutcome, String> {
    windows::run(tools_program, workspace, request, timeout, stop).await
}

#[cfg(not(any(target_os = "macos", windows)))]
async fn platform_run(
    _tools_program: &Path,
    _workspace: &Path,
    _request: &ShellRequest,
    _timeout: Duration,
    _stop: Arc<AtomicBool>,
) -> Result<ShellOutcome, String> {
    Err("shell_unsupported_platform".into())
}

pub(crate) struct Shells {
    program: PathBuf,
    jobs: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl Shells {
    pub(crate) fn new(program: PathBuf) -> Self {
        Self {
            program,
            jobs: Mutex::new(HashMap::new()),
        }
    }

    pub(crate) async fn run(
        &self,
        job: String,
        workspace: PathBuf,
        request: ShellRequest,
    ) -> Result<ShellOutcome, String> {
        workspace::check_place(&workspace)?;
        let stop = Arc::new(AtomicBool::new(false));
        self.jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(job.clone(), stop.clone());
        let outcome = run(&self.program, &workspace, request, stop).await;
        self.jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&job);
        outcome
    }

    pub(crate) fn running(&self) -> u32 {
        self.jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len() as u32
    }

    pub(crate) fn cancel(&self, job: &str) {
        if let Some(stop) = self
            .jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(job)
        {
            stop.store(true, Ordering::Release);
        }
    }

    pub(crate) fn forget(&self, workspace: &Path) -> Result<(), String> {
        workspace::check_place(workspace)?;
        end(workspace);
        Ok(())
    }

    pub(crate) fn end_all(&self) {
        for stop in self
            .jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
        {
            stop.store(true, Ordering::Release);
        }
        end_all();
    }
}
