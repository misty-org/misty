//! Native CLI session resume binding adapted from T3 AgentSessionImporter.ts (3230a8a3).
//! Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
//! Keeps native provider session IDs, transcripts, and cursors strictly on this device.
use super::{
    binding::Key


, Snapshot, Target, CHANGED,
};
use crate::


engines::providers::
session_history::cursor::Cursor


;

use rusqlite::{Connection, OptionalExtension};


use std::

path::Path
;
use storage::store::Store;


#[derive(Clone)]
pub(super) struct StoredBinding {
    pub owner: Key,
    pub engine: String,
    pub project_id: String,
    pub folder: String,
    pub cursor: Cursor,
    pub revision: String,
}

fn table_exists(conn: &Connection) -> Result<bool, String> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema
           WHERE type='table' AND name='engine_thread_native_sessions')",
        [],
        |r| r.get(0),
    )
    .map_err(|_| CHANGED.to_string())
}

pub(super) fn forget_conn(conn: &Connection, account: &str, thread: &str) -> Result<(), String> {
    if table_exists(conn)? {
        conn.execute(
            "DELETE FROM engine_thread_native_sessions WHERE account=?1 AND thread_id=?2",
            [account, thread],
        )
        .map_err(|_| CHANGED)?;
    }
    Ok(())
}

pub(crate) fn is_native_bound_conn(conn: &Connection, account: &str, thread: &str) -> bool {
    let Ok(true) = table_exists(conn) else {
        return false;
    };
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM engine_thread_native_sessions WHERE account=?1 AND thread_id=?2)",
        [account, thread],
        |r| r.get::<_, bool>(0),
    )
    .unwrap_or(false)
}

fn parse_row(
    owner_json: String,
    engine: String,
    project_id: String,
    folder: String,
    cursor_json: String,
    revision: String,
) -> Result<StoredBinding, String> {
    let owner: Key = serde_json::from_str(&owner_json).map_err(|_| CHANGED)?;
    let cursor: Cursor = serde_json::from_str(&cursor_json).map_err(|_| CHANGED)?;
    if !matches!(engine.as_str(), "claude" | "codex") || revision.is_empty() {
        return Err(CHANGED.into());
    }
    Ok(StoredBinding {
        owner,
        engine,
        project_id,
        folder,
        cursor,
        revision,
    })
}

pub(super) fn load_by_thread(
    conn: &Connection,
    account: &str,
    thread: &str,
) -> Result<Option<StoredBinding>, String> {
    if !table_exists(conn)? {
        return Ok(None);
    }
    let row = conn
        .query_row(
            "SELECT owner, engine, project_id, folder, cursor, revision
             FROM engine_thread_native_sessions
             WHERE account=?1 AND thread_id=?2",
            [account, thread],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ))
            },
        )
        .optional()
        .map_err(|_| CHANGED)?;
    let Some((owner, engine, project_id, folder, cursor, revision)) = row else {
        return Ok(None);
    };
    let parsed = parse_row(owner, engine, project_id, folder, cursor, revision)?;
    if parsed.owner.account != account || parsed.owner.thread != thread {
        return Err(CHANGED.into());
    }
    Ok(Some(parsed))
}

pub(super) fn resolve_native(
    db: &Store,
    key: &Key,
    snapshot: &Snapshot,
    engine: &str,
    folder: &Path,
) -> Result<Option<String>, String> {
    resolve_native_with(db, key, snapshot, engine, folder, |cursor, eng, dir| {
        cursor.verify(eng, dir)
    })
}

pub(super) fn resolve_native_with(
    db: &Store,
    key: &Key,
    snapshot: &Snapshot,
    engine: &str,
    folder: &Path,
    verify_cursor: impl FnOnce(&Cursor, &str, &str) -> Result<(), String>,
) -> Result<Option<String>, String> {
    let conn = db.connect().map_err(|_| CHANGED)?;
    let Some(bound) = load_by_thread(&conn, &key.account, &key.thread)? else {
        return Ok(None);
    };
    if snapshot.revision.starts_with("reset-")
        || bound.owner != *key
        || bound.revision != snapshot.revision
        || bound.engine != engine
    {
        return Err(CHANGED.into());
    }
    let Target::Project {
        project_id,
        folder: target_folder,
    } = &snapshot.target
    else {
        return Err(CHANGED.into());
    };
    let folder_str = folder.to_string_lossy();
    if project_id != &bound.project_id
        || target_folder != &bound.folder
        || folder_str.as_ref() != bound.folder
    {
        return Err(CHANGED.into());
    }
    verify_cursor(&bound.cursor, &bound.engine, &bound.folder)?;
    Ok(Some(bound.cursor.id))
}

