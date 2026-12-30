use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use misty_core::storage::store::Store;

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

fn text(error: rusqlite::Error) -> String {
    error.to_string()
}

pub fn all_folders(store: &Store) -> Result<Vec<PathBuf>, String> {
    let connection = store.connect().map_err(text)?;
    let mut statement = connection
        .prepare("SELECT path FROM project_folders")
        .map_err(text)?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(text)?;
    rows.map(|row| row.map(PathBuf::from))
        .collect::<Result<_, _>>()
        .map_err(text)
}

/// The folders a person linked, the last used first.
pub(crate) fn folders_of(store: &Store, account: &str) -> Result<Vec<PathBuf>, String> {
    let connection = store.connect().map_err(text)?;
    let mut statement = connection
        .prepare(
            "SELECT path FROM project_folders WHERE account = ?1 ORDER BY last_used_at DESC, path",
        )
        .map_err(text)?;
    let rows = statement
        .query_map([account], |row| row.get::<_, String>(0))
        .map_err(text)?;
    rows.map(|row| row.map(PathBuf::from))
        .collect::<Result<_, _>>()
        .map_err(text)
}

pub fn is_linked(store: &Store, account: &str, folder: &Path) -> Result<bool, String> {
    if super::chat_folder::is_scratch(store, folder) {
        return Ok(true);
    }
    let connection = store.connect().map_err(text)?;
    Ok(in_linked_project(&connection, account, folder)? || is_lent(&connection, folder))
}

// A Workbench grant must come from the signed-in person's linked projects.
pub(crate) fn in_linked_project(
    connection: &rusqlite::Connection,
    account: &str,
    folder: &Path,
) -> Result<bool, String> {
    let mut statement = connection
        .prepare("SELECT path FROM project_folders WHERE account = ?1")
        .map_err(text)?;
    let rows = statement
        .query_map([account], |row| row.get::<_, String>(0))
        .map_err(text)?;
    for row in rows {
        if within(folder, Path::new(&row.map_err(text)?)) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn is_lent(connection: &rusqlite::Connection, folder: &Path) -> bool {
    let Ok(mut statement) =
        connection.prepare("SELECT root FROM agent_file_grants WHERE revoked_at IS NULL")
    else {
        return false;
    };
    let Ok(rows) = statement.query_map([], |row| row.get::<_, String>(0)) else {
        return false;
    };
    let granted = rows.flatten().any(|root| within(folder, Path::new(&root)));
    granted
}

pub(crate) use misty_core::project::path::within;

pub fn add_project(store: &Store, account: &str, path: &str) -> Result<(), String> {
    let at = now();
    store
        .connect()
        .map_err(text)?
        .execute(
            "INSERT INTO project_folders (account, path, added_at, last_used_at) VALUES (?1, ?2, ?3, ?3)
             ON CONFLICT (account, path) DO UPDATE SET last_used_at = ?3",
            rusqlite::params![account, path, at],
        )
        .map(|_| ())
        .map_err(text)
}

pub(crate) fn remove_project(store: &Store, account: &str, path: &str) -> Result<(), String> {
    store
        .connect()
        .map_err(text)?
        .execute(
            "DELETE FROM project_folders WHERE account = ?1 AND path = ?2",
            [account, path],
        )
        .map(|_| ())
        .map_err(text)
}

pub fn forget_chat(store: &Store, account: &str, conversation: &str) -> Result<(), String> {
    let mut db = store.connect().map_err(text)?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(text)?;
    tx.execute(
        "DELETE FROM engine_sessions WHERE account = ?1 AND conversation_id = ?2",
        [account, conversation],
    )
    .map_err(text)?;
    tx.commit().map_err(text)
}

pub fn session(
    store: &Store,
    account: &str,
    conversation: &str,
    engine: &str,
    folder: &str,
) -> Option<String> {
    store
        .connect()
        .ok()?
        .query_row(
            "SELECT session_id FROM engine_sessions
             WHERE account = ?1 AND conversation_id = ?2 AND engine = ?3 AND folder = ?4",
            [account, conversation, engine, folder],
            |row| row.get::<_, String>(0),
        )
        .ok()
}

pub(crate) fn session_for_chat(
    store: &Store,
    account: &str,
    conversation: &str,
    engine: &str,
) -> Option<(String, String)> {
    store
        .connect()
        .ok()?
        .query_row(
            "SELECT session_id, folder FROM engine_sessions
             WHERE account = ?1 AND conversation_id = ?2 AND engine = ?3",
            [account, conversation, engine],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .ok()
}

pub(crate) fn latest_session_for_chat(
    store: &Store,
    account: &str,
    conversation: &str,
) -> Option<(String, String, String)> {
    store
        .connect()
        .ok()?
        .query_row(
            "SELECT engine, session_id, folder FROM engine_sessions
             WHERE account = ?1 AND conversation_id = ?2
             ORDER BY updated_at DESC LIMIT 1",
            [account, conversation],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .ok()
}

pub(crate) fn keep_run_session(
    store: &Store,
    account: &str,
    conversation: &str,
    engine: &str,
    folder: &str,
    session: &str,
) -> Result<(), String> {
    let mut db = store.connect().map_err(text)?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(text)?;
    write_session(&tx, account, conversation, engine, folder, session)?;
    tx.commit().map_err(text)
}

fn write_session(
    conn: &rusqlite::Connection,
    account: &str,
    conversation: &str,
    engine: &str,
    folder: &str,
    session: &str,
) -> Result<(), String> {
    conn.execute(
            "INSERT INTO engine_sessions (account, conversation_id, engine, session_id, folder, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (account, conversation_id, engine)
             DO UPDATE SET session_id = ?4, folder = ?5, updated_at = ?6",
            rusqlite::params![account, conversation, engine, session, folder, now()],
        )
        .map(|_| ())
        .map_err(text)
}

pub fn forget_session(store: &Store, account: &str, conversation: &str) -> Result<(), String> {
    store
        .connect()
        .map_err(text)?
        .execute(
            "DELETE FROM engine_sessions WHERE account = ?1 AND conversation_id = ?2",
            [account, conversation],
        )
        .map(|_| ())
        .map_err(text)
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
