use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub(crate) const NO_GIT: &str = "Git isn't installed on this device.";
pub(crate) const QUICK: Duration = Duration::from_secs(30);
pub(crate) const FETCH: Duration = Duration::from_secs(10 * 60);
pub(crate) const CLONE: Duration = Duration::from_secs(60 * 60);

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

#[derive(Clone, Debug)]
pub(crate) struct Git {
    program: PathBuf,
    path_env: OsString,
    isolated: bool,
}

#[derive(Debug)]
pub(crate) struct Output {
    pub stdout: Vec<u8>,
}

impl Output {
    pub(crate) fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout)
            .trim_end_matches(['\n', '\r'])
            .to_owned()
    }

    pub(crate) fn lines(&self) -> Vec<String> {
        String::from_utf8_lossy(&self.stdout)
            .lines()
            .map(|line| line.trim_end_matches('\r').to_owned())
            .filter(|line| !line.is_empty())
            .collect()
    }
}

#[derive(Debug)]
pub(crate) enum Failure {
    Missing,
    TimedOut,
    Failed { code: Option<i32>, stderr: String },
}

impl Failure {
    pub(crate) fn stderr(&self) -> &str {
        match self {
            Self::Failed { stderr, .. } => stderr,
            _ => "",
        }
    }

    pub(crate) fn exited_with(&self, wanted: i32) -> bool {
        matches!(self, Self::Failed { code: Some(code), .. } if *code == wanted)
    }

    pub(crate) fn plain(&self, reaching: Option<&str>) -> String {
        match self {
            Self::Missing => NO_GIT.into(),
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
        let place = reaching.unwrap_or("the repository");
        return format!("Git couldn't reach {place}: sign in with Git on this device first.");
    }
    if lower.contains("not a git repository") {
        return "That folder isn't a Git repository.".into();
    }
    if lower.contains("dubious ownership") {
        return "Git won't work in that folder because another user owns it.".into();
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

enum Place {
    None,
    Dir(PathBuf),
    Worktree { admin: PathBuf, folder: PathBuf },
}

pub(crate) struct Run<'a> {
    git: &'a Git,
    place: Place,
    args: Vec<OsString>,
    input: Option<Vec<u8>>,
    timeout: Duration,
    network: bool,
    hooks: bool,
}

impl Git {
    #[allow(
        clippy::disallowed_methods,
        reason = "looks Git up on the person's own search path, which lives outside the gate"
    )]
    pub(crate) fn find() -> Option<Self> {
        let path_env = crate::engines::resolve::cli_search_path();
        let cwd = std::env::temp_dir();
        let candidates: &[&str] = if cfg!(windows) {
            &["git.exe"]
        } else {
            &["git"]
        };
        candidates
            .iter()
            .find_map(|name| which::which_in(name, Some(&path_env), &cwd).ok())
            .filter(|found| {
                !cfg!(windows)
                    || found
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            })
            .map(|program| Self { program, path_env, isolated: false })
    }

    #[cfg(test)]
    pub(crate) fn program(&self) -> &Path {
        &self.program
    }

    // Ephemeral checkouts must not inherit URL rewrites, filters or credential
    // helpers from the user's other repositories.
    pub(super) fn isolated(mut self) -> Self {
        self.isolated = true;
        self
    }

    pub(crate) fn plain(&self) -> Run<'_> {
        self.run_at(Place::None)
    }

    pub(crate) fn in_dir(&self, dir: &Path) -> Run<'_> {
        self.run_at(Place::Dir(dir.to_path_buf()))
    }

    pub(crate) fn in_worktree(&self, admin: &Path, folder: &Path) -> Run<'_> {
        self.run_at(Place::Worktree {
            admin: admin.to_path_buf(),
            folder: folder.to_path_buf(),
        })
    }

    fn run_at(&self, place: Place) -> Run<'_> {
        Run {
            git: self,
            place,
            args: Vec::new(),
            input: None,
            timeout: QUICK,
            network: false,
            hooks: false,
        }
    }
}

impl Run<'_> {
    pub(crate) fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.args.push(arg.as_ref().to_owned());
        self
    }

    pub(crate) fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.args
            .extend(args.into_iter().map(|arg| arg.as_ref().to_owned()));
        self
    }

    #[cfg_attr(
        not(test),
        allow(
            dead_code,
            reason = "a commit's message reaches Git on stdin, never as an argument"
        )
    )]
    pub(crate) fn input(mut self, bytes: Vec<u8>) -> Self {
        self.input = Some(bytes);
        self
    }

    pub(crate) fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub(crate) fn network(mut self) -> Self {
        self.network = true;
        self
    }

    #[cfg_attr(
        not(test),
        allow(
            dead_code,
            reason = "committing runs the person's own hooks on their own repository"
        )
    )]
    pub(crate) fn with_hooks(mut self) -> Self {
        self.hooks = true;
        self
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.git.program);
        command.env("PATH", &self.git.path_env);
        for name in CLEARED {
            command.env_remove(name);
        }
        command
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "never")
            .env("GIT_ASKPASS", "")
            .env("SSH_ASKPASS", "")
            .env("SSH_ASKPASS_REQUIRE", "never")
            .env("GIT_PROTOCOL_FROM_USER", "0")
            .env("LC_ALL", "C")
            .env("LANGUAGE", "C");
        if self.git.isolated {
            command.env("GIT_CONFIG_GLOBAL", NULL_DEVICE)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_ATTR_NOSYSTEM", "1")
                .env("GH_PROMPT_DISABLED", "1")
                .env_remove("GIT_TEMPLATE_DIR")
                .env_remove("GIT_EXEC_PATH")
                .env_remove("GIT_SSL_NO_VERIFY")
                .env_remove("GIT_PROXY_COMMAND")
                .env_remove("GIT_CONFIG_SYSTEM")
                .env_remove("GIT_DEFAULT_HASH")
                .env_remove("GIT_DEFAULT_REF_FORMAT")
                .env_remove("GIT_ALLOW_PROTOCOL")
                .env_remove("GH_REPO")
                .env_remove("GH_DEBUG");
        }
        if !self.network {
            command.env("GIT_OPTIONAL_LOCKS", "0");
        } else if self.git.isolated {
            command
                .env_remove("GIT_SSH")
                .env("GIT_SSH_VARIANT", "ssh")
                .env("GIT_SSH_COMMAND", "ssh -F none -o BatchMode=yes -o StrictHostKeyChecking=yes -o UpdateHostKeys=no");
        } else if self.wants_batch_ssh() {
            command.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
        }
        if !self.hooks {
            command
                .arg("-c")
                .arg(format!("core.hooksPath={NULL_DEVICE}"));
        }
        command.args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "protocol.ext.allow=never",
            "-c",
            "protocol.file.allow=never",
            "-c",
            "core.quotePath=false",
        ]);
        match &self.place {
            Place::None => {
                command.current_dir(std::env::temp_dir());
            }
            Place::Dir(dir) => {
                command.arg("-C").arg(dir).current_dir(dir);
            }
            Place::Worktree { admin, folder } => {
                let mut git_dir = OsString::from("--git-dir=");
                git_dir.push(admin);
                let mut work_tree = OsString::from("--work-tree=");
                work_tree.push(folder);
                command.arg(git_dir).arg(work_tree).current_dir(folder);
            }
        }
        command.args(&self.args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        command
    }

    fn wants_batch_ssh(&self) -> bool {
        if std::env::var_os("GIT_SSH_COMMAND").is_some() || std::env::var_os("GIT_SSH").is_some() {
            return false;
        }
        let probe = Run {
            git: self.git,
            place: match &self.place {
                Place::None => Place::None,
                Place::Dir(dir) => Place::Dir(dir.clone()),
                Place::Worktree { admin, folder } => Place::Worktree {
                    admin: admin.clone(),
                    folder: folder.clone(),
                },
            },
            args: ["config", "--get", "core.sshCommand"]
                .iter()
                .map(OsString::from)
                .collect(),
            input: None,
            timeout: QUICK,
            network: false,
            hooks: false,
        };
        probe.run().is_err()
    }

    pub(crate) fn run(self) -> Result<Output, Failure> {
        self.inspect_failure(|_, _, _| {})
    }

    // Git sometimes puts its machine-relevant status on stdout on failure.
    // Let native callers classify it without putting that output in UI errors.
    pub(super) fn inspect_failure(
        self,
        observe: impl FnOnce(Option<i32>, &[u8], &str),
    ) -> Result<Output, Failure> {
        let mut command = self.command();
        command
            .stdin(if self.input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => Failure::Missing,
            _ => Failure::Failed {
                code: None,
                stderr: error.to_string(),
            },
        })?;
        if let (Some(bytes), Some(mut stdin)) = (self.input, child.stdin.take()) {
            std::thread::spawn(move || {
                let _ = stdin.write_all(&bytes);
            });
        }
        let (send, receive) = mpsc::channel::<(bool, Vec<u8>)>();
        drain(&mut child, true, send.clone());
        drain(&mut child, false, send);
        let deadline = Instant::now() + self.timeout;
        let mut stdout = None;
        let mut stderr = None;
        while stdout.is_none() || stderr.is_none() {
            let left = deadline.saturating_duration_since(Instant::now());
            match receive.recv_timeout(left) {
                Ok((true, bytes)) => stdout = Some(bytes),
                Ok((false, bytes)) => stderr = Some(bytes),
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Failure::TimedOut);
                }
            }
        }
        let status = child.wait().map_err(|error| Failure::Failed {
            code: None,
            stderr: error.to_string(),
        })?;
        let stderr = String::from_utf8_lossy(&stderr.unwrap_or_default()).into_owned();
        if status.success() {
            Ok(Output {
                stdout: stdout.unwrap_or_default(),
            })
        } else {
            observe(status.code(), stdout.as_deref().unwrap_or_default(), &stderr);
            Err(Failure::Failed {
                code: status.code(),
                stderr,
            })
        }
    }

    pub(crate) fn ok(self) -> bool {
        self.run().is_ok()
    }
}

fn drain(child: &mut Child, out: bool, send: mpsc::Sender<(bool, Vec<u8>)>) {
    let reader: Option<Box<dyn Read + Send>> = if out {
        child
            .stdout
            .take()
            .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>)
    } else {
        child
            .stderr
            .take()
            .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>)
    };
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut reader) = reader {
            let _ = reader.read_to_end(&mut bytes);
        }
        let _ = send.send((out, bytes));
    });
}
