//! How a prompt really ended, read from the last step Antigravity saved of it. It answers a turn that failed as if it
//! were done.
#![allow(
    clippy::disallowed_methods,
    reason = "reads the steps Antigravity saves of this very chat"
)]

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use futures_util::future::BoxFuture;
use rusqlite::{Connection, OpenFlags, OptionalExtension as _};

use super::files::{plain_id, same_file, Home};
use super::notices;
use crate::engine::output::{Failure, FailureClass};
use crate::engine::providers::acp::agent::Diary;

const BUSY: Duration = Duration::from_millis(100);
/// It can write the last step down just after it answered.
const LOOKS: u32 = 6;
const LOOK_EVERY: Duration = Duration::from_millis(50);
const ERROR_STEP: i64 = 17;

/// Where the steps of a chat were before a prompt.
#[derive(Debug)]
pub struct Steps {
    home: Home,
    session: String,
    file: Option<(u64, u64)>,
    last: i64,
}

/// Whether the file is one that needs a second one beside it to be read while it is in use.
fn has_log(path: &Path) -> Option<bool> {
    let mut head = [0u8; 20];
    std::fs::File::open(path).ok()?.read_exact(&mut head).ok()?;
    Some(head[18] == 2)
}

/// Opens it only to read. With nobody else using it, it is read as it lies there, because opening it the usual way
/// would then leave new files beside it.
fn open(path: &Path) -> Option<Connection> {
    let mut log = path.as_os_str().to_owned();
    log.push("-wal");
    let still = has_log(path)? && std::fs::symlink_metadata(&log).is_err();
    let mut address = String::from("file:");
    for c in path.to_str()?.chars() {
        match c {
            '%' => address.push_str("%25"),
            '?' => address.push_str("%3f"),
            '#' => address.push_str("%23"),
            c => address.push(c),
        }
    }
    address.push_str(if still {
        "?mode=ro&immutable=1"
    } else {
        "?mode=ro"
    });
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_URI
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let steps = Connection::open_with_flags(address, flags).ok()?;
    steps.busy_timeout(BUSY).ok()?;
    Some(steps)
}

impl Steps {
    /// Remembers the last step there is now, so only what this prompt adds is read later.
    pub fn mark(home: Home, session: &str) -> Option<Self> {
        if !plain_id(session) {
            return None;
        }
        let mut steps = Self {
            home,
            session: session.to_owned(),
            file: None,
            last: -1,
        };
        let name = steps.name();
        if let Some((path, about)) = steps.home.file(&["conversations", &name]) {
            steps.file = Some(same_file(&about));
            steps.last = open(&path)?
                .query_row("SELECT max(idx) FROM steps", [], |row| {
                    row.get::<_, Option<i64>>(0)
                })
                .ok()?
                .unwrap_or(-1);
        }
        Some(steps)
    }

    fn name(&self) -> String {
        format!("{}.db", self.session)
    }

    /// The kind and the words of the last step since then.
    fn newest(&self) -> Option<(i64, String)> {
        let (path, about) = self.home.file(&["conversations", &self.name()])?;
        if self.file.is_some_and(|file| file != same_file(&about)) {
            return None;
        }
        open(&path)?
            .query_row(
                "SELECT step_type, CAST(substr(step_payload, 1, 16384) AS BLOB) FROM steps \
                 WHERE idx > ?1 ORDER BY idx DESC LIMIT 1",
                [self.last],
                |row| Ok((row.get(0)?, row.get::<_, Option<Vec<u8>>>(1)?)),
            )
            .optional()
            .ok()?
            .map(|(kind, words)| {
                let words = words.unwrap_or_default();
                (kind, String::from_utf8_lossy(&words).into_owned())
            })
    }

    fn look(&self) -> Option<Failure> {
        for look in 0..LOOKS {
            if look > 0 {
                std::thread::sleep(LOOK_EVERY);
            }
            self.home.file(&["conversations", &self.name()])?;
            if let Some((kind, words)) = self.newest() {
                return (kind == ERROR_STEP).then(|| {
                    notices::explain(&words).unwrap_or_else(|| {
                        Failure::new(FailureClass::ProviderError, notices::FAILED)
                    })
                });
            }
        }
        None
    }
}

impl Diary for Steps {
    fn failure(self: Box<Self>) -> BoxFuture<'static, Option<Failure>> {
        Box::pin(async move {
            tokio::task::spawn_blocking(move || self.look())
                .await
                .ok()
                .flatten()
        })
    }
}
