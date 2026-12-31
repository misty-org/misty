//! Reads along with the file Claude Code writes a running command's output to, because it tells the output only once the
//! command is done. The files are only read, and only those of the chat's own session.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "reads the output files of the agent's own session"
)]

use std::ffi::OsString;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;

const EVERY: Duration = Duration::from_millis(250);
/// After a minute it looks only every fourth time.
const EAGER_ROUNDS: u32 = 240;
/// Not every version writes the file.
const ROUNDS_TO_FIND: u32 = 40;
/// Only the end of an output is shown, so anything faster is skipped.
const MOST_AT_ONCE: u64 = 64 * 1024;

/// A command whose output is to be read along.
#[derive(Clone, Debug)]
pub struct Followed {
    pub native: String,
    pub session: String,
    pub task: String,
    pub stop: Arc<AtomicBool>,
}

/// More output, or none once there is no more to come.
pub struct Said {
    pub native: String,
    pub chunk: Option<String>,
}

/// The folder Claude Code keeps this person's output files in.
#[derive(Clone, Debug)]
pub struct OutputFolder {
    path: PathBuf,
    owner: u32,
}

impl OutputFolder {
    /// `env` is what the program was started with, and `cwd` where.
    #[cfg(unix)]
    pub fn of(env: &[(OsString, OsString)], cwd: &Path) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;
        let known = |name: &str| {
            env.iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
                .filter(|value| !value.is_empty())
        };
        let owner = std::fs::metadata(known("HOME")?).ok()?.uid();
        let base = known("CLAUDE_CODE_TMPDIR")
            .or_else(|| {
                // On macOS it doesn't look at the others.
                (!cfg!(target_os = "macos"))
                    .then(|| ["TMPDIR", "TMP", "TEMP"].into_iter().find_map(known))
                    .flatten()
            })
            .unwrap_or_else(|| OsString::from("/tmp"));
        Some(Self {
            path: cwd.join(base).join(format!("claude-{owner}")),
            owner,
        })
    }

    #[cfg(not(unix))]
    pub fn of(_: &[(OsString, OsString)], _: &Path) -> Option<Self> {
        None
    }

    #[cfg(unix)]
    fn is_own(&self) -> bool {
        use std::os::unix::fs::MetadataExt;
        std::fs::symlink_metadata(&self.path)
            .is_ok_and(|about| about.is_dir() && about.uid() == self.owner)
    }

    #[cfg(not(unix))]
    fn is_own(&self) -> bool {
        let _ = self.owner;
        false
    }

    fn open(&self, session: &str, task: &str) -> Option<File> {
        let plain = |id: &str| {
            !id.is_empty()
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        };
        if !plain(session) || !plain(task) || !self.is_own() {
            return None;
        }
        let root = std::fs::canonicalize(&self.path).ok()?;
        std::fs::read_dir(&root)
            .ok()?
            .flatten()
            .find_map(|project| {
                let path = project
                    .path()
                    .join(session)
                    .join("tasks")
                    .join(format!("{task}.output"));
                if !std::fs::symlink_metadata(&path).ok()?.is_file() {
                    return None;
                }
                let real = std::fs::canonicalize(&path).ok()?;
                real.starts_with(&root)
                    .then(|| File::open(real).ok())
                    .flatten()
            })
    }
}

/// Cuts off a last character that is only half written, and gives it back.
fn half_written(bytes: &mut Vec<u8>) -> Vec<u8> {
    let cut = (1..=bytes.len().min(3))
        .find_map(|back| {
            let at = bytes.len() - back;
            let wants = match bytes[at] {
                0x80..=0xbf => return None,
                0xc0..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf7 => 4,
                _ => 1,
            };
            Some((wants > back).then_some(at))
        })
        .flatten();
    cut.map(|at| bytes.split_off(at)).unwrap_or_default()
}

struct Reader {
    folder: OutputFolder,
    session: String,
    task: String,
    file: Option<File>,
    at: u64,
    half: Vec<u8>,
}

impl Reader {
    /// What was written since the last time.
    fn next(&mut self) -> String {
        if self.file.is_none() {
            self.file = self.folder.open(&self.session, &self.task);
        }
        let Some(file) = self.file.as_mut() else {
            return String::new();
        };
        let Ok(size) = file.metadata().map(|about| about.len()) else {
            return String::new();
        };
        if size < self.at {
            self.at = 0;
            self.half.clear();
        }
        if size == self.at {
            return String::new();
        }
        let skipped = size - self.at > MOST_AT_ONCE;
        if skipped {
            self.at = size - MOST_AT_ONCE;
            self.half.clear();
        }
        let mut bytes = std::mem::take(&mut self.half);
        if file.seek(SeekFrom::Start(self.at)).is_err() {
            return String::new();
        }
        let Ok(read) = file.by_ref().take(MOST_AT_ONCE).read_to_end(&mut bytes) else {
            return String::new();
        };
        self.at += read as u64;
        if skipped {
            let inside = bytes
                .iter()
                .take_while(|byte| (0x80..=0xbf).contains(*byte))
                .count();
            bytes.drain(..inside);
        }
        self.half = half_written(&mut bytes);
        let text = String::from_utf8_lossy(&bytes);
        if skipped {
            // Two lines that don't belong together never become one.
            format!("\n{text}")
        } else {
            text.into_owned()
        }
    }
}

async fn read_along(folder: OutputFolder, wanted: &Followed, out: &mpsc::Sender<Said>) {
    let mut reader = Reader {
        folder,
        session: wanted.session.clone(),
        task: wanted.task.clone(),
        file: None,
        at: 0,
        half: Vec::new(),
    };
    let mut round = 0u32;
    loop {
        let last = wanted.stop.load(Ordering::SeqCst);
        if last || round < EAGER_ROUNDS || round.is_multiple_of(4) {
            let read = tokio::task::spawn_blocking(move || {
                let text = reader.next();
                (reader, text)
            });
            let Ok((back, text)) = read.await else {
                return;
            };
            reader = back;
            if !text.is_empty() {
                let said = Said {
                    native: wanted.native.clone(),
                    chunk: Some(text),
                };
                if out.send(said).await.is_err() {
                    return;
                }
            }
        }
        round = round.wrapping_add(1);
        if last || (reader.file.is_none() && round >= ROUNDS_TO_FIND) {
            return;
        }
        tokio::time::sleep(EVERY).await;
    }
}

/// Reads along until the command is done, then says that no more comes.
pub fn follow(folder: Option<OutputFolder>, wanted: Followed, out: mpsc::Sender<Said>) {
    tokio::spawn(async move {
        if let Some(folder) = folder {
            read_along(folder, &wanted, &out).await;
        }
        let _ = out
            .send(Said {
                native: wanted.native,
                chunk: None,
            })
            .await;
    });
}

#[cfg(test)]
#[path = "tail_tests.rs"]
mod tests;
