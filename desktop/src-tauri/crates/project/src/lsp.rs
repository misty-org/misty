//! Shared language server (LSP) lifecycle manager for Misty desktop and `misty-agents`.
//!
//! Manages one server process per `(canonical_project_root, LspLanguage)` with:
//! - Automatic discovery of local project binaries (`.bin/`, `.venv/`) and PATH binaries
//! - Explicit opt-in installation using fixed command/argument arrays (never a shell)
//! - Crash recovery with bounded restarts (never blocks editing)
//! - Automatic idle shutdown after 10 minutes of inactivity

use std::collections::HashMap;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::lsp_framing::{read_lsp_frame, write_lsp_frame};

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

#[derive(Debug, Clone)]
struct ResolvedBinary {
    program: PathBuf,
    args: Vec<String>,
}

#[derive(Debug, Clone)]
struct InstallPlan {
    program: PathBuf,
    args: Vec<String>,
    display: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct LspKey {
    root: PathBuf,
    language: LspLanguage,
}

struct ManagedServer {
    tx: mpsc::Sender<String>,
    last_activity: Arc<AtomicU64>,
    stopped: Arc<AtomicBool>,
    child_pid: Arc<Mutex<Option<u32>>>,
    binary_display: String,
    state: Arc<Mutex<LspState>>,
    detail: Arc<Mutex<Option<String>>>,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn resolve_server_binary(root: &Path, language: LspLanguage) -> Option<ResolvedBinary> {
    let candidates: Vec<(Option<PathBuf>, &str, Vec<&str>)> = match language {
        LspLanguage::Typescript => vec![
            (
                Some(root.join("node_modules/.bin/typescript-language-server")),
                "typescript-language-server",
                vec!["--stdio"],
            ),
            (None, "typescript-language-server", vec!["--stdio"]),
            (
                Some(root.join("node_modules/.bin/vtsls")),
                "vtsls",
                vec!["--stdio"],
            ),
            (None, "vtsls", vec!["--stdio"]),
        ],
        LspLanguage::Python => vec![
            (
                Some(root.join(".venv/bin/pyright-langserver")),
                "pyright-langserver",
                vec!["--stdio"],
            ),
            (
                Some(root.join("venv/bin/pyright-langserver")),
                "pyright-langserver",
                vec!["--stdio"],
            ),
            (None, "pyright-langserver", vec!["--stdio"]),
            (None, "basedpyright-langserver", vec!["--stdio"]),
            (None, "pylsp", vec![]),
        ],
        LspLanguage::Rust => vec![(None, "rust-analyzer", vec![])],
        LspLanguage::Go => vec![(None, "gopls", vec![])],
    };

    for (local_path, bin_name, args) in candidates {
        if let Some(path) = local_path {
            if path.is_file() {
                return Some(ResolvedBinary {
                    program: path,
                    args: args.into_iter().map(String::from).collect(),
                });
            }
            continue;
        }
        if let Ok(found) = which::which(bin_name) {
            return Some(ResolvedBinary {
                program: found,
                args: args.into_iter().map(String::from).collect(),
            });
        }
    }
    None
}

fn install_plan_for(language: LspLanguage) -> (Option<InstallPlan>, String) {
    match language {
        LspLanguage::Typescript => {
            let display = "npm install -g typescript-language-server typescript".to_string();
            let plan = which::which("npm").ok().map(|program| InstallPlan {
                program,
                args: vec![
                    "install".into(),
                    "-g".into(),
                    "typescript-language-server".into(),
                    "typescript".into(),
                ],
                display: display.clone(),
            });
            (plan, display)
        }
        LspLanguage::Python => {
            if let Ok(npm) = which::which("npm") {
                let display = "npm install -g pyright".to_string();
                return (
                    Some(InstallPlan {
                        program: npm,
                        args: vec!["install".into(), "-g".into(), "pyright".into()],
                        display: display.clone(),
                    }),
                    display,
                );
            }
            let pip = which::which("pip3").or_else(|_| which::which("pip")).ok();
            let display = "pip install pyright".to_string();
            let plan = pip.map(|program| InstallPlan {
                program,
                args: vec!["install".into(), "pyright".into()],
                display: display.clone(),
            });
            (plan, display)
        }
        LspLanguage::Rust => {
            let display = "rustup component add rust-analyzer".to_string();
            let plan = which::which("rustup").ok().map(|program| InstallPlan {
                program,
                args: vec!["component".into(), "add".into(), "rust-analyzer".into()],
                display: display.clone(),
            });
            (plan, display)
        }
        LspLanguage::Go => {
            let display = "go install golang.org/x/tools/gopls@latest".to_string();
            let plan = which::which("go").ok().map(|program| InstallPlan {
                program,
                args: vec!["install".into(), "golang.org/x/tools/gopls@latest".into()],
                display: display.clone(),
            });
            (plan, display)
        }
    }
}

fn kill_pid(pid: u32) {
    #[cfg(unix)]
    unsafe {
        libc::kill(pid as libc::pid_t, libc::SIGTERM);
    }
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// Manages language server processes across local or remote workspaces.
pub struct LspManager {
    servers: Arc<Mutex<HashMap<LspKey, Arc<ManagedServer>>>>,
    sink: LspEventSink,
}

impl LspManager {
    pub fn new(sink: LspEventSink) -> Arc<Self> {
        let manager = Arc::new(Self {
            servers: Arc::new(Mutex::new(HashMap::new())),
            sink,
        });
        Self::spawn_idle_sweeper(Arc::clone(&manager));
        manager
    }

    fn spawn_idle_sweeper(manager: Arc<Self>) {
        std::thread::Builder::new()
            .name("misty-lsp-sweeper".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_secs(IDLE_SWEEP_INTERVAL_SECS));
                let now = now_secs();
                let expired: Vec<LspKey> = {
                    let guard = manager.servers.lock().unwrap_or_else(|e| e.into_inner());
                    guard
                        .iter()
                        .filter_map(|(key, srv)| {
                            let last = srv.last_activity.load(Ordering::Relaxed);
                            if now.saturating_sub(last) >= IDLE_SHUTDOWN_SECS {
                                Some(key.clone())
                            } else {
                                None
                            }
                        })
                        .collect()
                };
                for key in expired {
                    manager.stop(&key.root, key.language);
                }
            })
            .ok();
    }

    /// Probes binary availability and running status without starting a process.
    pub fn status(&self, root: &Path, language: LspLanguage) -> LspServerStatus {
        let key = LspKey {
            root: root.to_path_buf(),
            language,
        };
        let (plan, hint) = install_plan_for(language);
        let existing = {
            let guard = self.servers.lock().unwrap_or_else(|e| e.into_inner());
            guard.get(&key).cloned()
        };
        if let Some(server) = existing {
            let state = *server.state.lock().unwrap_or_else(|e| e.into_inner());
            let detail = server.detail.lock().unwrap_or_else(|e| e.into_inner()).clone();
            return LspServerStatus {
                language,
                state,
                binary: Some(server.binary_display.clone()),
                install_hint: Some(hint),
                can_install: plan.is_some(),
                detail,
            };
        }

        if let Some(resolved) = resolve_server_binary(root, language) {
            LspServerStatus {
                language,
                state: LspState::Stopped,
                binary: Some(resolved.program.to_string_lossy().into_owned()),
                install_hint: Some(hint),
                can_install: plan.is_some(),
                detail: None,
            }
        } else {
            LspServerStatus {
                language,
                state: LspState::Missing,
                binary: None,
                install_hint: Some(hint),
                can_install: plan.is_some(),
                detail: Some("Language server binary not found on this computer.".into()),
            }
        }
    }

    /// Starts (or returns the already running) language server for `(root, language)`.
    pub fn start(self: &Arc<Self>, root: &Path, language: LspLanguage) -> Result<LspServerStatus, String> {
        let key = LspKey {
            root: root.to_path_buf(),
            language,
        };
        {
            let guard = self.servers.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = guard.get(&key) {
                let state = *existing.state.lock().unwrap_or_else(|e| e.into_inner());
                if !existing.stopped.load(Ordering::SeqCst)
                    && matches!(state, LspState::Running | LspState::Starting | LspState::Restarting)
                {
                    existing.last_activity.store(now_secs(), Ordering::Relaxed);
                    return Ok(self.status(root, language));
                }
            }
        }

        let resolved = match resolve_server_binary(root, language) {
            Some(found) => found,
            None => {
                (self.sink)(LspEvent::Status {
                    root: root.to_string_lossy().into_owned(),
                    language,
                    state: LspState::Missing,
                    detail: Some("Language server binary not found.".into()),
                });
                return Ok(self.status(root, language));
            }
        };

        let (tx, rx) = mpsc::channel::<String>();
        let server = Arc::new(ManagedServer {
            tx,
            last_activity: Arc::new(AtomicU64::new(now_secs())),
            stopped: Arc::new(AtomicBool::new(false)),
            child_pid: Arc::new(Mutex::new(None)),
            binary_display: resolved.program.to_string_lossy().into_owned(),
            state: Arc::new(Mutex::new(LspState::Starting)),
            detail: Arc::new(Mutex::new(None)),
        });

        {
            let mut guard = self.servers.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(old) = guard.insert(key.clone(), Arc::clone(&server)) {
                old.stopped.store(true, Ordering::SeqCst);
                if let Some(pid) = *old.child_pid.lock().unwrap_or_else(|e| e.into_inner()) {
                    kill_pid(pid);
                }
            }
        }

        let mgr = Arc::clone(self);
        let root_buf = root.to_path_buf();
        let server_handle = Arc::clone(&server);
        std::thread::Builder::new()
            .name(format!("misty-lsp-{language:?}"))
            .spawn(move || {
                mgr.supervise_loop(root_buf, language, resolved, server_handle, rx);
            })
            .map_err(|err| format!("Failed spawning LSP supervisor thread: {err}"))?;

        Ok(self.status(root, language))
    }

    fn supervise_loop(
        self: Arc<Self>,
        root: PathBuf,
        language: LspLanguage,
        resolved: ResolvedBinary,
        server: Arc<ManagedServer>,
        rx: mpsc::Receiver<String>,
    ) {
        let root_str = root.to_string_lossy().into_owned();
        let mut restart_times: Vec<u64> = Vec::new();
        let shared_rx = Arc::new(Mutex::new(rx));

        loop {
            if server.stopped.load(Ordering::SeqCst) {
                break;
            }

            let mut cmd = Command::new(&resolved.program);
            cmd.args(&resolved.args)
                .current_dir(&root)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }

            let mut child: Child = match cmd.spawn() {
                Ok(child) => child,
                Err(err) => {
                    self.set_state(
                        &server,
                        &root_str,
                        language,
                        LspState::Crashed,
                        Some(format!("Failed to start language server: {err}")),
                    );
                    break;
                }
            };

            *server.child_pid.lock().unwrap_or_else(|e| e.into_inner()) = Some(child.id());
            self.set_state(&server, &root_str, language, LspState::Running, None);

            let mut stdin = match child.stdin.take() {
                Some(s) => s,
                None => break,
            };
            let stdout = match child.stdout.take() {
                Some(s) => s,
                None => break,
            };

            let alive = Arc::new(AtomicBool::new(true));
            let writer_alive = Arc::clone(&alive);
            let writer_stopped = Arc::clone(&server.stopped);
            let writer_activity = Arc::clone(&server.last_activity);
            let writer_rx = Arc::clone(&shared_rx);

            let writer_thread = std::thread::Builder::new()
                .name(format!("misty-lsp-in-{language:?}"))
                .spawn(move || loop {
                    if !writer_alive.load(Ordering::SeqCst) || writer_stopped.load(Ordering::SeqCst)
                    {
                        break;
                    }
                    let next = {
                        let guard = writer_rx.lock().unwrap_or_else(|e| e.into_inner());
                        guard.recv_timeout(Duration::from_millis(200))
                    };
                    match next {
                        Ok(msg) => {
                            writer_activity.store(now_secs(), Ordering::Relaxed);
                            if write_lsp_frame(&mut stdin, &msg).is_err() {
                                break;
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                })
                .ok();

            let mut reader = BufReader::new(stdout);
            while let Ok(Some(payload)) = read_lsp_frame(&mut reader) {
                server.last_activity.store(now_secs(), Ordering::Relaxed);
                (self.sink)(LspEvent::Message {
                    root: root_str.clone(),
                    language,
                    payload,
                });
            }

            alive.store(false, Ordering::SeqCst);
            let _ = child.wait();
            *server.child_pid.lock().unwrap_or_else(|e| e.into_inner()) = None;
            if let Some(handle) = writer_thread {
                let _ = handle.join();
            }

            if server.stopped.load(Ordering::SeqCst) {
                self.set_state(&server, &root_str, language, LspState::Stopped, None);
                break;
            }

            let now = now_secs();
            restart_times.retain(|ts| now.saturating_sub(*ts) <= RESTART_WINDOW_SECS);
            if restart_times.len() as u32 >= MAX_RESTARTS_IN_WINDOW {
                self.set_state(
                    &server,
                    &root_str,
                    language,
                    LspState::Crashed,
                    Some("Language server crashed repeatedly. Restart when ready.".into()),
                );
                break;
            }

            restart_times.push(now);
            let attempt = restart_times.len() as u64;
            self.set_state(
                &server,
                &root_str,
                language,
                LspState::Restarting,
                Some(format!("Language server exited unexpectedly; restarting (attempt {attempt})…")),
            );
            std::thread::sleep(Duration::from_millis(400 * attempt));
        }

        let mut guard = self.servers.lock().unwrap_or_else(|e| e.into_inner());
        let key = LspKey { root, language };
        if guard.get(&key).is_some_and(|entry| Arc::ptr_eq(entry, &server)) {
            if matches!(
                *server.state.lock().unwrap_or_else(|e| e.into_inner()),
                LspState::Stopped
            ) {
                guard.remove(&key);
            }
        }
    }

    fn set_state(
        &self,
        server: &ManagedServer,
        root_str: &str,
        language: LspLanguage,
        state: LspState,
        detail: Option<String>,
    ) {
        *server.state.lock().unwrap_or_else(|e| e.into_inner()) = state;
        *server.detail.lock().unwrap_or_else(|e| e.into_inner()) = detail.clone();
        (self.sink)(LspEvent::Status {
            root: root_str.to_string(),
            language,
            state,
            detail,
        });
    }

    /// Sends one raw JSON-RPC message string to the running server.
    pub fn send(&self, root: &Path, language: LspLanguage, payload: String) -> Result<(), String> {
        let key = LspKey {
            root: root.to_path_buf(),
            language,
        };
        let server = {
            let guard = self.servers.lock().unwrap_or_else(|e| e.into_inner());
            guard.get(&key).cloned()
        }
        .ok_or_else(|| "Language server is not running.".to_string())?;
        server.last_activity.store(now_secs(), Ordering::Relaxed);
        server
            .tx
            .send(payload)
            .map_err(|_| "Language server channel is closed.".to_string())
    }

    /// Stops a running language server cleanly.
    pub fn stop(&self, root: &Path, language: LspLanguage) {
        let key = LspKey {
            root: root.to_path_buf(),
            language,
        };
        let removed = {
            let mut guard = self.servers.lock().unwrap_or_else(|e| e.into_inner());
            guard.remove(&key)
        };
        if let Some(server) = removed {
            server.stopped.store(true, Ordering::SeqCst);
            if let Some(pid) = *server.child_pid.lock().unwrap_or_else(|e| e.into_inner()) {
                kill_pid(pid);
            }
            self.set_state(
                &server,
                &root.to_string_lossy(),
                language,
                LspState::Stopped,
                None,
            );
        }
    }

    /// Stops every active language server managed by this instance.
    pub fn stop_all(&self) {
        let keys: Vec<LspKey> = {
            let guard = self.servers.lock().unwrap_or_else(|e| e.into_inner());
            guard.keys().cloned().collect()
        };
        for key in keys {
            self.stop(&key.root, key.language);
        }
    }

    /// Explicitly installs a language server binary using its fixed package-manager command.
    /// Must only be invoked after explicit user confirmation.
    pub fn install(&self, root: &Path, language: LspLanguage) -> Result<LspInstallResult, String> {
        let (plan, hint) = install_plan_for(language);
        let Some(plan) = plan else {
            return Ok(LspInstallResult {
                language,
                installed: false,
                binary: None,
                message: format!("Required installer not found. Install manually with: {hint}"),
            });
        };

        let output = Command::new(&plan.program)
            .args(&plan.args)
            .stdin(Stdio::null())
            .output()
            .map_err(|err| format!("Failed running `{}`: {err}", plan.display))?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !output.status.success() {
            let detail = stderr.trim();
            let fallback = stdout.trim();
            return Ok(LspInstallResult {
                language,
                installed: false,
                binary: None,
                message: if !detail.is_empty() {
                    detail.to_string()
                } else if !fallback.is_empty() {
                    fallback.to_string()
                } else {
                    format!("Command `{}` exited with status {}.", plan.display, output.status)
                },
            });
        }

        let found = resolve_server_binary(root, language)
            .map(|r| r.program.to_string_lossy().into_owned());
        Ok(LspInstallResult {
            language,
            installed: found.is_some(),
            binary: found,
            message: format!("Installed using `{}`.", plan.display),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_hints_cover_all_four_languages() {
        for lang in [
            LspLanguage::Typescript,
            LspLanguage::Python,
            LspLanguage::Rust,
            LspLanguage::Go,
        ] {
            let (_, hint) = install_plan_for(lang);
            assert!(!hint.trim().is_empty());
        }
    }

    #[test]
    fn resolves_local_node_modules_binary_before_path() {
        let temp = tempfile::tempdir().expect("tempdir");
        let bin_dir = temp.path().join("node_modules/.bin");
        std::fs::create_dir_all(&bin_dir).expect("mkdir");
        let local_bin = bin_dir.join("typescript-language-server");
        std::fs::write(&local_bin, "#!/bin/sh\n").expect("write");

        let resolved = resolve_server_binary(temp.path(), LspLanguage::Typescript)
            .expect("should resolve local binary");
        assert_eq!(resolved.program, local_bin);
        assert_eq!(resolved.args, vec!["--stdio"]);
    }
}
