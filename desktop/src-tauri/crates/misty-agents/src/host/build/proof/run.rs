//! Runs a check for real and finds out whether the code changed since.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use misty_core::files::fs;
use misty_core::project::git::Repo;
use misty_core::project::search_path::search_path;
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt as _};
use tokio::sync::watch;

pub(super) const MOST_OUTPUT: usize = 200 * 1024;
/// How long a program a check left running may still hold its output open.
const LEFT_OPEN: Duration = Duration::from_secs(2);
const FINGERPRINT_TIME: Duration = Duration::from_secs(60);
const MOST_FILES: usize = 50_000;

/// What a folder holds.
#[derive(Clone, Debug, Default)]
pub(super) struct Code {
    pub commit: String,
    /// The same for the same files, whether they are committed or not. Empty when it couldn't be found out, and then no
    /// check counts as fitting.
    pub tree: String,
    pub changed_files: bool,
}

/// Names what a folder holds right now. The repository itself is left as it is: Git writes into a folder of its own.
pub(super) fn code_in(folder: &Path) -> Code {
    let Ok(repo) = Repo::read(folder) else {
        return Code {
            tree: plain_folder(folder).unwrap_or_default(),
            ..Code::default()
        };
    };
    let commit = repo.head().unwrap_or_default();
    let tree = tree_of(&repo).unwrap_or_default();
    let committed = repo.oid("HEAD^{tree}").unwrap_or_default();
    Code {
        changed_files: tree != committed,
        commit,
        tree,
    }
}

fn tree_of(repo: &Repo) -> Option<String> {
    // Misty opens only its own names in the temporary folder.
    let place = tempfile::Builder::new()
        .prefix("misty-proof-")
        .tempdir()
        .ok()?;
    let index = place.path().join("index");
    let objects = place.path().join("objects");
    fs::create_dir(&objects).ok()?;
    // The copy brings along what Git knows about unchanged files, so they aren't read again.
    let own = repo.git_dir.join("index");
    if fs::exists(&own) {
        fs::copy(&own, &index).ok()?;
    }
    let known = repo.ask([
        "rev-parse",
        "--path-format=absolute",
        "--git-path",
        "objects",
    ])?;
    let run = || {
        repo.run()
            .timeout(FINGERPRINT_TIME)
            .env("GIT_INDEX_FILE", &index)
            .env("GIT_OBJECT_DIRECTORY", &objects)
            .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", &known)
    };
    if !run().args(["add", "-A"]).ok() {
        return None;
    }
    run()
        .arg("write-tree")
        .run()
        .ok()
        .map(|out| out.text())
        .filter(|tree| !tree.is_empty())
}

/// For a folder without Git: the names, sizes and times of its files.
fn plain_folder(folder: &Path) -> Option<String> {
    const LEFT_OUT: &[&str] = &[
        "node_modules",
        "target",
        "dist",
        "build",
        "coverage",
        "__pycache__",
    ];
    let mut found: Vec<String> = Vec::new();
    let mut open: Vec<PathBuf> = vec![folder.to_owned()];
    while let Some(dir) = open.pop() {
        for entry in fs::read_dir(&dir).ok()? {
            let entry = entry.ok()?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || LEFT_OUT.contains(&name.as_str()) {
                continue;
            }
            let meta = fs::symlink_metadata(entry.path()).ok()?;
            if meta.is_dir() {
                open.push(entry.path());
                continue;
            }
            let time = meta
                .modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_nanos();
            found.push(format!(
                "{}\0{}\0{time}",
                entry.path().display(),
                meta.len()
            ));
            if found.len() > MOST_FILES {
                return None;
            }
        }
    }
    found.sort();
    let mut hash = Sha256::new();
    for line in found {
        hash.update((line.len() as u64).to_be_bytes());
        hash.update(line.as_bytes());
    }
    Some(hex::encode(hash.finalize()))
}

#[derive(Debug)]
pub(super) struct Ran {
    /// `passed`, `failed`, `timed_out` or `stopped`.
    pub state: &'static str,
    pub exit_code: Option<i32>,
    pub output: String,
    pub cut: bool,
}

/// The newest part of what a command printed.
#[derive(Default)]
struct Printed {
    bytes: Vec<u8>,
    cut: bool,
}

impl Printed {
    fn add(&mut self, more: &[u8]) {
        self.bytes.extend_from_slice(more);
        if self.bytes.len() > MOST_OUTPUT * 2 {
            let start = self.bytes.len() - MOST_OUTPUT;
            self.bytes.drain(..start);
            self.cut = true;
        }
    }

    fn take(&mut self) -> (String, bool) {
        let bytes = std::mem::take(&mut self.bytes);
        let start = bytes.len().saturating_sub(MOST_OUTPUT);
        (
            String::from_utf8_lossy(&bytes[start..]).into_owned(),
            self.cut || start > 0,
        )
    }
}

async fn collect(mut from: impl AsyncRead + Unpin, into: Arc<Mutex<Printed>>) {
    let mut chunk = vec![0_u8; 16 * 1024];
    while let Ok(count) = from.read(&mut chunk).await {
        if count == 0 {
            break;
        }
        into.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .add(&chunk[..count]);
    }
}

/// Ends the command with everything it started, also when the call that waits for it is given up.
struct Group(Option<u32>);

impl Group {
    fn end(&self) {
        #[cfg(unix)]
        if let Some(group) = self.0.and_then(|id| i32::try_from(id).ok()) {
            // SAFETY: the command leads a group of its own, and this only signals that group.
            unsafe {
                libc::kill(-group, libc::SIGKILL);
            }
        }
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.end();
    }
}

pub(super) async fn told_to_stop(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|stop| *stop).await;
}

/// Runs a command in the chat's folder and waits for it. Nothing is put between the words of `argv` and the program.
pub(super) async fn run(
    argv: &[String],
    cwd: &Path,
    limit: Duration,
    mut stop: watch::Receiver<bool>,
) -> Result<Ran, String> {
    let (program, args) = argv.split_first().ok_or("Name the command to run.")?;
    let mut command = tokio::process::Command::new(program);
    command
        .args(args)
        .current_dir(cwd)
        .env("PATH", search_path())
        // Test runners that watch for changes end by themselves with this, and none waits for an answer.
        .env("CI", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("MISTY_") {
            command.env_remove(name);
        }
    }
    #[cfg(unix)]
    command.process_group(0);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("{program} couldn't be started: {error}"))?;
    let group = Group(child.id());
    let printed = Arc::new(Mutex::new(Printed::default()));
    let mut readers = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        readers.push(tokio::spawn(collect(stdout, printed.clone())));
    }
    if let Some(stderr) = child.stderr.take() {
        readers.push(tokio::spawn(collect(stderr, printed.clone())));
    }
    let ended = tokio::select! {
        status = child.wait() => Some(status.map_err(|error| error.to_string())?),
        () = tokio::time::sleep(limit) => None,
        () = told_to_stop(&mut stop) => {
            group.end();
            drop(child.kill().await);
            return Ok(finish("stopped", None, &printed));
        }
    };
    let Some(status) = ended else {
        group.end();
        drop(child.kill().await);
        return Ok(finish("timed_out", None, &printed));
    };
    let until = Instant::now() + LEFT_OPEN;
    for reader in readers {
        let left = until.saturating_duration_since(Instant::now());
        let stop_reading = reader.abort_handle();
        if tokio::time::timeout(left, reader).await.is_err() {
            stop_reading.abort();
        }
    }
    let state = if status.success() { "passed" } else { "failed" };
    Ok(finish(state, status.code(), &printed))
}

fn finish(state: &'static str, exit_code: Option<i32>, printed: &Mutex<Printed>) -> Ran {
    let (output, cut) = printed
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    Ran {
        state,
        exit_code,
        output,
        cut,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[tokio::test]
    async fn a_result_is_what_the_command_really_did() {
        let place = tempfile::tempdir().unwrap();
        let (_stop, stopped) = watch::channel(false);
        let run_it = |argv: &[&str], limit| {
            let argv: Vec<String> = argv.iter().map(|word| (*word).to_owned()).collect();
            let (place, stopped) = (place.path().to_owned(), stopped.clone());
            async move { run(&argv, &place, limit, stopped).await }
        };
        let good = run_it(&["echo", "a b", "$HOME"], Duration::from_secs(10))
            .await
            .unwrap();
        assert_eq!(
            (good.state, good.output.as_str()),
            ("passed", "a b $HOME\n")
        );
        let bad = run_it(&["false"], Duration::from_secs(10)).await.unwrap();
        assert_eq!((bad.state, bad.exit_code), ("failed", Some(1)));
        let long = run_it(&["sleep", "30"], Duration::from_millis(200))
            .await
            .unwrap();
        assert_eq!(long.state, "timed_out");
        assert!(run_it(&["no-such-program-here"], Duration::from_secs(1))
            .await
            .is_err());
    }
}
