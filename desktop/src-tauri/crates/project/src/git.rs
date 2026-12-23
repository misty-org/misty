use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

pub const NO_GIT: &str = "Git isn't installed on this computer.";
pub const QUICK: Duration = Duration::from_secs(30);
pub const NETWORK: Duration = Duration::from_secs(120);

#[cfg(windows)]
const NULL_DEVICE: &str = "NUL";
#[cfg(not(windows))]
const NULL_DEVICE: &str = "/dev/null";

const CLEARED: &[&str] = &[
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
    "GIT_CEILING_DIRECTORIES",
    "GIT_DISCOVERY_ACROSS_FILESYSTEM",
    "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_GLOBAL",
    "GIT_EXTERNAL_DIFF",
    "GIT_DIFF_OPTS",
    "GIT_PAGER",
    "PAGER",
    "GIT_EDITOR",
    "GIT_SEQUENCE_EDITOR",
    "GIT_TRACE",
    "GIT_TRACE_PACKET",
    "GIT_TRACE_SETUP",
    "GIT_TRACE2",
    "GIT_TRACE2_EVENT",
    "GIT_TRACE2_PERF",
    "GIT_REDIRECT_STDERR",
    "GIT_QUARANTINE_PATH",
];

static WRITING: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Default::default);

pub struct CheckoutGuard(PathBuf);

impl CheckoutGuard {
    pub fn acquire(folder: &Path) -> Result<Self, String> {
        let path = folder.canonicalize().map_err(|err| err.to_string())?;
        let key = path
            .ancestors()
            .find(|dir| dir.join(".git").exists())
            .unwrap_or(&path)
            .to_owned();
        let mut busy = WRITING.lock().unwrap_or_else(|err| err.into_inner());
        if !busy.insert(key.clone()) {
            return Err("A Git action is already running in this checkout. Wait for it to finish and try again.".into());
        }
        Ok(Self(key))
    }
}

impl Drop for CheckoutGuard {
    fn drop(&mut self) {
        WRITING
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .remove(&self.0);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitAvailability {
    pub installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_steps: Option<String>,
}

pub fn check_git_availability() -> GitAvailability {
    match Git::find() {
        Ok(git) => {
            let version = git.in_dir(Path::new(".")).arg("--version").run().ok().map(|o| o.text());
            GitAvailability {
                installed: true,
                version,
                install_steps: None,
            }
        }
        Err(_) => GitAvailability {
            installed: false,
            version: None,
            install_steps: Some(missing_git_install_steps().into()),
        },
    }
}

pub fn missing_git_install_steps() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Install Git with Xcode Command Line Tools by running `xcode-select --install` in Terminal, or install it from https://git-scm.com/download/mac."
    }
    #[cfg(windows)]
    {
        "Install Git for Windows by running `winget install Git.Git` in Terminal, or download the installer from https://git-scm.com/download/win."
    }
    #[cfg(all(not(target_os = "macos"), not(windows)))]
    {
        "Install Git with your package manager (for example `sudo apt install git` or `sudo dnf install git`), then reopen this project."
    }
}

#[derive(Clone, Debug)]
pub struct Git {
    program: PathBuf,
    path_env: OsString,
}

#[derive(Debug)]
pub struct Output {
    pub stdout: Vec<u8>,
}

impl Output {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout)
            .trim_end_matches(['\n', '\r'])
            .to_owned()
    }

    pub fn raw(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    pub fn lines(&self) -> Vec<String> {
        String::from_utf8_lossy(&self.stdout)
            .lines()
            .map(|line| line.trim_end_matches('\r').to_owned())
            .filter(|line| !line.is_empty())
            .collect()
    }
}

#[derive(Debug)]
pub enum Failure {
    Missing,
    TimedOut,
    Failed { code: Option<i32>, stderr: String },
}

impl Failure {
    pub fn stderr(&self) -> &str {
        match self {
            Self::Failed { stderr, .. } => stderr,
            _ => "",
        }
    }

    pub fn plain(&self, reaching: Option<&str>) -> String {
        match self {
            Self::Missing => format!("{NO_GIT} {}", missing_git_install_steps()),
            Self::TimedOut => "Git took too long. Try again.".into(),
            Self::Failed { stderr, .. } => plain_error(stderr, reaching),
        }
    }
}

fn plain_error(stderr: &str, reaching: Option<&str>) -> String {
    let lower = stderr.to_ascii_lowercase();
    let unreachable = [
        "could not resolve host",
        "could not read from remote repository",
        "permission denied (publickey",
        "authentication failed",
        "terminal prompts disabled",
        "could not read username",
        "could not read password",
        "host key verification failed",
        "repository not found",
        "connection timed out",
        "connection refused",
        "unable to access",
    ];
    if unreachable.iter().any(|sign| lower.contains(sign)) {
        let place = reaching.unwrap_or("the remote");
        return format!("Git couldn't reach {place}: sign in with Git on this computer first.");
    }
    if lower.contains("not a git repository") {
        return "That folder isn't a Git repository.".into();
    }
    if lower.contains("dubious ownership") {
        return "Git won't work in that folder because another user owns it.".into();
    }
    if lower.contains("stale info") || lower.contains("fetch first") || lower.contains("non-fast-forward") {
        return "The remote branch has newer commits you don't have yet. Fetch or pull before pushing.".into();
    }
    let first = stderr
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("it stopped without saying why");
    let first: String = first
        .trim_start_matches("fatal: ")
        .trim_start_matches("error: ")
        .chars()
        .take(300)
        .collect();
    format!("Git couldn't do that: {first}")
}

fn augmented_path() -> OsString {
    let current = std::env::var_os("PATH").unwrap_or_default();
    #[cfg(unix)]
    {
        let mut parts: Vec<PathBuf> = std::env::split_paths(&current).collect();
        for extra in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"] {
            let candidate = PathBuf::from(extra);
            if !parts.iter().any(|p| p == &candidate) {
                parts.push(candidate);
            }
        }
        std::env::join_paths(parts).unwrap_or(current)
    }
    #[cfg(not(unix))]
    {
        current
    }
}

pub struct Run<'a> {
    git: &'a Git,
    dir: PathBuf,
    args: Vec<OsString>,
    env_extra: Vec<(OsString, OsString)>,
    input: Option<Vec<u8>>,
    timeout: Duration,
    network: bool,
    hooks: bool,
}

impl Git {
    pub fn find() -> Result<Self, Failure> {
        let path_env = augmented_path();
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let program = which::which_in("git", Some(&path_env), &cwd).map_err(|_| Failure::Missing)?;
        Ok(Self { program, path_env })
    }

    pub fn in_dir(&self, dir: &Path) -> Run<'_> {
        Run {
            git: self,
            dir: dir.to_owned(),
            args: Vec::new(),
            env_extra: Vec::new(),
            input: None,
            timeout: QUICK,
            network: false,
            hooks: false,
        }
    }
}

impl<'a> Run<'a> {
    pub fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.args.push(arg.as_ref().to_owned());
        self
    }

    pub fn args(mut self, args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Self {
        for arg in args {
            self.args.push(arg.as_ref().to_owned());
        }
        self
    }

    pub fn env(mut self, key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.env_extra
            .push((key.as_ref().to_owned(), value.as_ref().to_owned()));
        self
    }

    pub fn input(mut self, bytes: impl Into<Vec<u8>>) -> Self {
        self.input = Some(bytes.into());
        self
    }

    pub fn network(mut self) -> Self {
        self.network = true;
        self.timeout = NETWORK;
        self
    }

    pub fn with_hooks(mut self) -> Self {
        self.hooks = true;
        self
    }

    pub fn timeout(mut self, duration: Duration) -> Self {
        self.timeout = duration;
        self
    }

    pub fn run(self) -> Result<Output, Failure> {
        let mut cmd = Command::new(&self.git.program);
        cmd.current_dir(&self.dir);
        for var in CLEARED {
            cmd.env_remove(var);
        }
        cmd.env("PATH", &self.git.path_env);
        cmd.env("GIT_TERMINAL_PROMPT", "0");
        cmd.env("GCM_INTERACTIVE", "never");
        cmd.env("GIT_ASKPASS", "");
        cmd.env("SSH_ASKPASS", "");
        cmd.env("SSH_ASKPASS_REQUIRE", "never");
        cmd.env("GIT_PROTOCOL_FROM_USER", "0");
        cmd.env("LC_ALL", "C");
        cmd.env("LANGUAGE", "C");
        if self.network {
            cmd.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
        } else {
            cmd.env("GIT_OPTIONAL_LOCKS", "0");
        }
        for (k, v) in &self.env_extra {
            cmd.env(k, v);
        }

        cmd.args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "protocol.ext.allow=never",
            "-c",
            if cfg!(test) {
                "protocol.file.allow=always"
            } else {
                "protocol.file.allow=never"
            },
            "-c",
            "core.quotePath=false",
        ]);
        if !self.hooks {
            cmd.args(["-c", &format!("core.hooksPath={NULL_DEVICE}")]);
        }
        cmd.args(&self.args);

        cmd.stdin(if self.input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn().map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                Failure::Missing
            } else {
                Failure::Failed {
                    code: None,
                    stderr: err.to_string(),
                }
            }
        })?;

        if let Some(bytes) = self.input {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(&bytes);
            }
        }

        drain_with_timeout(&mut child, self.timeout)
    }
}

fn drain_with_timeout(child: &mut Child, timeout: Duration) -> Result<Output, Failure> {
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (out_tx, out_rx) = mpsc::channel();
    let (err_tx, err_rx) = mpsc::channel();

    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut r) = stdout {
            let _ = r.read_to_end(&mut buf);
        }
        let _ = out_tx.send(buf);
    });
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut r) = stderr {
            let _ = r.read_to_end(&mut buf);
        }
        let _ = err_tx.send(buf);
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Failure::TimedOut);
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(err) => {
                return Err(Failure::Failed {
                    code: None,
                    stderr: err.to_string(),
                });
            }
        }
    };

    let stdout_bytes = out_rx.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
    let stderr_bytes = err_rx.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
    if status.success() {
        Ok(Output {
            stdout: stdout_bytes,
        })
    } else {
        Err(Failure::Failed {
            code: status.code(),
            stderr: String::from_utf8_lossy(&stderr_bytes).into_owned(),
        })
    }
}
