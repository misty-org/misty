use crate::files::fs;
use rusqlite::{Connection, TransactionBehavior};
use std::path::{Path, PathBuf};

const SCHEMA: &str = include_str!("store/schema.sql");
/// The version `SCHEMA` creates.
const BASELINE: usize = 78;
/// Each entry moves a database one version past `BASELINE`.
const MIGRATIONS: &[&str] = &[
    include_str!("store/conversation_turns.sql"),
    // 80: what the person starred in Files and opened from it, and which item in the Trash is the
    // one Misty put there.
    "CREATE TABLE IF NOT EXISTS files_starred (path TEXT PRIMARY KEY, starred_at INTEGER NOT NULL);
     CREATE TABLE IF NOT EXISTS files_recent (path TEXT PRIMARY KEY, opened_at INTEGER NOT NULL);
     ALTER TABLE files_trash_ledger ADD COLUMN identity TEXT;",
    // 81: the folders the person closed to an agent. Never rows of agent_file_grants, which other
    // code reads as folders an agent has.
    "CREATE TABLE IF NOT EXISTS agent_file_refusals (
         agent_id TEXT NOT NULL,
         computer TEXT NOT NULL DEFAULT '',
         computer_name TEXT NOT NULL DEFAULT '',
         root TEXT NOT NULL,
         access TEXT NOT NULL,
         identity TEXT,
         created_at INTEGER NOT NULL,
         PRIMARY KEY (agent_id, computer, root, access)
     ) WITHOUT ROWID;",
    // 82: Agent Control local security & execution state (Bot card watermarks, removed devices
    // blocklist, local daily usage caps, per-Bot site statuses, queue idempotency).
    include_str!("store/agent_control.sql"),
    // 83: the queue of work for agents, and what each agent's session has seen of its thread.
    include_str!("store/tickets.sql"),
    // 84: the tickets the agents of one thread made, which are looked up at every change of a ticket.
    "CREATE INDEX tickets_by_asker ON tickets (account, json_extract(written_by, '$.agent.thread'))
         WHERE started_by = 'ticket';",
];
const LATEST: usize = BASELINE + MIGRATIONS.len();

#[derive(Debug, Clone)]
pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn in_home(home: &Path) -> Self {
        Self::at(crate::storage::keychain::home_data_dir(home).join("misty.db"))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn connect(&self) -> rusqlite::Result<Connection> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CANTOPEN),
                    Some(format!("Could not create the data folder: {error}")),
                )
            })?;
        }
        let mut attempt = 0;
        let connection = loop {
            match self.open_once() {
                Ok(connection) => break connection,
                Err(error) if attempt < 40 && is_busy(&error) => {
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                Err(error) => return Err(error),
            }
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(0o600));
        }
        Ok(connection)
    }

    fn open_once(&self) -> rusqlite::Result<Connection> {
        let mut connection = fs::open_sqlite(&self.path)?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL;
             PRAGMA foreign_keys = ON; PRAGMA secure_delete = ON;",
        )?;
        migrate(&mut connection)?;
        Ok(connection)
    }
}

fn is_busy(error: &rusqlite::Error) -> bool {
    matches!(
        error,
        rusqlite::Error::SqliteFailure(failure, _)
            if matches!(failure.code, rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
    )
}

fn version(connection: &Connection) -> rusqlite::Result<i64> {
    connection.query_row("PRAGMA user_version", [], |row| row.get(0))
}

pub fn migrate(connection: &mut Connection) -> rusqlite::Result<()> {
    if version(connection)? as usize == LATEST {
        return Ok(());
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = version(&transaction)? as usize;
    if current > LATEST {
        return Err(unreadable(
            "This data was written by a newer Misty. Update Misty to open it.",
        ));
    }
    if current == 0 {
        transaction.execute_batch(SCHEMA)?;
    } else if current < BASELINE {
        return Err(unreadable(
            "This data was written by a Misty too old to update from.",
        ));
    }
    for sql in MIGRATIONS.iter().skip(current.saturating_sub(BASELINE)) {
        transaction.execute_batch(sql)?;
    }
    transaction.execute_batch(&format!("PRAGMA user_version = {LATEST}"))?;
    transaction.commit()
}

fn unreadable(message: &str) -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_SCHEMA),
        Some(message.into()),
    )
}

#[cfg(test)]
mod tests;
