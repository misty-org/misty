//! Explicit 3-state classification, per-source lock, and pending-attempt state for native rebinds.
//! Never delete a binding on unknown, denied, wrong-scope, incomplete, or transport failures.
use super::{
    binding::{self, Key},
    resume::{ensure_tables, load_by_source, load_by_thread, BindTarget},
    Target, CHANGED,
};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, Weak},
};
use storage::store::Store;

type SourceKey = (String, String, String);
static SOURCE_LOCKS: LazyLock<Mutex<HashMap<SourceKey, Weak<tokio::sync::Mutex<()>>>>> =
    LazyLock::new(Default::default);

pub(super) struct SourceLockGuard {
    _guard: tokio::sync::OwnedMutexGuard<()>,
}

pub(super) async fn acquire_source_lock(
    account: &str,
    engine: &str,
    session_id: &str,
) -> SourceLockGuard {
    let key = (account.to_owned(), engine.to_owned(), session_id.to_owned());
    let mutex = {
        let mut map = SOURCE_LOCKS.lock().unwrap_or_else(|p| p.into_inner());
        map.retain(|_, entry| entry.strong_count() > 0);
        if let Some(existing) = map.get(&key).and_then(Weak::upgrade) {
            existing
        } else {
            let created = Arc::new(tokio::sync::Mutex::new(()));
            map.insert(key, Arc::downgrade(&created));
            created
        }
    };
    SourceLockGuard {
        _guard: mutex.lock_owned().await,
    }
}

fn attempts_table_exists(conn: &Connection) -> Result<bool, String> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema
           WHERE type='table' AND name='engine_thread_native_session_attempts')",
        [],
        |r| r.get(0),
    )
    .map_err(|_| CHANGED.to_string())
}

pub(super) fn forget_conn_if_revision(
    conn: &mut Connection,
    owner: &Key,
    expected_target: &Target,
    expected_revision: &str,
    expect_detached: bool,
) -> Result<(), String> {
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| CHANGED)?;
    let Some(current_native) = load_by_thread(&tx, &owner.account, &owner.thread)? else {
        return Err(CHANGED.into());
    };
    if current_native.revision != expected_revision || current_native.owner != *owner {
        return Err(CHANGED.into());
    }
    let snap = binding::current(&tx, owner)?;
    let matches_workspace = snap.revision == expected_revision && snap.target == *expected_target;
    if expect_detached == matches_workspace {
        return Err(CHANGED.into());
    }
    let deleted = tx
        .execute(
            "DELETE FROM engine_thread_native_sessions
             WHERE account=?1 AND thread_id=?2 AND revision=?3",
            [&owner.account, &owner.thread, expected_revision],
        )
        .map_err(|_| CHANGED)?;
    if deleted != 1 {
        return Err(CHANGED.into());
    }
    tx.commit().map_err(|_| CHANGED)?;
    Ok(())
}

pub(super) fn begin_attempt(db: &Store, target: &BindTarget) -> Result<String, String> {
    let mut conn = db.connect().map_err(|_| CHANGED)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| CHANGED)?;
    ensure_tables(&tx)?;
    if load_by_source(&tx, &target.account, &target.engine, &target.cursor.id)?.is_some() {
        return Err(CHANGED.into());
    }
    let existing = tx
        .query_row(
            "SELECT attempt_key, scope, profile, space_id, channel_id, agent_id, device_id, project_id, folder
             FROM engine_thread_native_session_attempts
             WHERE account=?1 AND engine=?2 AND session_id=?3",
            [&target.account, &target.engine, &target.cursor.id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                ))
            },
        )
        .optional()
        .map_err(|_| CHANGED)?;
    if let Some((key, scope, profile, space, channel, agent, device, project, folder)) = existing {
        if scope == target.server_scope
            && profile == target.profile
            && space == target.space_id
            && channel == target.channel_id
            && agent == target.agent_id
            && device == target.device_id
            && project == target.project_id
            && folder == target.folder
        {
            return Ok(key);
        }
        return Err(CHANGED.into());
    }
    let attempt_key = format!("native_bind_{}", uuid::Uuid::new_v4());
    tx.execute(
        "INSERT INTO engine_thread_native_session_attempts
         (account, engine, session_id, attempt_key, scope, profile, space_id, channel_id, agent_id, device_id, project_id, folder)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            target.account,
            target.engine,
            target.cursor.id,
            attempt_key,
            target.server_scope,
            target.profile,
            target.space_id,
            target.channel_id,
            target.agent_id,
            target.device_id,
            target.project_id,
            target.folder
        ],
    )
    .map_err(|_| CHANGED)?;
    tx.commit().map_err(|_| CHANGED)?;
    Ok(attempt_key)
}

pub(super) fn clear_attempt(
    db: &Store,
    account: &str,
    engine: &str,
    session_id: &str,
    attempt_key: &str,
) -> Result<(), String> {
    let conn = db.connect().map_err(|_| CHANGED)?;
    if attempts_table_exists(&conn)? {
        conn.execute(
            "DELETE FROM engine_thread_native_session_attempts
             WHERE account=?1 AND engine=?2 AND session_id=?3 AND attempt_key=?4",
            [account, engine, session_id, attempt_key],
        )
        .map_err(|_| CHANGED)?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LocalState {
    Matching,
    Detached,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ThreadListState {
    Live,
    DefinitivelyAbsent,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ExistingAction {
    ReuseLive,
    CleanDetached,
    CleanDeleted,
    FailSafely,
}

pub(super) fn is_incomplete_page(payload: &Value) -> bool {
    let Some(obj) = payload.as_object() else {
        return true;
    };
    const BOOL_FLAGS: [&str; 4] = ["has_more", "hasMore", "truncated", "partial"];
    if BOOL_FLAGS.iter().any(|key| {
        obj.get(*key)
            .is_some_and(|v| !v.is_null() && *v != Value::Bool(false))
    }) {
        return true;
    }
    const CURSORS: [&str; 8] = [
        "next_cursor",
        "nextCursor",
        "next_before",
        "nextBefore",
        "next_after",
        "nextAfter",
        "next_page_token",
        "nextPageToken",
    ];
    CURSORS.iter().any(|key| {
        obj.get(*key)
            .is_some_and(|v| !v.is_null() && v.as_str() != Some(""))
    })
}

pub(super) fn classify_thread_list(
    rows: &Value,
    account: &str,
    space_id: &str,
    channel_id: &str,
    thread_id: &str,
) -> ThreadListState {
    if is_incomplete_page(rows) {
        return ThreadListState::Unknown;
    }
    let Some(items) = rows.get("threads").and_then(Value::as_array) else {
        return ThreadListState::Unknown;
    };
    if !items.iter().all(|row| {
        row.is_object()
            && row
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| !id.is_empty())
    }) {
        return ThreadListState::Unknown;
    }
    let mut matches = items
        .iter()
        .filter(|row| row["id"].as_str() == Some(thread_id));
    let Some(thread) = matches.next() else {
        return ThreadListState::DefinitivelyAbsent;
    };
    if matches.next().is_some() {
        return ThreadListState::Unknown;
    }
    if thread["space_id"] == space_id
        && thread["conversation_id"] == channel_id
        && thread["maker_user_id"] == account
        && thread["imported"] == false
        && thread["importing"] == false
        && thread["environment_revision"] == 0
        && thread["members"]
            .as_array()
            .is_some_and(|a| a.iter().all(|id| id == account))
    {
        ThreadListState::Live
    } else {
        ThreadListState::Unknown
    }
}

pub(super) fn classify_existing(
    same_scope: bool,
    local: LocalState,
    channel_live: bool,
    threads: Option<ThreadListState>,
) -> ExistingAction {
    if !same_scope {
        return ExistingAction::FailSafely;
    }
    match local {
        LocalState::Unknown => ExistingAction::FailSafely,
        LocalState::Detached => ExistingAction::CleanDetached,
        LocalState::Matching => {
            if !channel_live {
                return ExistingAction::FailSafely;
            }
            match threads {
                Some(ThreadListState::Live) => ExistingAction::ReuseLive,
                Some(ThreadListState::DefinitivelyAbsent) => ExistingAction::CleanDeleted,
                Some(ThreadListState::Unknown) | None => ExistingAction::FailSafely,
            }
        }
    }
}
