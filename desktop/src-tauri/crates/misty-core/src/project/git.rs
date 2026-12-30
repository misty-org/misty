use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const NO_GIT: &str = "Git isn't installed on this computer.";
pub const QUICK: Duration = Duration::from_secs(30);
pub const NETWORK: Duration = Duration::from_secs(120);
/// Room for the person's own hooks, large checkouts and slow uploads.
pub const LONG: Duration = Duration::from_secs(15 * 60);
pub const CLONE: Duration = Duration::from_secs(60 * 60);

#[cfg(windows)]
const NULL_DEVICE: &str = "NUL";
#[cfg(not(windows))]
const NULL_DEVICE: &str = "/dev/null";

/// A note beside a checkout's own Git data. A chat's own computer changes that checkout's files, but never gets its Git
/// data, so it can neither see this note nor take it away.
const OWN_COMPUTER: &str = "misty-own-computer";

/// Where a checkout keeps its Git data: its `.git` folder, or the folder a worktree's `.git` file names.
#[allow(
    clippy::disallowed_methods,
    reason = "Git's own data, which for a worktree is outside the opened project"
)]
fn git_data(checkout: &Path) -> Option<PathBuf> {
    checkout.ancestors().find_map(|folder| {
        let git = folder.join(".git");
        let about = std::fs::metadata(&git).ok()?;
        if about.is_dir() {
            return Some(git);
        }
        let named = std::fs::read_to_string(&git).ok()?;
        Some(folder.join(named.strip_prefix("gitdir:")?.trim()))
    })
}

/// Notes that a chat's own computer writes into this checkout, or that the owner took it back. While it is noted, the
/// repository's hooks and cleanup script don't run from Misty: code from that computer could have changed them, and they
/// would run on this one. A folder without Git has neither.
#[allow(
    clippy::disallowed_methods,
    reason = "Git's own data, which for a worktree is outside the opened project"
)]
pub fn note_own_computer(checkout: &Path, writes: bool) -> Result<(), String> {
    let Some(note) = git_data(checkout).map(|data| data.join(OWN_COMPUTER)) else {
        return Ok(());
    };
    let done = if writes {
        std::fs::write(note, "")
    } else {
        match std::fs::remove_file(note) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            done => done,
        }
    };
    done.map_err(|error| format!("This folder's Git data couldn't be changed: {error}"))
}

/// Whether a chat's own computer wrote into this checkout and the owner hasn't taken it back.
#[allow(
    clippy::disallowed_methods,
    reason = "Git's own data, which for a worktree is outside the opened project"
)]
pub fn is_from_own_computer(checkout: &Path) -> bool {
    git_data(checkout).is_some_and(|data| data.join(OWN_COMPUTER).exists())
}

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

thread_local! {
    /// Checkouts whose lock this thread holds and shares with the actions it calls.
    static LENT: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    static TRUSTED: Cell<bool> = const { Cell::new(false) };
}

/// Runs `work` in a checkout the person already works in, where the programs its own settings
/// name may run, as they do when the person types the same Git command.
pub fn with_trusted_programs<T>(work: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            TRUSTED.set(self.0);
        }
    }
    let _restore = Restore(TRUSTED.replace(true));
    work()
}

static WRITING: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Default::default);

const LOCKED: &str = "A Git or pull request action is already running in this checkout. Wait for it to finish and review the latest changes.";

/// The one write lock for a checkout. Every Git writer in Misty holds it, in this program and in
/// `misty-agents`, so two actions never change the same checkout at once.
#[derive(Debug)]
pub struct CheckoutGuard {
    key: PathBuf,
    // The lock that other Misty programs see.
    file: Option<std::fs::File>,
    // Someone further up holds the lock and frees it.
    borrowed: bool,
}

impl CheckoutGuard {
    pub fn acquire(folder: &Path) -> Result<Self, String> {
        let path = folder.canonicalize().map_err(|err| err.to_string())?;
        // A linked worktree has a .git file. Nested folders of one checkout share its lock, and
        // separate worktrees can proceed.
        let key = path
            .ancestors()
            .find(|dir| dir.join(".git").exists())
            .unwrap_or(&path)
            .to_owned();
        if LENT.with_borrow(|lent| lent.contains(&key)) {
            return Ok(Self {
                key,
                file: None,
                borrowed: true,
            });
        }
        if !WRITING
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .insert(key.clone())
        {
            return Err(LOCKED.into());
        }
        // From here on, dropping the guard frees the key again.
        let mut guard = Self {
            key,
            file: None,
            borrowed: false,
        };
        if let Some(file) = admin_dir(&guard.key).and_then(|dir| lock_file(&dir)) {
            match file.try_lock() {
                Ok(()) => guard.file = Some(file),
                Err(std::fs::TryLockError::WouldBlock) => return Err(LOCKED.into()),
                // A disk without file locks still has the lock inside this program.
                Err(std::fs::TryLockError::Error(_)) => {}
            }
        }
        Ok(guard)
    }

    /// Waits for another action to finish instead of refusing. For work nobody has to review again.
    pub fn wait(folder: &Path, most: Duration) -> Result<Self, String> {
        let deadline = Instant::now() + most;
        loop {
            match Self::acquire(folder) {
                Err(why) if why == LOCKED && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                other => return other,
            }
        }
    }

    /// Lets the actions `work` calls on this thread run under this lock.
    pub fn share<T>(&self, work: impl FnOnce() -> T) -> T {
        struct Take;
        impl Drop for Take {
            fn drop(&mut self) {
                LENT.with_borrow_mut(|lent| lent.pop());
            }
        }
        LENT.with_borrow_mut(|lent| lent.push(self.key.clone()));
        let _take = Take;
        work()
    }
}

impl Drop for CheckoutGuard {
    fn drop(&mut self) {
        if self.borrowed {
            return;
        }
        // Unlock it by name. A program starting at this moment briefly shares the open file, and
        // only closing ours would leave the lock held until that program is up.
        if let Some(file) = &self.file {
            let _ = file.unlock();
        }
        WRITING
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .remove(&self.key);
    }
}

/// The checkout's own Git folder, read without starting Git.
fn admin_dir(checkout: &Path) -> Option<PathBuf> {
    let dot = checkout.join(".git");
    let dir = if dot.is_dir() {
        dot
    } else {
        let text = std::fs::read_to_string(&dot).ok()?;
        checkout.join(text.trim().strip_prefix("gitdir:")?.trim())
    };
    dir.join("HEAD").is_file().then_some(dir)
}

fn lock_file(admin: &Path) -> Option<std::fs::File> {
    std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(admin.join("misty-write.lock"))
        .ok()
}

fn missing_git_install_steps() -> &'static str {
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
    programs: Arc<Mutex<HashMap<PathBuf, Arc<RepoPrograms>>>>,
    isolated: bool,
}

/// Cleared as well for an isolated Git.
const ISOLATED: &[&str] = &[
    "GIT_TEMPLATE_DIR",
    "GIT_EXEC_PATH",
    "GIT_SSL_NO_VERIFY",
    "GIT_PROXY_COMMAND",
    "GIT_CONFIG_SYSTEM",
    "GIT_DEFAULT_HASH",
    "GIT_DEFAULT_REF_FORMAT",
    "GIT_ALLOW_PROTOCOL",
    "GH_REPO",
    "GH_DEBUG",
];

/// Programs that only this repository's own settings ask Git to run. The person's global settings
/// are trusted, and so are the standard Git LFS commands.
#[derive(Debug, Default)]
pub struct RepoPrograms {
    off: Vec<(String, String)>,
    /// Names of filters that would have changed what gets written.
    pub filters: Vec<String>,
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
    Failed {
        code: Option<i32>,
        stderr: String,
        stdout: String,
    },
}

impl Failure {
    pub fn stderr(&self) -> &str {
        match self {
            Self::Failed { stderr, .. } => stderr,
            _ => "",
        }
    }

    pub fn stdout(&self) -> &str {
        match self {
            Self::Failed { stdout, .. } => stdout,
            _ => "",
        }
    }

    pub fn exited_with(&self, wanted: i32) -> bool {
        matches!(self, Self::Failed { code: Some(code), .. } if *code == wanted)
    }

    /// Everything Git and the person's hooks said, for actions where that is the reason.
    pub fn detail(&self) -> String {
        let said = match (self.stderr().trim(), self.stdout().trim()) {
            ("", "") => return self.plain(None),
            ("", out) => out,
            (err, _) => err,
        };
        let count = said.chars().count();
        said.chars().skip(count.saturating_sub(4000)).collect()
    }

    /// A push also fails when the person's own hook or the remote's rules refuse it.
    pub fn push_error(&self, remote: &str) -> String {
        let plain = self.plain(Some(remote));
        let lower = self.stderr().to_ascii_lowercase();
        let known = ["stale info", "fetch first", "non-fast-forward"];
        if !known.iter().any(|sign| lower.contains(sign))
            && (lower.contains("remote rejected") || lower.contains("failed to push some refs"))
        {
            self.detail()
        } else {
            plain
        }
    }

    pub fn plain(&self, reaching: Option<&str>) -> String {
        match self {
            Self::Missing => format!("{NO_GIT} {}", missing_git_install_steps()),
            Self::TimedOut => "Git took too long. Try again.".into(),
            Self::Failed { stderr, stdout, .. } => plain_error(
                if stderr.trim().is_empty() {
                    stdout
                } else {
                    stderr
                },
                reaching,
            ),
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
    let named: Vec<&str> = stderr
        .lines()
        .filter_map(|line| line.strip_prefix('\t'))
        .map(str::trim)
        .collect();
    if lower.contains("would be overwritten by") && !named.is_empty() {
        let files = name_files(named);
        return if lower.contains("untracked working tree files") {
            format!("Move {files} first. Git would overwrite files it doesn't track.")
        } else {
            format!("Commit or stash your changes to {files} first.")
        };
    }
    if lower.contains("cannot rebase:") || lower.contains("cannot pull with rebase:") {
        return "Commit or stash your changes first.".into();
    }
    if lower.contains("stale info") {
        return "Someone else pushed to this branch since you last looked. Fetch and review it before pushing.".into();
    }
    if lower.contains("fetch first") || lower.contains("non-fast-forward") {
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
    person_remote: bool,
    repo_programs: bool,
}

impl Git {
    pub fn find() -> Result<Self, Failure> {
        Self::find_in(augmented_path())
    }

    /// Finds Git on a search path the caller already worked out.
    pub fn find_in(path_env: OsString) -> Result<Self, Failure> {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        // Windows also finds scripts called git, which can't take arguments safely.
        let name = if cfg!(windows) { "git.exe" } else { "git" };
        let program = which::which_in(name, Some(&path_env), &cwd).map_err(|_| Failure::Missing)?;
        Ok(Self {
            program,
            path_env,
            programs: Arc::default(),
            isolated: false,
        })
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    /// For a checkout Misty makes for itself. It takes no address rewrites, filters or sign-in
    /// helpers from the person's own settings.
    pub fn isolated(mut self) -> Self {
        self.isolated = true;
        self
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
            person_remote: false,
            repo_programs: false,
        }
    }

    /// What this repository's own settings would run, read once for each action.
    pub fn repo_programs(&self, dir: &Path) -> Arc<RepoPrograms> {
        if let Some(found) = self
            .programs
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .get(dir)
        {
            return found.clone();
        }
        let found = Arc::new(self.read_repo_programs(dir));
        self.programs
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .insert(dir.to_owned(), found.clone());
        found
    }

    fn read_repo_programs(&self, dir: &Path) -> RepoPrograms {
        const RUNS: &str = r"^(filter\..*\.(clean|smudge|process)|merge\..*\.driver|diff\..*\.(textconv|command))$";
        let read = |scope: &[&str]| -> Vec<(String, String)> {
            self.in_dir(dir)
                .with_repo_programs()
                .args(["config", "--includes", "-z"])
                .args(scope)
                .args(["--get-regexp", RUNS])
                .run()
                .map(|out| {
                    out.raw()
                        .split_terminator('\0')
                        .map(|entry| {
                            let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
                            (key.to_owned(), value.to_owned())
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut local = read(&["--local"]);
        local.extend(read(&["--worktree"]));
        if local.is_empty() {
            return RepoPrograms::default();
        }
        let mut trusted = read(&["--system"]);
        trusted.extend(read(&["--global"]));
        let mut found = RepoPrograms::default();
        let mut seen = HashSet::new();
        for (key, value) in local {
            if trusted.contains(&(key.clone(), value.clone()))
                || is_standard_lfs(&key, &value)
                || !seen.insert(key.clone())
            {
                continue;
            }
            let Some((name, what)) = key.rsplit_once('.') else {
                continue;
            };
            // Fall back to the person's own program of the same name, or to none.
            let own = trusted
                .iter()
                .rev()
                .find(|(other, _)| *other == key)
                .map(|(_, value)| value.as_str());
            match what {
                "driver" => found.off.push((
                    key.clone(),
                    own.unwrap_or("git merge-file -q --marker-size=%L %A %O %B")
                        .into(),
                )),
                "clean" | "smudge" | "process" => {
                    found.off.push((key.clone(), own.unwrap_or("").into()));
                    if own.is_none() {
                        found.off.push((format!("{name}.required"), "false".into()));
                    }
                    let filter = name.trim_start_matches("filter.").to_owned();
                    if !found.filters.contains(&filter) {
                        found.filters.push(filter);
                    }
                }
                _ => found.off.push((key.clone(), own.unwrap_or("").into())),
            }
        }
        found
    }
}

fn is_standard_lfs(key: &str, value: &str) -> bool {
    let words: Vec<&str> = value
        .split_whitespace()
        .filter(|word| !matches!(*word, "--" | "--skip" | "%f"))
        .collect();
    matches!(
        (key, words.as_slice()),
        ("filter.lfs.clean", ["git-lfs", "clean"])
            | ("filter.lfs.smudge", ["git-lfs", "smudge"])
            | ("filter.lfs.process", ["git-lfs", "filter-process"])
    )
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

    /// Talks to a remote the person set up, which may be a folder on this computer. Submodule
    /// addresses come from the repository instead, so they never get this.
    pub fn person_remote(mut self) -> Self {
        self.person_remote = true;
        self.network()
    }

    /// Runs the repository's hooks, except in a checkout that a chat's own computer writes into.
    pub fn with_hooks(mut self) -> Self {
        self.hooks = true;
        self.timeout = LONG;
        self
    }

    /// Lets the repository's own filters, merge drivers and text converters run. Only for actions
    /// the person starts in a checkout they already work in.
    pub fn with_repo_programs(mut self) -> Self {
        self.repo_programs = true;
        self
    }

    pub fn timeout(mut self, duration: Duration) -> Self {
        self.timeout = duration;
        self
    }

    fn wants_batch_ssh(&self) -> bool {
        if std::env::var_os("GIT_SSH_COMMAND").is_some() || std::env::var_os("GIT_SSH").is_some() {
            return false;
        }
        self.git
            .in_dir(&self.dir)
            .with_repo_programs()
            .args(["config", "--get", "core.sshCommand"])
            .run()
            .is_err()
    }

    fn command(&self) -> Command {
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
        cmd.env("LC_ALL", "C");
        cmd.env("LANGUAGE", "C");
        if self.git.isolated {
            for name in ISOLATED {
                cmd.env_remove(name);
            }
            cmd.env("GIT_CONFIG_GLOBAL", NULL_DEVICE)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_ATTR_NOSYSTEM", "1")
                .env("GH_PROMPT_DISABLED", "1");
        }
        if !self.person_remote {
            cmd.env("GIT_PROTOCOL_FROM_USER", "0");
        }
        if !self.network {
            cmd.env("GIT_OPTIONAL_LOCKS", "0");
        } else if self.git.isolated {
            cmd.env_remove("GIT_SSH").env("GIT_SSH_VARIANT", "ssh").env(
                "GIT_SSH_COMMAND",
                "ssh -F none -o BatchMode=yes -o StrictHostKeyChecking=yes -o UpdateHostKeys=no",
            );
        } else if self.wants_batch_ssh() {
            cmd.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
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
            if self.person_remote {
                "protocol.file.allow=user"
            } else {
                "protocol.file.allow=never"
            },
            "-c",
            "core.quotePath=false",
        ]);
        if !self.hooks || is_from_own_computer(&self.dir) {
            cmd.args(["-c", &format!("core.hooksPath={NULL_DEVICE}")]);
        }
        if !self.repo_programs {
            let programs = self.git.repo_programs(&self.dir);
            for (at, (key, value)) in programs.off.iter().enumerate() {
                // The environment form also covers names with "=" in them, and the plain form
                // covers versions of Git from before it.
                cmd.env(format!("GIT_CONFIG_KEY_{at}"), key);
                cmd.env(format!("GIT_CONFIG_VALUE_{at}"), value);
                if !key.contains('=') {
                    cmd.args(["-c", &format!("{key}={value}")]);
                }
            }
            if !programs.off.is_empty() {
                cmd.env("GIT_CONFIG_COUNT", programs.off.len().to_string());
            }
        }
        cmd.args(&self.args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd
    }

    pub fn ok(self) -> bool {
        self.run().is_ok()
    }

    pub fn run(self) -> Result<Output, Failure> {
        let mut cmd = self.command();
        cmd.stdin(if self.input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                Failure::Missing
            } else {
                failed(None, err.to_string())
            }
        })?;
        if let (Some(bytes), Some(mut stdin)) = (self.input, child.stdin.take()) {
            // Git can answer before it has read everything, so write from another thread.
            std::thread::spawn(move || {
                let _ = stdin.write_all(&bytes);
            });
        }
        drain_with_timeout(&mut child, self.timeout)
    }
}

fn failed(code: Option<i32>, stderr: String) -> Failure {
    Failure::Failed {
        code,
        stderr,
        stdout: String::new(),
    }
}

/// Collects one stream as it arrives.
struct Drain {
    bytes: Arc<Mutex<Vec<u8>>>,
    reader: std::thread::JoinHandle<()>,
}

impl Drain {
    fn start(source: Option<impl Read + Send + 'static>) -> Self {
        let bytes: Arc<Mutex<Vec<u8>>> = Arc::default();
        let sink = bytes.clone();
        let reader = std::thread::spawn(move || {
            let Some(mut source) = source else { return };
            let mut chunk = [0u8; 64 * 1024];
            while let Ok(count) = source.read(&mut chunk) {
                if count == 0 {
                    break;
                }
                sink.lock()
                    .unwrap_or_else(|err| err.into_inner())
                    .extend_from_slice(&chunk[..count]);
            }
        });
        Self { bytes, reader }
    }

    /// Everything read. A helper Git left behind can hold the stream open, so stop once nothing
    /// more has arrived for two seconds.
    fn finish(self) -> Vec<u8> {
        let size = || {
            self.bytes
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .len()
        };
        let mut last = (size(), Instant::now());
        while !self.reader.is_finished() {
            std::thread::sleep(Duration::from_millis(2));
            let now = size();
            if now != last.0 {
                last = (now, Instant::now());
            } else if last.1.elapsed() > Duration::from_secs(2) {
                break;
            }
        }
        std::mem::take(&mut *self.bytes.lock().unwrap_or_else(|err| err.into_inner()))
    }
}

fn drain_with_timeout(child: &mut Child, timeout: Duration) -> Result<Output, Failure> {
    let stdout = Drain::start(child.stdout.take());
    let stderr = Drain::start(child.stderr.take());
    let deadline = Instant::now() + timeout;
    let mut pause = Duration::from_millis(1);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Failure::TimedOut);
                }
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(15));
            }
            Err(err) => return Err(failed(None, err.to_string())),
        }
    };
    let stdout = stdout.finish();
    let stderr = stderr.finish();
    if status.success() {
        Ok(Output { stdout })
    } else {
        Err(Failure::Failed {
            code: status.code(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
        })
    }
}

/// One checkout, opened for one action.
pub struct Repo {
    pub git: Git,
    /// The repository's top folder. Every path Git reports starts here.
    pub top: PathBuf,
    /// Where the opened folder sits inside the repository, such as `app/`, or empty.
    pub prefix: String,
    pub git_dir: PathBuf,
    /// The programs its own settings name may run.
    trusted: bool,
    _guard: Option<CheckoutGuard>,
}

impl Repo {
    /// Opens a checkout to look at it.
    pub fn read(root: &Path) -> Result<Self, String> {
        let git = Git::find().map_err(|e| e.plain(None))?;
        let out = git
            .in_dir(root)
            .with_repo_programs()
            .args([
                "rev-parse",
                "--absolute-git-dir",
                "--show-prefix",
                "--show-toplevel",
            ])
            .run()
            .map_err(|e| e.plain(None))?
            .raw();
        let mut lines = out.lines();
        let git_dir = PathBuf::from(lines.next().unwrap_or_default());
        let prefix = lines.next().unwrap_or_default().to_owned();
        let top = lines.next().map_or_else(|| root.to_owned(), PathBuf::from);
        Ok(Self {
            git,
            top,
            prefix,
            git_dir,
            trusted: TRUSTED.get(),
            _guard: None,
        })
    }

    /// Opens a checkout to change its branches, tags, remotes or stash list.
    pub fn write(root: &Path) -> Result<Self, String> {
        let guard = CheckoutGuard::acquire(root)?;
        let mut repo = Self::read(root)?;
        repo._guard = Some(guard);
        Ok(repo)
    }

    /// Opens a checkout to change its files. Refuses when the repository's own settings filter
    /// file contents, because skipping that filter could write or commit the wrong bytes.
    pub fn write_files(root: &Path) -> Result<Self, String> {
        let repo = Self::write(root)?;
        if repo.trusted {
            return Ok(repo);
        }
        let programs = repo.git.repo_programs(&repo.top);
        if let Some(name) = programs.filters.first() {
            return Err(format!(
                "This repository runs its own program on files (the “{name}” filter). Use Terminal, or add the filter to your own Git settings to trust it."
            ));
        }
        Ok(repo)
    }

    pub fn run(&self) -> Run<'_> {
        let run = self.git.in_dir(&self.top);
        if self.trusted {
            run.with_repo_programs()
        } else {
            run
        }
    }

    /// The trimmed answer, or nothing when Git has none.
    pub fn ask<A: AsRef<OsStr>>(&self, args: impl IntoIterator<Item = A>) -> Option<String> {
        self.run()
            .args(args)
            .run()
            .ok()
            .map(|out| out.text())
            .filter(|text| !text.is_empty())
    }

    pub fn oid(&self, rev: &str) -> Option<String> {
        self.ask(["rev-parse", "--verify", "--quiet", rev])
    }

    pub fn head(&self) -> Option<String> {
        self.oid("HEAD")
    }

    pub fn branch(&self) -> Option<String> {
        self.ask(["symbolic-ref", "--quiet", "--short", "HEAD"])
    }

    /// Files with unresolved conflicts, from the top folder.
    pub fn conflicts(&self) -> Vec<String> {
        self.run()
            .args(["diff", "--name-only", "--diff-filter=U", "-z"])
            .run()
            .map(|out| nul_list(&out.raw()))
            .unwrap_or_default()
    }

    pub fn has(&self, marker: &str) -> bool {
        self.git_dir.join(marker).exists()
    }

    /// The action Git is in the middle of, in words for the person.
    pub fn unfinished(&self) -> Option<&'static str> {
        if self.has("rebase-merge") || self.has("rebase-apply") {
            Some("rebase")
        } else if self.has("MERGE_HEAD") {
            Some("merge")
        } else if self.has("CHERRY_PICK_HEAD") {
            Some("cherry-pick")
        } else if self.has("REVERT_HEAD") {
            Some("revert")
        } else {
            None
        }
    }

    pub fn ensure_idle(&self) -> Result<(), String> {
        match self.unfinished() {
            Some(what) => Err(format!("Finish or stop the {what} in progress first.")),
            None => Ok(()),
        }
    }
}

/// "a.txt, b.txt and 3 more"
pub(crate) fn name_files<'a>(paths: impl IntoIterator<Item = &'a str>) -> String {
    let paths: Vec<&str> = paths.into_iter().collect();
    match paths.len() {
        0..=3 => paths.join(", "),
        count => format!("{} and {} more", paths[..3].join(", "), count - 3),
    }
}

pub(crate) fn nul_list(raw: &str) -> Vec<String> {
    raw.split('\0')
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}
