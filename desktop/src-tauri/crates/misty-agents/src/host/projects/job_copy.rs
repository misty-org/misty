//! The clean copy of a project that one Bot job works in, and Misty's own record of what changed in it.
//!
//! A command the Bot runs may change everything in the copy, the copy's `.git` too, and Git starts whatever programs a
//! repository's settings name. So Misty never asks the copy's own Git what changed and never pushes from it. It keeps a
//! second Git folder beside the copy, made before the first command ran and closed to every command, and reads the
//! copy's files against that one, inside the same lock as the commands. What the owner sees is what is pushed.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard};

use misty_core::files::sandbox::command_lock::{
    detect_platform, run_locked_command_until, CommandLockConfig, CommandLockPlatform,
};

use crate::host::projects::code_work::{git_cmd, strip_url_credentials, CodeWorkError};

/// Misty's own Git folder for a copy. Nothing the Bot does can change it.
const GIT: &str = ".job_git";
/// Where Git writes what it read from the copy.
const GIT_SPACE: &str = ".job_git_space";
/// The home folder of the commands.
const HOME: &str = "home";
/// Where commands run when the job has no copy of a project.
const WORK: &str = "work";
/// Extra branches the Bot opens side by side, inside its copy.
pub(crate) const WORKTREES: &str = ".worktrees";

const GIT_SECS: u64 = 180;
const MOST_CHECKED_BYTES: usize = 64 * 1024 * 1024;
const MOST_MESSAGE_BYTES: usize = 4096;

#[cfg(windows)]
const NOTHING: &str = "NUL";
#[cfg(not(windows))]
const NOTHING: &str = "/dev/null";

/// Whether a name in a job's folder is Misty's own, which no tool opens.
pub(crate) fn is_mistys_own(name: &str) -> bool {
    [GIT, GIT_SPACE, ".cli_config"]
        .iter()
        .any(|own| name.eq_ignore_ascii_case(own))
}

pub(crate) struct JobCopy {
    repo: PathBuf,
}

/// What Git said, for a command that ran inside the lock.
pub(crate) struct Said {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

fn failed(error: impl std::fmt::Display) -> CodeWorkError {
    CodeWorkError::GitFailed(error.to_string())
}

fn io(error: impl std::fmt::Display) -> CodeWorkError {
    CodeWorkError::Io(error.to_string())
}

fn words(output: &Output) -> Result<String, CodeWorkError> {
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(failed(String::from_utf8_lossy(&output.stderr).trim()))
    }
}

/// One question about a copy at a time: Git allows one writer of an index.
fn turn_for(repo: &Path) -> MutexGuard<'static, ()> {
    static TURNS: [Mutex<()>; 16] = [const { Mutex::new(()) }; 16];
    let at = repo
        .as_os_str()
        .as_encoded_bytes()
        .iter()
        .fold(0_usize, |sum, byte| {
            sum.wrapping_mul(31).wrapping_add(usize::from(*byte))
        });
    TURNS[at % TURNS.len()]
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn copy_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for item in std::fs::read_dir(from)? {
        let item = item?;
        let (kind, to) = (item.file_type()?, to.join(item.file_name()));
        if kind.is_dir() {
            copy_folder(&item.path(), &to)?;
        } else if kind.is_file() {
            std::fs::copy(item.path(), to)?;
        }
    }
    Ok(())
}

/// The folder that a job's commands run in: its copy of a project, or an empty one of its own.
pub(crate) fn command_root(job_folder: &Path) -> Result<PathBuf, CodeWorkError> {
    let repo = job_folder.join("repo");
    if repo.is_dir() {
        return Ok(repo);
    }
    let work = job_folder.join(WORK);
    std::fs::create_dir_all(&work).map_err(io)?;
    Ok(work)
}

/// The home folder that goes with it. It is beside the root, where no command can put a link in its place.
pub(crate) fn command_home(root: &Path) -> Result<PathBuf, CodeWorkError> {
    let home = root.with_file_name(HOME);
    std::fs::create_dir_all(&home).map_err(io)?;
    Ok(home)
}

/// Runs a program in the lock, or as it is where there is no lock: there no command of a Bot ever ran either.
fn held(
    root: &Path,
    home: &Path,
    readable: Vec<PathBuf>,
    env: Vec<(String, String)>,
    args: &[&str],
) -> Result<Said, CodeWorkError> {
    if matches!(
        detect_platform(false),
        CommandLockPlatform::Unsupported | CommandLockPlatform::WindowsTrial
    ) {
        let output = git_cmd()
            .args(args)
            .current_dir(root)
            .env("GIT_CONFIG_GLOBAL", NOTHING)
            .envs(env)
            .output()
            .map_err(failed)?;
        return Ok(Said {
            ok: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    let config = CommandLockConfig {
        project_copy_root: root.to_path_buf(),
        work_dir: None,
        scratch_dir: home.to_path_buf(),
        env,
        readonly_caches: readable,
        allowed_network_hosts: Vec::new(),
        allow_network: false,
        timeout_secs: GIT_SECS,
        trial_enabled: false,
    };
    let mut all: Vec<String> = [
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "advice.addEmbeddedRepo=false",
        "-c",
        "core.bigFileThreshold=20m",
    ]
    .map(str::to_owned)
    .to_vec();
    all.extend(args.iter().map(|arg| (*arg).to_owned()));
    let ran =
        run_locked_command_until("git", &all, &config, &AtomicBool::new(false)).map_err(io)?;
    if let Some(why) = ran.cannot_run_here_reason {
        return Err(CodeWorkError::CannotRunHere(why));
    }
    if ran.timed_out {
        return Err(failed("Git took too long with this copy."));
    }
    Ok(Said {
        ok: ran.exit_code == 0,
        stdout: ran.stdout,
        stderr: ran.stderr,
    })
}

impl JobCopy {
    pub(crate) fn of(repo: &Path) -> Self {
        Self {
            repo: repo.to_path_buf(),
        }
    }

    fn git(&self) -> PathBuf {
        self.repo.with_file_name(GIT)
    }

    fn space(&self) -> PathBuf {
        self.repo.with_file_name(GIT_SPACE)
    }

    pub(crate) fn is_there(&self) -> bool {
        self.repo.is_dir() && self.git().is_dir()
    }

    /// Removes the copy with everything Misty knows about it.
    pub(crate) fn remove(repo: &Path) -> std::io::Result<()> {
        let copy = Self::of(repo);
        for folder in [repo.to_path_buf(), copy.git(), copy.space()] {
            match std::fs::remove_dir_all(&folder) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        Ok(())
    }

    /// Sets aside Misty's own Git folder. This comes before the first command, while the copy is still as it was cloned.
    pub(crate) fn keep(&self) -> Result<(), CodeWorkError> {
        let (own, theirs, space) = (self.git(), self.repo.join(".git"), self.space());
        copy_folder(&theirs, &own).map_err(io)?;
        for git in [&own, &theirs] {
            std::fs::create_dir_all(git.join("info")).map_err(io)?;
            std::fs::write(git.join("info/exclude"), format!("/{WORKTREES}/\n")).map_err(io)?;
        }
        std::fs::create_dir_all(space.join("objects")).map_err(io)?;
        std::fs::create_dir_all(own.join("objects/info")).map_err(io)?;
        std::fs::write(
            own.join("objects/info/alternates"),
            format!("{}\n", space.join("objects").display()),
        )
        .map_err(io)?;
        // Git would ask another repository in the copy about itself, by that one's own settings.
        let listed = words(
            &self
                .own(&["ls-files", "-s", "-z"])
                .output()
                .map_err(failed)?,
        )?;
        let within: Vec<&str> = listed
            .split('\0')
            .filter_map(|line| line.strip_prefix("160000 ")?.split_once('\t'))
            .map(|(_, path)| path)
            .collect();
        if !within.is_empty() {
            let mut skip = self.own(&["update-index", "--skip-worktree", "--"]);
            words(&skip.args(within).output().map_err(failed)?)?;
        }
        std::fs::copy(own.join("index"), space.join("index")).map_err(io)?;
        Ok(())
    }

    /// Git on Misty's own folder. It never looks at the copy's files.
    fn own(&self, args: &[&str]) -> Command {
        let mut git = git_cmd();
        git.env("GIT_DIR", self.git())
            .current_dir(self.space())
            .args(args);
        git
    }

    fn head(&self) -> Result<String, CodeWorkError> {
        words(&self.own(&["rev-parse", "HEAD"]).output().map_err(failed)?)
    }

    /// Runs the copy's own Git inside the lock, as the Bot itself could.
    pub(crate) fn theirs(&self, args: &[&str]) -> Result<Said, CodeWorkError> {
        held(
            &self.repo,
            &command_home(&self.repo)?,
            Vec::new(),
            Vec::new(),
            args,
        )
    }

    /// Files that belong to the project although one of its own rules says to ignore them. A Bot's own computer gets
    /// everything that isn't ignored, and these too.
    pub(crate) fn kept_though_ignored(&self) -> Result<Vec<String>, CodeWorkError> {
        let _turn = turn_for(&self.repo);
        let at = |path: PathBuf| path.to_string_lossy().into_owned();
        let env = [
            ("GIT_DIR", at(self.git())),
            ("GIT_WORK_TREE", at(self.repo.clone())),
            ("GIT_INDEX_FILE", at(self.space().join("index"))),
        ]
        .map(|(name, value)| (name.to_owned(), value))
        .to_vec();
        let said = held(
            &self.repo,
            &self.space(),
            vec![self.git()],
            env,
            &[
                "ls-files",
                "--cached",
                "--ignored",
                "--exclude-standard",
                "-z",
            ],
        )?;
        if !said.ok {
            return Err(failed(said.stderr.trim()));
        }
        Ok(said
            .stdout
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_owned)
            .collect())
    }

    /// Everything the copy holds now, as one tree in Misty's own Git folder.
    fn tree(&self) -> Result<String, CodeWorkError> {
        let _turn = turn_for(&self.repo);
        let (own, space) = (self.git(), self.space());
        let at = |path: PathBuf| path.to_string_lossy().into_owned();
        let env: Vec<(String, String)> = [
            ("GIT_DIR", at(own.clone())),
            ("GIT_WORK_TREE", at(self.repo.clone())),
            ("GIT_INDEX_FILE", at(space.join("index"))),
            ("GIT_OBJECT_DIRECTORY", at(space.join("objects"))),
            ("GIT_ALTERNATE_OBJECT_DIRECTORIES", at(own.join("objects"))),
        ]
        .map(|(name, value)| (name.to_owned(), value))
        .to_vec();
        // A command that was killed can leave this behind.
        let _ = std::fs::remove_file(space.join("index.lock"));
        // One file Git can't read doesn't hide the others.
        let added = held(
            &self.repo,
            &space,
            vec![own.clone()],
            env.clone(),
            &["add", "-A", "--ignore-errors", "--", "."],
        )?;
        let tree = held(&self.repo, &space, vec![own], env, &["write-tree"])?;
        let _ = std::fs::remove_file(space.join("objects/info/alternates"));
        let name = tree.stdout.trim();
        let is_name = name.len() >= 40 && name.bytes().all(|byte| byte.is_ascii_hexdigit());
        if !tree.ok || !is_name {
            let why = if tree.stderr.trim().is_empty() {
                added.stderr
            } else {
                tree.stderr
            };
            return Err(failed(format!(
                "Misty couldn't read this copy: {}",
                why.trim()
            )));
        }
        Ok(name.to_owned())
    }

    /// The commit Misty made of the copy, when it made one.
    pub(crate) fn commit_of(&self, base: &str) -> String {
        self.head()
            .ok()
            .filter(|head| head != base)
            .unwrap_or_default()
    }

    /// What `git diff` says between the commit a job started from and the copy as it is now, and whether more is left.
    fn compare(
        &self,
        tree: &str,
        base: &str,
        options: &[&str],
        most: usize,
    ) -> Result<(Vec<u8>, bool), CodeWorkError> {
        let mut git = git_cmd();
        git.args(["-c", "core.bigFileThreshold=20m"])
            .env("GIT_DIR", self.git())
            .env("GIT_CONFIG_GLOBAL", NOTHING)
            .current_dir(self.space())
            .args(["diff", "--no-ext-diff", "--no-textconv", "-M"])
            .args(options)
            .args([base, tree, "--"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = git.spawn().map_err(failed)?;
        let mut said = Vec::new();
        if let Some(out) = child.stdout.take() {
            out.take(most as u64 + 1)
                .read_to_end(&mut said)
                .map_err(io)?;
        }
        let more = said.len() > most;
        if more {
            let _ = child.kill();
        }
        let ended = child.wait().map_err(failed)?;
        if !more && !ended.success() {
            return Err(failed(
                "Misty couldn't compare this copy with what it started from.",
            ));
        }
        said.truncate(most);
        Ok((said, more))
    }

    /// The names, the counts and the text of everything that changed since `base`.
    pub(crate) fn changes(&self, base: &str, most: usize) -> Result<Changes, CodeWorkError> {
        let tree = self.tree()?;
        let (patch, cut) = self.compare(&tree, base, &[], most)?;
        Ok(Changes {
            names: self
                .compare(&tree, base, &["--name-status", "-z"], MOST_CHECKED_BYTES)?
                .0,
            counts: self
                .compare(&tree, base, &["--numstat", "-z"], MOST_CHECKED_BYTES)?
                .0,
            patch: String::from_utf8_lossy(&patch).into_owned(),
            cut,
            tree,
        })
    }

    /// A few lines about what changed since `base`, the way `git diff --stat` says it.
    pub(crate) fn stat(&self, base: &str) -> Result<String, CodeWorkError> {
        let tree = self.tree()?;
        let (said, _) = self.compare(&tree, base, &["--stat=100,80,40"], 16 * 1024)?;
        Ok(String::from_utf8_lossy(&said).trim().to_owned())
    }

    /// The commit the copy stands on now in Misty's own Git folder, for a job whose notes are gone.
    pub(crate) fn started_at(&self) -> Result<String, CodeWorkError> {
        self.head()
    }

    /// What the Bot wrote in its own commits since the last time.
    fn said_in_commits(&self, base: &str) -> Vec<String> {
        let kept = self.git().join("misty-last");
        let since = std::fs::read_to_string(&kept).unwrap_or_else(|_| base.to_owned());
        let range = format!("{}..HEAD", since.trim());
        let told = self.theirs(&[
            "log",
            "--reverse",
            "--max-count=50",
            "--format=%B%x00",
            &range,
        ]);
        if let Ok(now) = self.theirs(&["rev-parse", "HEAD"]) {
            let now = now.stdout.trim().to_owned();
            if now.len() >= 40 && now.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                let _ = std::fs::write(kept, now);
            }
        }
        told.map(|said| {
            said.stdout
                .split('\0')
                .map(|message| message.trim().to_owned())
                .filter(|message| !message.is_empty())
                .collect()
        })
        .unwrap_or_default()
    }

    /// Makes one commit of everything that changed, in Misty's own Git folder, unless it holds a secret.
    /// With `seen`, only when the copy still holds that tree: something the Bot started may have gone on changing it.
    pub(crate) fn commit(
        &self,
        base: &str,
        title: Option<&str>,
        seen: Option<&str>,
    ) -> Result<String, CodeWorkError> {
        let tree = self.tree()?;
        if seen.is_some_and(|seen| seen != tree) {
            return Err(CodeWorkError::InvalidArgs(
                "The Bot's copy changed after you looked at it. Look at the change again, then push it.".into(),
            ));
        }
        let parent = self.head()?;
        let before = words(
            &self
                .own(&["rev-parse", &format!("{parent}^{{tree}}")])
                .output()
                .map_err(failed)?,
        )?;
        if before == tree {
            if parent == base {
                return Err(CodeWorkError::InvalidArgs(
                    "Nothing has changed in this copy, so there is nothing to push.".into(),
                ));
            }
            return Ok(parent);
        }
        let (names, _) = self.compare(&tree, base, &["--name-only", "-z"], MOST_CHECKED_BYTES)?;
        let (patch, cut) = self.compare(&tree, base, &[], MOST_CHECKED_BYTES)?;
        if cut {
            return Err(failed(
                "This change is too large for Misty to check for secrets.",
            ));
        }
        let names: Vec<String> = names
            .split(|byte| *byte == 0)
            .filter(|name| !name.is_empty())
            .map(|name| String::from_utf8_lossy(name).into_owned())
            .collect();
        let leaks = misty_core::project::shared_workspace::secrets::found(
            &names,
            &String::from_utf8_lossy(&patch),
        );
        if !leaks.is_empty() {
            return Err(failed(format!(
                "Refusing to commit because possible secrets were detected: {}",
                leaks.join(", ")
            )));
        }
        let message = commit_message(title, &self.said_in_commits(base));
        let made = words(
            &self
                .own(&["commit-tree", &tree, "-p", &parent, "-m", &message])
                .env("GIT_AUTHOR_NAME", "Misty Bot")
                .env("GIT_AUTHOR_EMAIL", "bot@misty.local")
                .env("GIT_COMMITTER_NAME", "Misty Bot")
                .env("GIT_COMMITTER_EMAIL", "bot@misty.local")
                .output()
                .map_err(failed)?,
        )?;
        words(
            &self
                .own(&["update-ref", "HEAD", &made])
                .output()
                .map_err(failed)?,
        )?;
        Ok(made)
    }

    /// Pushes a commit of Misty's own Git folder to where the owner's project is pushed, with the owner's own sign-in.
    /// It never forces. The caller checked the branch.
    pub(crate) fn push(
        &self,
        source: &Path,
        commit: &str,
        branch: &str,
    ) -> Result<Output, CodeWorkError> {
        let Some(remote) = pushed_to(source) else {
            return Err(CodeWorkError::InvalidArgs(
                "This project isn't connected to a remote, so there is nowhere to push it. The change stays on this computer."
                    .into(),
            ));
        };
        let mut push = git_cmd();
        let output = push
            .arg("-C")
            .arg(source)
            .env("GIT_DIR", self.git())
            .args(["push", &remote, &format!("{commit}:refs/heads/{branch}")])
            .output()
            .map_err(failed)?;
        if output.status.success() {
            return Ok(output);
        }
        let said = [&output.stderr, &output.stdout]
            .map(|bytes| String::from_utf8_lossy(bytes).trim().to_owned())
            .into_iter()
            .find(|said| !said.is_empty())
            .unwrap_or_default();
        Err(failed(format!(
            "git push failed: {}",
            said.replace(&remote, &strip_url_credentials(&remote))
        )))
    }
}

pub(crate) struct Changes {
    /// Names everything the copy holds.
    pub tree: String,
    pub names: Vec<u8>,
    pub counts: Vec<u8>,
    pub patch: String,
    pub cut: bool,
}

/// Where the owner's project is pushed.
pub(crate) fn pushed_to(source: &Path) -> Option<String> {
    git_cmd()
        .arg("-C")
        .arg(source)
        .args(["remote", "get-url", "--push", "origin"])
        .output()
        .ok()
        .and_then(|output| words(&output).ok())
        .filter(|url| !url.is_empty())
}

fn commit_message(title: Option<&str>, said: &[String]) -> String {
    let title = title.map(str::trim).filter(|title| !title.is_empty());
    let first_line = |message: &String| message.lines().next().unwrap_or_default().to_owned();
    let mut message = match (title, said) {
        (Some(title), []) => title.to_owned(),
        (None, []) => "Bot changes".to_owned(),
        (None, [only]) => only.clone(),
        (title, many) => {
            let title = title.map_or_else(|| first_line(&many[0]), str::to_owned);
            let lines: Vec<String> = many
                .iter()
                .map(|message| format!("- {}", first_line(message)))
                .collect();
            format!("{title}\n\n{}", lines.join("\n"))
        }
    };
    let mut end = MOST_MESSAGE_BYTES.min(message.len());
    while !message.is_char_boundary(end) {
        end -= 1;
    }
    message.truncate(end);
    message
}

#[cfg(test)]
#[path = "job_copy_tests.rs"]
mod tests;
