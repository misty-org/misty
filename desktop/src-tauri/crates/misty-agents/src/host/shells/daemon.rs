//! One shell daemon per chat's workspace: `misty-agents shell`, started in the workspace's sandbox
//! the first time the chat runs a command and kept while it lives, so each command runs in a shell
//! that is already up instead of starting a program of its own. Each command is a channel to it; a
//! timeout or a stop ends the daemon with everything it started, and the next command starts a
//! fresh one. A different folder grant is a different sandbox, so it starts a fresh daemon too.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use misty_core::protocol::worker::{Link, Priority, Service};

use super::output::CappedOutput;

const OUTPUT: u8 = 1;
const ERRORS: u8 = 2;
const EXIT: u8 = 3;

pub(super) trait Running: Send {
    fn pid(&self) -> Option<u32>;
    fn end(self: Box<Self>);
}

struct Daemon {
    link: Arc<Link>,
    folder: Option<(PathBuf, bool)>,
    running: Box<dyn Running>,
}

static DAEMONS: Mutex<Option<HashMap<PathBuf, Daemon>>> = Mutex::new(None);

pub(super) type Started = (
    Box<dyn Running>,
    Box<dyn Write + Send>,
    Box<dyn Read + Send>,
);

pub(super) fn get(
    workspace: &Path,
    folder: Option<(PathBuf, bool)>,
    start: impl FnOnce() -> Result<Started, String>,
) -> Result<(Arc<Link>, Option<u32>), String> {
    let mut daemons = DAEMONS.lock().unwrap_or_else(PoisonError::into_inner);
    let daemons = daemons.get_or_insert_with(HashMap::new);
    if let Some(daemon) = daemons.get(workspace) {
        if daemon.link.alive() && daemon.folder == folder {
            return Ok((daemon.link.clone(), daemon.running.pid()));
        }
    }
    if let Some(old) = daemons.remove(workspace) {
        old.link.stop();
        old.running.end();
    }
    let (running, input, output) = start()?;
    let link = Link::new(input, output, || {}).map_err(|_| "shell_start_failed".to_owned())?;
    let pid = running.pid();
    daemons.insert(
        workspace.to_path_buf(),
        Daemon {
            link: link.clone(),
            folder,
            running,
        },
    );
    Ok((link, pid))
}

pub(crate) fn end(workspace: &Path) {
    let old = DAEMONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_mut()
        .and_then(|daemons| daemons.remove(workspace));
    if let Some(old) = old {
        old.link.stop();
        old.running.end();
    }
}

pub(crate) fn end_all() {
    let all = DAEMONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .unwrap_or_default();
    for (_, daemon) in all {
        daemon.link.stop();
        daemon.running.end();
    }
}

pub(super) struct Finished {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
    pub timed_out: bool,
    pub interrupted: bool,
}

#[derive(Default)]
struct Collected {
    stdout: CappedOutput,
    stderr: CappedOutput,
    exit_code: Option<i32>,
}

fn read_frames(mut reader: impl Read, collected: &Mutex<Collected>) {
    let mut head = [0u8; 5];
    while reader.read_exact(&mut head).is_ok() {
        let length = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
        let mut bytes = vec![0u8; length];
        if reader.read_exact(&mut bytes).is_err() {
            break;
        }
        let mut collected = collected.lock().unwrap_or_else(PoisonError::into_inner);
        match head[0] {
            OUTPUT => collected.stdout.push(&bytes),
            ERRORS => collected.stderr.push(&bytes),
            EXIT if bytes.len() == 4 => {
                collected.exit_code =
                    Some(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]));
            }
            _ => {}
        }
    }
}

pub(super) async fn run(
    link: Arc<Link>,
    command: String,
    timeout: Duration,
    stop: Arc<AtomicBool>,
) -> Result<Finished, String> {
    let (reader, mut writer) = link
        .open(Service::Command, Priority::Normal)
        .map_err(|_| "shell_start_failed".to_owned())?;
    writer
        .write_all(command.as_bytes())
        .and_then(|_| writer.finish())
        .map_err(|_| "shell_start_failed".to_owned())?;
    let collected = Arc::new(Mutex::new(Collected::default()));
    let filling = collected.clone();
    let mut reading = tokio::task::spawn_blocking(move || {
        read_frames(reader, &filling);
        drop(writer);
    });
    let started = Instant::now();
    let mut timed_out = false;
    let finished = loop {
        if stop.load(Ordering::Acquire) {
            break false;
        }
        if started.elapsed() >= timeout {
            timed_out = true;
            break false;
        }
        tokio::select! {
            _ = &mut reading => break true,
            _ = tokio::time::sleep(Duration::from_millis(50)) => {}
        }
    };
    let collected = std::mem::take(&mut *collected.lock().unwrap_or_else(PoisonError::into_inner));
    let (stdout, cut_out) = collected.stdout.finish();
    let (stderr, cut_err) = collected.stderr.finish();
    Ok(Finished {
        exit_code: collected.exit_code.filter(|_| finished),
        stdout,
        stderr,
        truncated: cut_out || cut_err,
        timed_out,
        interrupted: !finished,
    })
}
