//! A database whose connections stay open between uses. Opening one reads the file's settings again each time, and the
//! queue and the wakes are read many times for every message.

use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use misty_core::storage::store::Store;
use rusqlite::Connection;

/// More than one is open only while several parts of Misty use the database at the same moment.
const MOST_KEPT: usize = 4;

#[derive(Default)]
struct Kept {
    /// The file the connections are to. Another one can take its place, such as after the person's data was deleted.
    file: Option<FileId>,
    free: Vec<Connection>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileId(u64, u64);

pub(crate) struct KeptDb {
    store: Store,
    kept: Arc<Mutex<Kept>>,
}

/// A connection that is kept for the next use once it is let go.
pub(crate) struct KeptConnection {
    connection: Option<Connection>,
    file: Option<FileId>,
    kept: Arc<Mutex<Kept>>,
}

fn lock(kept: &Mutex<Kept>) -> std::sync::MutexGuard<'_, Kept> {
    kept.lock().unwrap_or_else(PoisonError::into_inner)
}

impl KeptDb {
    pub(crate) fn at(path: PathBuf) -> Self {
        Self {
            store: Store::at(path),
            kept: Arc::default(),
        }
    }

    /// Which file is there now. Without an answer no connection is kept.
    fn file(&self) -> Option<FileId> {
        let found = misty_core::files::fs::metadata(self.store.path()).ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            Some(FileId(found.dev(), found.ino()))
        }
        // An open database can't be deleted or replaced there, so none stays open.
        #[cfg(not(unix))]
        {
            let _ = found;
            None
        }
    }

    pub(crate) fn connect(&self) -> rusqlite::Result<KeptConnection> {
        let now = self.file();
        let free = {
            let mut kept = lock(&self.kept);
            if kept.file != now {
                kept.free.clear();
                kept.file = now;
            }
            now.and_then(|_| kept.free.pop())
        };
        let (connection, file) = match free {
            Some(free) => (free, now),
            None => {
                let opened = self.store.connect()?;
                // The first use makes the file.
                (opened, now.or_else(|| self.file()))
            }
        };
        Ok(KeptConnection {
            connection: Some(connection),
            file,
            kept: self.kept.clone(),
        })
    }
}

impl Drop for KeptConnection {
    fn drop(&mut self) {
        let Some(connection) = self.connection.take() else {
            return;
        };
        let mut kept = lock(&self.kept);
        if kept.file.is_none() {
            kept.file = self.file;
        }
        if self.file.is_some()
            && kept.file == self.file
            && kept.free.len() < MOST_KEPT
            && connection.is_autocommit()
        {
            kept.free.push(connection);
        }
    }
}

impl Deref for KeptConnection {
    type Target = Connection;

    #[allow(
        clippy::expect_used,
        reason = "the connection is there until it is dropped"
    )]
    fn deref(&self) -> &Connection {
        self.connection.as_ref().expect("an open database")
    }
}

impl DerefMut for KeptConnection {
    #[allow(
        clippy::expect_used,
        reason = "the connection is there until it is dropped"
    )]
    fn deref_mut(&mut self) -> &mut Connection {
        self.connection.as_mut().expect("an open database")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connection_is_used_again_until_another_file_takes_its_place() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("misty.db");
        let db = KeptDb::at(path.clone());
        let mark = |db: &KeptDb| {
            db.connect()
                .unwrap()
                .execute_batch("CREATE TEMP TABLE seen (id INTEGER)")
        };
        mark(&db).unwrap();
        // The same connection still has what was made only for it.
        #[cfg(unix)]
        assert!(mark(&db).is_err());
        // One that was let go in the middle of a write isn't used again.
        let held = db.connect().unwrap();
        held.execute_batch("BEGIN IMMEDIATE").unwrap();
        drop(held);
        mark(&db).unwrap();

        #[cfg(unix)]
        {
            let other = root.path().join("other.db");
            Store::at(other.clone()).connect().unwrap();
            misty_core::files::fs::rename(&other, &path).unwrap();
            mark(&db).unwrap();
        }
    }
}
