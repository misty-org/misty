//! Runs a program for a chat and keeps the end of what it prints: a check, or a command a chat waits for.

use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt as _};
use tokio::sync::watch;

use crate::engine::lock;

/// How long something the program left running may still hold its output open.
const LEFT_OPEN: Duration = Duration::from_secs(2);
/// How long a program has to end by itself before it is ended by force.
#[cfg(unix)]
const END_WITHIN: Duration = Duration::from_secs(3);

pub(super) struct Program<'a> {
    /// The program and its words. No shell reads them.
    pub argv: &'a [String],
    pub folder: &'a Path,
    pub limit: Duration,
    /// How many bytes of the end of its output are kept.
    pub keep: usize,
    /// A check ends with everything it started. What another command leaves running goes on.
    pub is_check: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum End {
    /// It ended by itself. Without a code it was ended from outside.
    Exit(Option<i32>),
    TimedOut,
    Stopped,
}

#[derive(Debug)]
pub(super) struct Ran {
    pub end: End,
    /// What it printed, its errors where they happened.
    pub output: String,
    pub cut: bool,
}

/// The newest part of what a program printed.
struct Printed {
    bytes: Vec<u8>,
    keep: usize,
    cut: bool,
}

impl Printed {
    fn add(&mut self, more: &[u8]) {
        self.bytes.extend_from_slice(more);
        if self.bytes.len() > self.keep * 2 {
            self.cut_to_end();
        }
    }

    fn cut_to_end(&mut self) {
        let over = self.bytes.len().saturating_sub(self.keep);
        self.bytes.drain(..over);
        self.cut |= over > 0;
    }
}

async fn collect(mut from: impl AsyncRead + Unpin, into: Arc<Mutex<Printed>>) {
    let mut chunk = vec![0_u8; 16 * 1024];
    while let Ok(count) = from.read(&mut chunk).await {
        if count == 0 {
            break;
        }
        lock(&into).add(&chunk[..count]);
    }
}

/// Ends the program with everything it started, also when the call that waits for it is given up.
struct Group(Option<u32>);

impl Group {
    #[cfg(unix)]
    fn signal(&self, signal: libc::c_int) {
        if let Some(group) = self.0.and_then(|id| i32::try_from(id).ok()) {
            // SAFETY: the program leads a group of its own, and this only signals that group.
            unsafe {
                libc::killpg(group, signal);
            }
        }
    }

    async fn end(&self, child: &mut tokio::process::Child) {
        #[cfg(unix)]
        {
            self.signal(libc::SIGTERM);
            let _ = tokio::time::timeout(END_WITHIN, child.wait()).await;
            self.signal(libc::SIGKILL);
        }
        let _ = child.kill().await;
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        #[cfg(unix)]
        self.signal(libc::SIGKILL);
    }
}

pub(super) async fn told_to_stop(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|stop| *stop).await;
}

/// Runs a program and waits for it. An error says why it couldn't start, in words that follow its name.
pub(super) async fn run(
    program: Program<'_>,
    mut stop: watch::Receiver<bool>,
) -> Result<Ran, String> {
    let (name, args) = program
        .argv
        .split_first()
        .ok_or("Name the command to run.")?;
    let surroundings =
        misty_core::run_env::run_env(&[], misty_core::project::search_path::search_path());
    let mut command = tokio::process::Command::new(name);
    command
        .args(args)
        .current_dir(program.folder)
        .env_clear()
        .envs(
            surroundings
                .into_iter()
                .filter(|(name, _)| !name.starts_with("MISTY_")),
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if program.is_check {
        // Test runners that watch for changes end by themselves with this, and none waits for an answer.
        command.env("CI", "1");
    }
    #[cfg(unix)]
    command.process_group(0);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            format!("couldn't start: {name} isn't installed here")
        } else {
            format!("couldn't start: {error}")
        }
    })?;
    let mut group = Group(child.id());
    let printed = Arc::new(Mutex::new(Printed {
        bytes: Vec::new(),
        keep: program.keep,
        cut: false,
    }));
    let mut readers = tokio::task::JoinSet::new();
    if let Some(stdout) = child.stdout.take() {
        readers.spawn(collect(stdout, printed.clone()));
    }
    if let Some(stderr) = child.stderr.take() {
        readers.spawn(collect(stderr, printed.clone()));
    }
    let end = tokio::select! {
        status = child.wait() => End::Exit(status.ok().and_then(|status| status.code())),
        () = tokio::time::sleep(program.limit) => End::TimedOut,
        () = told_to_stop(&mut stop) => End::Stopped,
    };
    if !matches!(end, End::Exit(_)) {
        group.end(&mut child).await;
    }
    // Whatever is still read after this is left out.
    let _ = tokio::time::timeout(LEFT_OPEN, async {
        while readers.join_next().await.is_some() {}
    })
    .await;
    if matches!(end, End::Exit(_)) && !program.is_check {
        group.0 = None;
    }
    drop(group);
    let mut printed = lock(&printed);
    printed.cut_to_end();
    Ok(Ran {
        end,
        output: String::from_utf8_lossy(&printed.bytes).into_owned(),
        cut: printed.cut,
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    async fn run_it(argv: &[&str], limit: Duration) -> Result<Ran, String> {
        let argv: Vec<String> = argv.iter().map(|word| (*word).to_owned()).collect();
        let place = tempfile::tempdir().unwrap();
        let (_stop, stopped) = watch::channel(false);
        let program = Program {
            argv: &argv,
            folder: place.path(),
            limit,
            keep: 64,
            is_check: true,
        };
        run(program, stopped).await
    }

    #[tokio::test]
    async fn a_result_is_what_the_command_really_did() {
        let long = Duration::from_secs(10);
        let good = run_it(&["echo", "a b", "$HOME"], long).await.unwrap();
        assert_eq!((good.end, good.cut), (End::Exit(Some(0)), false));
        assert_eq!(good.output, "a b $HOME\n");
        let bad = run_it(&["false"], long).await.unwrap();
        assert_eq!(bad.end, End::Exit(Some(1)));
        let much = run_it(&["seq", "1", "500"], long).await.unwrap();
        assert!(much.cut && much.output.len() <= 64 && much.output.ends_with("500\n"));
        let slow = run_it(&["sleep", "30"], Duration::from_millis(200)).await;
        assert_eq!(slow.unwrap().end, End::TimedOut);
        assert!(run_it(&["no-such-program-here"], long).await.is_err());
    }
}
