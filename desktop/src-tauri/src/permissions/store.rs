use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use tauri::{AppHandle, Manager};

use crate::permissions::Backing;

pub(super) fn read_answer(connection: &Connection, scope: &str) -> rusqlite::Result<bool> {
    let document: Option<String> = connection
        .query_row(
            "SELECT document FROM settings_state WHERE scope = ?1",
            [scope],
            |row| row.get(0),
        )
        .optional()?;
    Ok(document.as_deref() == Some("true"))
}

pub(super) fn write_answer(connection: &Connection, scope: &str, on: bool) -> rusqlite::Result<()> {
    connection.execute(
        "INSERT INTO settings_state (scope, revision, document) VALUES (?1, 1, ?2)
         ON CONFLICT(scope) DO UPDATE SET revision = revision + 1, document = excluded.document",
        params![scope, if on { "true" } else { "false" }],
    )?;
    Ok(())
}

pub(super) fn connect(app: &AppHandle) -> Option<Connection> {
    let backing = app.try_state::<Backing>()?;
    backing.0.connect().ok()
}

pub(super) fn read(app: &AppHandle, scope: &str) -> bool {
    connect(app).is_some_and(|connection| read_answer(&connection, scope).unwrap_or(false))
}

/// Says whether the answer was saved, for the callers that must not lose it.
pub(super) fn write(app: &AppHandle, scope: &str, on: bool) -> bool {
    let saved = connect(app).is_some_and(|connection| write_answer(&connection, scope, on).is_ok());
    if !saved {
        eprintln!("Could not save the answer for {scope}.");
    }
    saved
}

pub(super) fn read_paths(connection: &Connection, scope: &str) -> rusqlite::Result<Vec<PathBuf>> {
    let document: Option<String> = connection
        .query_row(
            "SELECT document FROM settings_state WHERE scope = ?1",
            [scope],
            |row| row.get(0),
        )
        .optional()?;
    Ok(document
        .and_then(|document| serde_json::from_str(&document).ok())
        .unwrap_or_default())
}

pub(super) fn add_path(
    connection: &mut Connection,
    scope: &str,
    path: &Path,
) -> rusqlite::Result<()> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut paths = read_paths(&transaction, scope)?;
    if !paths.iter().any(|kept| kept == path) {
        paths.push(path.to_path_buf());
        transaction.execute(
            "INSERT INTO settings_state (scope, revision, document) VALUES (?1, 1, ?2)
             ON CONFLICT(scope) DO UPDATE SET revision = revision + 1, document = excluded.document",
            params![scope, serde_json::json!(paths).to_string()],
        )?;
    }
    transaction.commit()
}
