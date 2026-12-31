//! Reads along with the files Claude Code writes what the helpers of a workflow say to, because it tells only how they
//! stand. The files are only read, and only those among the agent's own sessions.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "reads the session files of the agent's own helpers"
)]

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use tokio::sync::mpsc;

const EVERY: Duration = Duration::from_millis(500);
/// Claude Code writes its last lines a moment after it says that a helper is done.
const LAST_LINES: Duration = Duration::from_millis(500);
/// A line longer than this is skipped.
const MOST_AT_ONCE: u64 = 512 * 1024;

/// A helper whose words are to be read along.
#[derive(Clone, Debug)]
pub struct Wanted {
    pub workflow: String,
    pub index: u64,
    pub agent: String,
    /// Where Claude said its file is.
    pub folder: PathBuf,
    pub stop: Arc<AtomicBool>,
}

/// One more line, or none once there is no more to come.
pub struct Said {
    pub workflow: String,
    pub index: u64,
    pub agent: String,
    pub line: Option<Value>,
}

/// The file of a helper, if it is one of those in `root`.
fn open(root: &Path, folder: &Path, agent: &str) -> Option<File> {
    let plain = !agent.is_empty()
        && agent.len() <= 128
        && agent
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    if !plain || !folder.is_absolute() {
        return None;
    }
    let path = folder.join(format!("agent-{agent}.jsonl"));
    if !std::fs::symlink_metadata(&path).ok()?.is_file() {
        return None;
    }
    let real = std::fs::canonicalize(&path).ok()?;
    real.starts_with(std::fs::canonicalize(root).ok()?)
        .then(|| File::open(real).ok())
        .flatten()
}

struct Reader {
    root: PathBuf,
    folder: PathBuf,
    agent: String,
    file: Option<File>,
    at: u64,
    /// Whether it is in the middle of a line that is too long.
    skipping: bool,
    seen: HashSet<String>,
}

impl Reader {
    /// The whole lines written since the last time, and whether there can be more already.
    fn next(&mut self) -> (Vec<Value>, bool) {
        if self.file.is_none() {
            self.file = open(&self.root, &self.folder, &self.agent);
        }
        self.read().unwrap_or_default()
    }

    fn read(&mut self) -> Option<(Vec<Value>, bool)> {
        let file = self.file.as_mut()?;
        if file.metadata().ok()?.len() < self.at {
            self.at = 0;
            self.skipping = false;
        }
        file.seek(SeekFrom::Start(self.at)).ok()?;
        let mut bytes = Vec::new();
        file.by_ref()
            .take(MOST_AT_ONCE)
            .read_to_end(&mut bytes)
            .ok()?;
        let full = bytes.len() as u64 == MOST_AT_ONCE;
        let Some(end) = bytes.iter().rposition(|byte| *byte == b'\n') else {
            if full {
                self.at += MOST_AT_ONCE;
                self.skipping = true;
            }
            return Some((Vec::new(), full));
        };
        self.at += end as u64 + 1;
        let mut lines = bytes[..end].split(|byte| *byte == b'\n');
        if std::mem::take(&mut self.skipping) {
            lines.next();
        }
        let lines = lines
            .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
            .filter(|line| {
                matches!(line["type"].as_str(), Some("assistant" | "user"))
                    && line["isMeta"].as_bool() != Some(true)
            })
            // A file that was written anew begins with the same lines.
            .filter(|line| {
                line["uuid"]
                    .as_str()
                    .is_some_and(|id| self.seen.insert(id.to_owned()))
            })
            .collect();
        Some((lines, full))
    }
}

async fn read_along(root: PathBuf, wanted: &Wanted, out: &mpsc::Sender<Said>) {
    let mut reader = Reader {
        root,
        folder: wanted.folder.clone(),
        agent: wanted.agent.clone(),
        file: None,
        at: 0,
        skipping: false,
        seen: HashSet::new(),
    };
    loop {
        let last = wanted.stop.load(Ordering::SeqCst);
        if last {
            tokio::time::sleep(LAST_LINES).await;
        }
        loop {
            let read = tokio::task::spawn_blocking(move || {
                let said = reader.next();
                (reader, said)
            });
            let Ok((back, (lines, more))) = read.await else {
                return;
            };
            reader = back;
            for line in lines {
                if out.send(said(wanted, Some(line))).await.is_err() {
                    return;
                }
            }
            if !more {
                break;
            }
        }
        if last || out.is_closed() {
            return;
        }
        tokio::time::sleep(EVERY).await;
    }
}

fn said(wanted: &Wanted, line: Option<Value>) -> Said {
    Said {
        workflow: wanted.workflow.clone(),
        index: wanted.index,
        agent: wanted.agent.clone(),
        line,
    }
}

/// Reads along until the helper is done, then says that no more comes. `home` is where Claude Code keeps its own files.
pub fn follow(home: Option<PathBuf>, wanted: Wanted, out: mpsc::Sender<Said>) {
    tokio::spawn(async move {
        if let Some(home) = home {
            read_along(home.join("projects"), &wanted, &out).await;
        }
        let _ = out.send(said(&wanted, None)).await;
    });
}

#[cfg(test)]
#[path = "members_tests.rs"]
mod tests;
