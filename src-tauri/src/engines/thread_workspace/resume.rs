//! Native CLI session resume binding adapted from T3 AgentSessionImporter.ts (3230a8a3).
//! Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
//! Keeps native provider session IDs, transcripts, and cursors strictly on this device.
use super::{
    binding::{self, Key},
    resume_check::{
        acquire_source_lock, begin_attempt, classify_existing, classify_thread_list, clear_attempt,
        forget_conn_if_revision, ExistingAction, LocalState, ThreadListState,
    },
    verify, Snapshot, Target, CHANGED, GRANT,
};
use crate::{
    app::runtime::MistyRuntime,
    browser::{app_windows, profiles},
    engines::providers::{
        session_history::{self, cursor::Cursor},
        BoundSession,
    },
    repository::commands,
};
use reqwest::Method;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use storage::store::Store;
use tauri::{Manager, Runtime, Webview};

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BindSessionRequest {
    pub account: String,
    pub profile: String,
    pub window_id: String,
    pub space_id: String,
    pub project_id: String,
    pub folder: String,
    pub remote_key: String,
    pub engine: String,
    pub session_id: String,
    pub channel_id: String,
    pub agent_id: String,
    pub device_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoundSessionResult {
    pub thread_id: String,
    pub channel_id: String,
    pub agent_id: String,
    pub created: bool,
}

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

pub(super) fn ensure_tables(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS engine_thread_workspaces(
            account TEXT NOT NULL, thread_id TEXT NOT NULL, owner TEXT NOT NULL, snapshot TEXT NOT NULL,
            PRIMARY KEY(account, thread_id));
         CREATE TABLE IF NOT EXISTS engine_thread_native_sessions(
            account TEXT NOT NULL, thread_id TEXT NOT NULL, engine TEXT NOT NULL,
            session_id TEXT NOT NULL, owner TEXT NOT NULL, project_id TEXT NOT NULL,
            folder TEXT NOT NULL, cursor TEXT NOT NULL, revision TEXT NOT NULL,
            PRIMARY KEY(account, thread_id));
         CREATE UNIQUE INDEX IF NOT EXISTS engine_thread_native_sessions_source
            ON engine_thread_native_sessions(account, engine, session_id);
         CREATE TABLE IF NOT EXISTS engine_thread_native_session_attempts(
            account TEXT NOT NULL, engine TEXT NOT NULL, session_id TEXT NOT NULL,
            attempt_key TEXT NOT NULL, scope TEXT NOT NULL, profile TEXT NOT NULL,
            space_id TEXT NOT NULL, channel_id TEXT NOT NULL, agent_id TEXT NOT NULL,
            device_id TEXT NOT NULL, project_id TEXT NOT NULL, folder TEXT NOT NULL,
            PRIMARY KEY(account, engine, session_id));",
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

pub(crate) fn is_native_bound(db: &Store, account: &str, thread: &str) -> bool {
    db.connect()
        .is_ok_and(|conn| is_native_bound_conn(&conn, account, thread))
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

pub(super) fn load_by_source(
    conn: &Connection,
    account: &str,
    engine: &str,
    session_id: &str,
) -> Result<Option<StoredBinding>, String> {
    if !table_exists(conn)? {
        return Ok(None);
    }
    let row = conn
        .query_row(
            "SELECT owner, engine, project_id, folder, cursor, revision
             FROM engine_thread_native_sessions
             WHERE account=?1 AND engine=?2 AND session_id=?3",
            [account, engine, session_id],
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
    parse_row(owner, engine, project_id, folder, cursor, revision).map(Some)
}

fn load_for_scope(
    db: &Store,
    account: &str,
    server: &str,
    profile: &str,
    space_id: &str,
    device_id: &str,
    project_id: &str,
    folder: &str,
) -> Result<Vec<StoredBinding>, String> {
    let conn = db.connect().map_err(|_| CHANGED)?;
    if !table_exists(&conn)? {
        return Ok(Vec::new());
    }
    let mut stmt = conn
        .prepare(
            "SELECT owner, engine, project_id, folder, cursor, revision
             FROM engine_thread_native_sessions
             WHERE account=?1 AND project_id=?2 AND folder=?3",
        )
        .map_err(|_| CHANGED)?;
    let rows = stmt
        .query_map([account, project_id, folder], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
            ))
        })
        .map_err(|_| CHANGED)?;
    let mut out = Vec::new();
    for item in rows {
        let Ok((owner, engine, proj, dir, cursor, rev)) = item else {
            continue;
        };
        let Ok(parsed) = parse_row(owner, engine, proj, dir, cursor, rev) else {
            continue;
        };
        if parsed.owner.scope == server
            && parsed.owner.account == account
            && parsed.owner.profile == profile
            && parsed.owner.space == space_id
            && parsed.owner.device == device_id
        {
            out.push(parsed);
        }
    }
    Ok(out)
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

fn verify_project(projects: &Value, account: &str, space_id: &str, project_id: &str) -> Result<(), String> {
    let project = verify::unique(&projects["projects"], project_id)?;
    if project["space_id"] != space_id
        || !project["archived_at"].is_null()
        || project["owner_user_id"] != account
        || !matches!(project["role"].as_str(), Some("member" | "admin"))
    {
        return Err(GRANT.into());
    }
    Ok(())
}

fn verify_private_channel(
    spaces: &Value,
    conversations: &Value,
    account: &str,
    space_id: &str,
    channel_id: &str,
    agent_id: &str,
) -> Result<(), String> {
    if channel_id.starts_with("personal_agent_") {
        return Err(CHANGED.into());
    }
    let dummy = super::Owner {
        account: account.to_owned(),
        profile: String::new(),
        window_id: String::new(),
        space_id: space_id.to_owned(),
        channel_id: channel_id.to_owned(),
        thread_id: String::new(),
        agent_id: agent_id.to_owned(),
        device_id: String::new(),
        last_seq: 0,
        session_version: 0,
    };
    dummy.private(spaces, conversations)
}

enum CreateThreadError {
    Definitive,
    Ambiguous,
}

pub(super) async fn create_empty_thread(
    server: &crate::server_api::Server,
    account: &str,
    space_id: &str,
    channel_id: &str,
) -> Result<String, String> {
    create_empty_thread_with_key(server, account, space_id, channel_id, None)
        .await
        .map_err(|_| CHANGED.into())
}

async fn create_empty_thread_with_key(
    server: &crate::server_api::Server,
    account: &str,
    space_id: &str,
    channel_id: &str,
    idempotency_key: Option<&str>,
) -> Result<String, CreateThreadError> {
    let path = format!("/spaces/{space_id}/conversations/{channel_id}/agent-threads");
    let headers: Vec<(&str, &str)> = idempotency_key
        .map(|key| vec![("Idempotency-Key", key)])
        .unwrap_or_default();
    let response: Value = server
        .json_with_headers(
            Method::POST,
            &path,
            Some(json!({ "open": false, "imported": false })),
            &headers,
        )
        .await
        .map_err(|err| {
            if (400..500).contains(&err.status)
                && !matches!(err.status, 408 | 429)
                && (err.status != 409 || err.code == "limit_reached")
            {
                CreateThreadError::Definitive
            } else {
                CreateThreadError::Ambiguous
            }
        })?;
    let thread_id = response["id"]
        .as_str()
        .filter(|id| app_windows::valid_key(id))
        .ok_or(CreateThreadError::Ambiguous)?;
    if response["space_id"] != space_id
        || response["conversation_id"] != channel_id
        || response["maker_user_id"] != account
        || response["imported"] != false
        || response["importing"] != false
        || response["last_seq"] != 0
        || response["session_version"] != 0
        || response["queued"] != 0
        || response["environment_revision"] != 0
        || !response["lease_user_id"].is_null()
        || !response["run_message_id"].is_null()
        || !response["active_turn_id"].is_null()
        || !response["run_sender_user_id"].is_null()
        || !response["members"]
            .as_array()
            .is_some_and(|a| a.iter().all(|id| id == account))
    {
        return Err(CreateThreadError::Ambiguous);
    }
    Ok(thread_id.to_owned())
}

pub(super) fn commit_binding(
    db: &Store,
    key: &Key,
    project_id: &str,
    folder: &str,
    engine: &str,
    cursor: &Cursor,
    protected: &[PathBuf],
    check: impl Fn() -> Result<(), String>,
) -> Result<(), String> {
    let target = Target::Project {
        project_id: project_id.to_owned(),
        folder: folder.to_owned(),
    };
    target.validate()?;
    let mut conn = db.connect().map_err(|_| CHANGED)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| CHANGED)?;
    check()?;
    binding::approved(&tx, &key.account, folder, protected)?;
    ensure_tables(&tx)?;
    if load_by_source(&tx, &key.account, engine, &cursor.id)?.is_some() {
        return Err(CHANGED.into());
    }
    let snapshot = Snapshot {
        revision: uuid::Uuid::new_v4().to_string(),
        target,
    };
    let owner_json = serde_json::to_string(key).map_err(|_| CHANGED)?;
    let snapshot_json = serde_json::to_string(&snapshot).map_err(|_| CHANGED)?;
    let cursor_json = serde_json::to_string(cursor).map_err(|_| CHANGED)?;
    tx.execute(
        "INSERT INTO engine_thread_workspaces(account,thread_id,owner,snapshot) VALUES(?1,?2,?3,?4)
         ON CONFLICT(account,thread_id) DO UPDATE SET owner=excluded.owner,snapshot=excluded.snapshot",
        params![key.account, key.thread, owner_json, snapshot_json],
    )
    .map_err(|_| CHANGED)?;
    tx.execute(
        "INSERT INTO engine_thread_native_sessions
         (account,thread_id,engine,session_id,owner,project_id,folder,cursor,revision)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![
            key.account,
            key.thread,
            engine,
            cursor.id,
            owner_json,
            project_id,
            folder,
            cursor_json,
            snapshot.revision
        ],
    )
    .map_err(|_| CHANGED)?;
    tx.execute(
        "DELETE FROM engine_sessions WHERE account=?1 AND conversation_id=?2",
        [&key.account, &key.thread],
    )
    .map_err(|_| CHANGED)?;
    tx.execute(
        "DELETE FROM engine_thread_native_session_attempts
         WHERE account=?1 AND engine=?2 AND session_id=?3",
        [&key.account, engine, &cursor.id],
    )
    .map_err(|_| CHANGED)?;
    check()?;
    tx.commit().map_err(|_| CHANGED)?;
    Ok(())
}

pub(crate) async fn discover_bound<R: Runtime>(
    webview: &Webview<R>,
    scope: &session_history::Scope,
    project_id: &str,
    mut result: session_history::ResultSet,
) -> Result<session_history::ResultSet, String> {
    if !app_windows::valid_key(project_id) {
        return Err(CHANGED.into());
    }
    let epoch = profiles::account_epoch();
    let server_scope = app_windows::current_scope();
    scope.window(webview.label(), epoch, &server_scope)?;
    let Some((device_id, _)) = crate::server_api::device() else {
        return Ok(result);
    };
    let db = webview.state::<MistyRuntime>().environment.store();
    let (acc, srv, prof, spc, dev, proj, dir) = (
        scope.account.clone(),
        server_scope.clone(),
        scope.profile.clone(),
        scope.space_id.clone(),
        device_id,
        project_id.to_owned(),
        scope.folder.clone(),
    );
    let stored = super::super::commands::blocking(move || {
        load_for_scope(&db, &acc, &srv, &prof, &spc, &dev, &proj, &dir)
    })
    .await?;
    if stored.is_empty() {
        return Ok(result);
    }
    let by_source: HashMap<(String, String), StoredBinding> = stored
        .into_iter()
        .map(|b| ((b.engine.clone(), b.cursor.id.clone()), b))
        .collect();
    let candidates: Vec<(usize, StoredBinding)> = result
        .rows
        .iter()
        .enumerate()
        .filter_map(|(idx, row)| {
            let native_id = row.native_id.as_ref()?;
            let bound = by_source.get(&(row.engine.clone(), native_id.clone()))?;
            Some((idx, bound.clone()))
        })
        .collect();
    if candidates.is_empty() {
        return Ok(result);
    }
    let db = webview.state::<MistyRuntime>().environment.store();
    let verified_local: Vec<(usize, StoredBinding)> = super::super::commands::blocking(move || {
        let mut ok = Vec::new();
        for (idx, bound) in candidates {
            let Ok(snap) = binding::read(&db, &bound.owner) else {
                continue;
            };
            let expected_target = Target::Project {
                project_id: bound.project_id.clone(),
                folder: bound.folder.clone(),
            };
            if snap.revision == bound.revision
                && snap.target == expected_target
                && bound.cursor.verify(&bound.engine, &bound.folder).is_ok()
            {
                ok.push((idx, bound));
            }
        }
        Ok(ok)
    })
    .await?;
    if verified_local.is_empty() {
        return Ok(result);
    }
    let Ok(server) = crate::server_api::active_for_scope(&server_scope) else {
        return Ok(result);
    };
    let base = format!("/spaces/{}", scope.space_id);
    let Ok(spaces) = server.json::<Value>(Method::GET, "/spaces", None).await else {
        return Ok(result);
    };
    let Ok(conversations) = server
        .json::<Value>(Method::GET, &format!("{base}/conversations"), None)
        .await
    else {
        return Ok(result);
    };
    let Ok(projects) = server
        .json::<Value>(Method::GET, &format!("{base}/projects"), None)
        .await
    else {
        return Ok(result);
    };
    if verify_project(&projects, &scope.account, &scope.space_id, project_id).is_err() {
        return Ok(result);
    }
    let mut channel_threads: HashMap<String, Option<Value>> = HashMap::new();
    for (idx, bound) in verified_local {
        if verify_private_channel(
            &spaces,
            &conversations,
            &scope.account,
            &scope.space_id,
            &bound.owner.channel,
            &bound.owner.agent,
        )
        .is_err()
        {
            continue;
        }
        let rows = if let Some(cached) = channel_threads.get(&bound.owner.channel) {
            cached.as_ref()
        } else {
            let fetched = server
                .json::<Value>(
                    Method::GET,
                    &format!("{base}/conversations/{}/agent-threads", bound.owner.channel),
                    None,
                )
                .await
                .ok();
            channel_threads.insert(bound.owner.channel.clone(), fetched);
            channel_threads
                .get(&bound.owner.channel)
                .and_then(|v| v.as_ref())
        };
        if let Some(rows) = rows {
            if matches!(
                classify_thread_list(
                    rows,
                    &scope.account,
                    &scope.space_id,
                    &bound.owner.channel,
                    &bound.owner.thread,
                ),
                ThreadListState::Live
            ) {
                result.rows[idx].bound = Some(BoundSession {
                    thread_id: bound.owner.thread.clone(),
                    channel_id: bound.owner.channel.clone(),
                    agent_id: bound.owner.agent.clone(),
                });
            }
        }
    }
    scope.window(webview.label(), epoch, &server_scope)?;
    Ok(result)
}

#[derive(Clone)]
pub(super) struct BindTarget {
    pub server_scope: String,
    pub account: String,
    pub profile: String,
    pub space_id: String,
    pub project_id: String,
    pub folder: String,
    pub engine: String,
    pub channel_id: String,
    pub agent_id: String,
    pub device_id: String,
    pub cursor: Cursor,
}

pub(super) async fn bind_session_core<F>(
    db: &Store,
    server: &crate::server_api::Server,
    target: &BindTarget,
    protected: &[PathBuf],
    check: F,
) -> Result<BoundSessionResult, String>
where
    F: Fn() -> Result<(), String> + Clone + Send + 'static,
{
    let _source_guard =
        acquire_source_lock(&target.account, &target.engine, &target.cursor.id).await;
    check()?;
    let base = format!("/spaces/{}", target.space_id);
    let spaces: Value = server
        .json(Method::GET, "/spaces", None)
        .await
        .map_err(|_| CHANGED)?;
    let conversations: Value = server
        .json(Method::GET, &format!("{base}/conversations"), None)
        .await
        .map_err(|_| CHANGED)?;
    verify_private_channel(
        &spaces,
        &conversations,
        &target.account,
        &target.space_id,
        &target.channel_id,
        &target.agent_id,
    )?;
    let projects: Value = server
        .json(Method::GET, &format!("{base}/projects"), None)
        .await
        .map_err(|_| CHANGED)?;
    verify_project(&projects, &target.account, &target.space_id, &target.project_id)?;

    let db_load = db.clone();
    let (acc, eng, cid) = (
        target.account.clone(),
        target.engine.clone(),
        target.cursor.id.clone(),
    );
    let existing = super::super::commands::blocking(move || {
        let conn = db_load.connect().map_err(|_| CHANGED)?;
        load_by_source(&conn, &acc, &eng, &cid)
    })
    .await?;

    if let Some(bound) = existing {
        let same_scope = bound.owner.scope == target.server_scope
            && bound.owner.profile == target.profile
            && bound.owner.space == target.space_id
            && bound.owner.device == target.device_id
            && bound.project_id == target.project_id
            && bound.folder == target.folder;
        let expected_target = Target::Project {
            project_id: bound.project_id.clone(),
            folder: bound.folder.clone(),
        };
        let local = if same_scope {
            let db_check = db.clone();
            let owner_check = bound.owner.clone();
            let rev_check = bound.revision.clone();
            let target_check = expected_target.clone();
            super::super::commands::blocking(move || {
                Ok(match binding::read(&db_check, &owner_check) {
                    Ok(snap) if snap.revision == rev_check && snap.target == target_check => {
                        LocalState::Matching
                    }
                    Ok(_) => LocalState::Detached,
                    Err(_) => LocalState::Unknown,
                })
            })
            .await?
        } else {
            LocalState::Unknown
        };
        let channel_live = same_scope
            && local == LocalState::Matching
            && verify_private_channel(
                &spaces,
                &conversations,
                &target.account,
                &target.space_id,
                &bound.owner.channel,
                &bound.owner.agent,
            )
            .is_ok();
        let thread_state = if channel_live {
            let fetched = server
                .json::<Value>(
                    Method::GET,
                    &format!("{base}/conversations/{}/agent-threads", bound.owner.channel),
                    None,
                )
                .await;
            Some(match fetched {
                Ok(rows) => classify_thread_list(
                    &rows,
                    &target.account,
                    &target.space_id,
                    &bound.owner.channel,
                    &bound.owner.thread,
                ),
                Err(_) => ThreadListState::Unknown,
            })
        } else {
            None
        };
        match classify_existing(same_scope, local, channel_live, thread_state) {
            ExistingAction::ReuseLive => {
                check()?;
                return Ok(BoundSessionResult {
                    thread_id: bound.owner.thread,
                    channel_id: bound.owner.channel,
                    agent_id: bound.owner.agent,
                    created: false,
                });
            }
            ExistingAction::FailSafely => return Err(CHANGED.into()),
            action @ (ExistingAction::CleanDetached | ExistingAction::CleanDeleted) => {
                let expect_detached = matches!(action, ExistingAction::CleanDetached);
                let _thread_guard = binding::reserve(&bound.owner.account, &bound.owner.thread)?;
                let db_clean = db.clone();
                let owner_clean = bound.owner.clone();
                let rev_clean = bound.revision.clone();
                super::super::commands::blocking(move || {
                    let mut conn = db_clean.connect().map_err(|_| CHANGED)?;
                    forget_conn_if_revision(
                        &mut conn,
                        &owner_clean,
                        &expected_target,
                        &rev_clean,
                        expect_detached,
                    )
                })
                .await?;
            }
        }
    }

    check()?;
    let db_attempt = db.clone();
    let target_attempt = target.clone();
    let attempt_key =
        super::super::commands::blocking(move || begin_attempt(&db_attempt, &target_attempt))
            .await?;

    let thread_id = match create_empty_thread_with_key(
        server,
        &target.account,
        &target.space_id,
        &target.channel_id,
        Some(&attempt_key),
    )
    .await
    {
        Ok(id) => id,
        Err(CreateThreadError::Definitive) => {
            let db_clear = db.clone();
            let (acc, eng, cid, key_clear) = (
                target.account.clone(),
                target.engine.clone(),
                target.cursor.id.clone(),
                attempt_key,
            );
            let _ = super::super::commands::blocking(move || {
                clear_attempt(&db_clear, &acc, &eng, &cid, &key_clear)
            })
            .await;
            return Err(CHANGED.into());
        }
        Err(CreateThreadError::Ambiguous) => return Err(CHANGED.into()),
    };

    let key = Key {
        scope: target.server_scope.clone(),
        account: target.account.clone(),
        profile: target.profile.clone(),
        space: target.space_id.clone(),
        channel: target.channel_id.clone(),
        thread: thread_id.clone(),
        agent: target.agent_id.clone(),
        device: target.device_id.clone(),
    };
    let db_commit = db.clone();
    let protected_vec = protected.to_vec();
    let project_id = target.project_id.clone();
    let folder = target.folder.clone();
    let engine = target.engine.clone();
    let cursor_for_commit = target.cursor.clone();
    let check_commit = check.clone();
    let committed = super::super::commands::blocking(move || {
        commit_binding(
            &db_commit,
            &key,
            &project_id,
            &folder,
            &engine,
            &cursor_for_commit,
            &protected_vec,
            check_commit,
        )
    })
    .await;
    if let Err(err) = committed {
        let delete_path = format!(
            "{base}/conversations/{}/agent-threads/{thread_id}",
            target.channel_id
        );
        if server.send(Method::DELETE, &delete_path, None).await.is_ok() {
            let db_clear = db.clone();
            let (acc, eng, cid, key_clear) = (
                target.account.clone(),
                target.engine.clone(),
                target.cursor.id.clone(),
                attempt_key,
            );
            let _ = super::super::commands::blocking(move || {
                clear_attempt(&db_clear, &acc, &eng, &cid, &key_clear)
            })
            .await;
        }
        return Err(err);
    }
    check()?;
    Ok(BoundSessionResult {
        thread_id,
        channel_id: target.channel_id.clone(),
        agent_id: target.agent_id.clone(),
        created: true,
    })
}

pub(super) async fn bind_session<R: Runtime>(
    webview: Webview<R>,
    request: BindSessionRequest,
) -> Result<BoundSessionResult, String> {
    crate::project::person_window(&webview)?;
    if !matches!(request.engine.as_str(), "claude" | "codex")
        || request.session_id.len() != 64
        || !request.session_id.bytes().all(|b| b.is_ascii_hexdigit())
        || ![
            &request.account,
            &request.profile,
            &request.window_id,
            &request.space_id,
            &request.project_id,
            &request.channel_id,
            &request.agent_id,
            &request.device_id,
        ]
        .into_iter()
        .all(|id| app_windows::valid_key(id))
        || crate::server_api::device().map(|d| d.0).as_deref() != Some(request.device_id.as_str())
    {
        return Err(CHANGED.into());
    }
    let epoch = profiles::account_epoch();
    let server_scope = app_windows::current_scope();
    let scope = session_history::Scope {
        account: request.account.clone(),
        profile: request.profile.clone(),
        window_id: request.window_id.clone(),
        space_id: request.space_id.clone(),
        remote_key: request.remote_key.clone(),
        folder: request.folder.clone(),
    };
    scope.window(webview.label(), epoch, &server_scope)?;
    let scanned = scope
        .read(
            &webview,
            Some((request.engine.clone(), request.session_id.clone())),
            false,
        )
        .await?;
    let cursor = scanned.cursor.ok_or(CHANGED)?;
    cursor.verify(&request.engine, &request.folder)?;

    let server = crate::server_api::active_for_scope(&server_scope)?;
    let runtime = webview.state::<MistyRuntime>();
    let db = runtime.environment.store();
    let protected = commands::protected(&runtime);
    let target = BindTarget {
        server_scope: server_scope.clone(),
        account: request.account,
        profile: request.profile,
        space_id: request.space_id,
        project_id: request.project_id,
        folder: request.folder.clone(),
        engine: request.engine.clone(),
        channel_id: request.channel_id,
        agent_id: request.agent_id,
        device_id: request.device_id,
        cursor: cursor.clone(),
    };
    let label = webview.label().to_owned();
    let check_scope = scope.clone();
    let check_server = server_scope;
    let check_cursor = cursor;
    let check_engine = request.engine;
    let check_folder = request.folder;
    bind_session_core(&db, &server, &target, &protected, move || {
        check_scope.window(&label, epoch, &check_server)?;
        check_cursor.verify(&check_engine, &check_folder)
    })
    .await
}
