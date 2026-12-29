//! Waits for a command that leads its own process group, and keeps what it says.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::files::sandbox::command_lock::{Talk, MAX_CAPTURE_BYTES};

/// How long the last words of a command that has ended are waited for.
const LAST_WORDS: Duration = Duration::from_secs(2);

pub(crate) struct Captured {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

/// Reads a pipe to its end, so that the command never waits for it, and keeps the beginning.
struct Ear {
    heard: Arc<Mutex<Vec<u8>>>,
    ended: Receiver<()>,
}

impl Ear {
    fn on(pipe: Option<impl Read + Send + 'static>) -> Self {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let (over, ended) = channel();
        if let Some(mut pipe) = pipe {
            let kept = Arc::clone(&heard);
            std::thread::spawn(move || {
                let mut part = [0u8; 16 * 1024];
                while let Ok(count @ 1..) = pipe.read(&mut part) {
                    let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
                    let room = MAX_CAPTURE_BYTES.saturating_sub(kept.len());
                    kept.extend_from_slice(&part[..count.min(room)]);
                }
                let _ = over.send(());
            });
        }
        Self { heard, ended }
    }

    /// A process that can't be ended holds the pipe open for as long as it lives.
    fn said(self, until: Instant) -> String {
        let _ = self
            .ended
            .recv_timeout(until.saturating_duration_since(Instant::now()));
        let heard = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&heard).into_owned()
    }
}

/// Answers what the program says, line by line, until it ends or says a line that never does.
fn converse(talk: Talk, said: impl Read, mut hears: impl Write) {
    let mut said = BufReader::new(said);
    if hears
        .write_all(format!("{}\n", talk.first).as_bytes())
        .is_err()
    {
        return;
    }
    let mut line = Vec::new();
    loop {
        line.clear();
        let mut one = (&mut said).take(MAX_CAPTURE_BYTES as u64);
        if !matches!(one.read_until(b'\n', &mut line), Ok(1..)) || line.last() != Some(&b'\n') {
            return;
        }
        if let Some(answer) = (talk.answer)(String::from_utf8_lossy(&line).trim_end()) {
            if hears.write_all(format!("{answer}\n").as_bytes()).is_err() {
                return;
            }
        }
    }
}

/// Waits until the command ends, its time is up, or `stopped` turns true. Nothing it started outlives it: `end_strays`
/// finds what left its group.
pub(crate) fn wait(
    mut child: Child,
    timeout_secs: u64,
    stopped: &AtomicBool,
    talk: Option<Talk>,
    end_strays: impl FnOnce() -> bool,
) -> Result<Captured, String> {
    let group = child.id() as libc::pid_t;
    let mut stdout = child.stdout.take();
    let talked = talk.map(|talk| {
        let (over, talked) = channel();
        if let (Some(said), Some(hears)) = (stdout.take(), child.stdin.take()) {
            std::thread::spawn(move || {
                converse(talk, said, hears);
                let _ = over.send(());
            });
        }
        talked
    });
    let (stdout, stderr) = (Ear::on(stdout), Ear::on(child.stderr.take()));
    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let ended = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(Some(status)),
            Ok(None) if stopped.load(Ordering::SeqCst) || Instant::now() >= deadline => {
                break Ok(None);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
            Err(error) => break Err(format!("Failed while waiting for locked command: {error}")),
        }
    };
    // SAFETY: the group is the command's own. It was made for it before it started.
    unsafe {
        libc::kill(-group, libc::SIGKILL);
    }
    if !matches!(ended, Ok(Some(_))) {
        let _ = child.kill();
        let _ = child.wait();
    }
    if !end_strays() {
        return Err("Something this command started keeps starting itself again.".to_owned());
    }
    let status = ended?;
    let until = Instant::now() + LAST_WORDS;
    if let Some(talked) = talked {
        let _ = talked.recv_timeout(LAST_WORDS);
    }
    Ok(Captured {
        exit_code: match &status {
            Some(status) => status.code().unwrap_or(1),
            None => 124,
        },
        stdout: stdout.said(until),
        stderr: stderr.said(until),
        timed_out: status.is_none(),
    })
}
