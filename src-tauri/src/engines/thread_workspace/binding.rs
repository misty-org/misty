//! Compare-and-swap of the local thread binding, modelled on ThreadWorkspaceService.
//! A grant check, the session detach and the new target share one transaction.
use super::*;
use crate::engines::store;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use std::{
    collections::HashSet,
    sync::{LazyLock, Mutex},
};

type Identity = (String, String);
static PENDING: LazyLock<Mutex<HashSet<Identity>>> = LazyLock::new(Default::default);
pub(crate) struct Reservation(Identity);
impl Drop for Reservation {
    fn drop(&mut self) {
        PENDING
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&self.0);
    }
}
pub(crate) fn reserve(account: &str, thread: &str) -> Result<Reservation, String> {
    let id = (account.to_owned(), thread.to_owned());
    if !PENDING.lock().map_err(|_| BUSY)?.insert(id.clone()) {
        return Err(BUSY.into());
    }
    Ok(Reservation(id))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Key {
    pub(super) scope: String,
    pub(super) account: String,
    pub(super) profile: String,
    pub(super) space: String,
    pub(super) channel: String,
    pub(super) thread: String,
    pub(super) agent: String,
    pub(super) device: String,
}
impl Context {
    pub(super) fn key(&self) -> Key {
        let o = &self.owner;
        Key {
            scope: self.scope.clone(),
            account: o.account.clone(),
            profile: o.profile.clone(),
            space: o.space_id.clone(),
            channel: o.channel_id.clone(),
            thread: o.thread_id.clone(),
            agent: o.agent_id.clone(),
            device: o.device_id.clone(),
        }
    }
}
impl Key {
    // Re-registering this machine starts from its ordinary thread folder.
    // Neither the old path nor the old authorization follows the new ID.
    pub(super) fn for_registration(
        mut self,
        key: &Self,
        snapshot: Snapshot,
    ) -> Result<Snapshot, String> {
        let rotated = self.device != key.device;
        self.device.clone_from(&key.device);
        if self != *key {
            return Err(CHANGED.into());
        }
        if !rotated {
            return Ok(snapshot);
        }
        Ok(Snapshot {
            revision: format!("reset-{}", snapshot.revision),
            target: Target::Scratch,
        })
    }

    pub(super) fn owner(&self, window_id: String) -> Owner {
        Owner {
            account: self.account.clone(),
            profile: self.profile.clone(),
            window_id,
            space_id: self.space.clone(),
            channel_id: self.channel.clone(),
            thread_id: self.thread.clone(),
            agent_id: self.agent.clone(),
            device_id: self.device.clone(),
            last_seq: 0,
            session_version: 0,
        }
    }
}

fn initial() -> Snapshot {
    Snapshot {
        revision: "initial".into(),
        target: Target::Scratch,
    }
}

fn exists(conn: &Connection) -> Result<bool, String> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema
           WHERE type='table' AND name='engine_thread_workspaces')",
        [],
        |r| r.get(0),
    )
    .map_err(|_| CHANGED.to_string())
}

pub(crate) fn forget(conn: &Connection, account: &str, thread: &str) -> Result<(), String> {
    if exists(conn)? {
        conn.execute(
            "DELETE FROM engine_thread_workspaces WHERE account=?1 AND thread_id=?2",
            [account, thread],
        )
        .map_err(|_| CHANGED)?;
    }
    super::resume::forget_conn(conn, account, thread)?;
    Ok(())
}

fn load(conn: &Connection, account: &str, thread: &str) -> Result<Option<(Key, Snapshot)>, String> {
    if !exists(conn)? {
        return Ok(None);
    }
    let pair = conn.query_row(
        "SELECT owner, snapshot FROM engine_thread_workspaces WHERE account=?1 AND thread_id=?2",
        [account,thread],|r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))
    ).optional().map_err(|_|CHANGED)?;
    let Some((owner, record)) = pair else {
        return Ok(None);
    };
    let key: Key = serde_json::from_str(&owner).map_err(|_| CHANGED)?;
    let snapshot: Snapshot = serde_json::from_str(&record).map_err(|_| CHANGED)?;
    if key.account != account || key.thread != thread || snapshot.revision.is_empty() {
        return Err(CHANGED.into());
    }
    snapshot.target.validate()?;
    Ok(Some((key, snapshot)))
}

pub(super) fn lookup(
    db: &Store,
    account: &str,
    thread: &str,
) -> Result<Option<(Key, Snapshot)>, String> {
    load(&db.connect().map_err(|_| CHANGED)?, account, thread)
}

pub(super) fn current(conn: &Connection, key: &Key) -> Result<Snapshot, String> {
    match load(conn, &key.account, &key.thread)? {
        Some((owner, snapshot)) => owner.for_registration(key, snapshot),
        None => Ok(initial()),
    }
}

pub(super) fn read(db: &Store, key: &Key) -> Result<Snapshot, String> {
    current(&db.connect().map_err(|_| CHANGED)?, key)
}

pub(super) fn approved(
    conn: &Connection,
    account: &str,
    folder: &str,
    protected: &[PathBuf],
) -> Result<PathBuf, String> {
    let asked = Path::new(folder);
    let path = ::files::fs::canonicalize(asked).map_err(|_| GRANT)?;
    if !::files::fs::is_dir(&path)
        || crate::project::workspace_spelling(asked) != crate::project::workspace_spelling(&path)
        || protected
            .iter()
            .any(|p| store::within(&path, p) || store::within(p, &path))
        || !store::in_linked_project(conn, account, &path).map_err(|_| GRANT)?
    {
        return Err(GRANT.into());
    }
    Ok(path)
}

pub(super) fn change(
    db: &Store,
    key: &Key,
    expected: &Snapshot,
    target: Target,
    protected: &[PathBuf],
    check: impl Fn() -> Result<(), String>,
) -> Result<Snapshot, String> {
    target.validate()?;
    let mut conn = db.connect().map_err(|_| CHANGED)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| CHANGED)?;
    check()?;
    if current(&tx, key)? != *expected {
        return Err(CHANGED.into());
    }
    if let Some(folder) = target.folder() {
        approved(&tx, &key.account, folder, protected)?;
    }
    if target == expected.target {
        return Ok(expected.clone());
    }
    let snapshot = Snapshot {
        revision: uuid::Uuid::new_v4().to_string(),
        target,
    };
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS engine_thread_workspaces(
        account TEXT NOT NULL, thread_id TEXT NOT NULL, owner TEXT NOT NULL, snapshot TEXT NOT NULL,
        PRIMARY KEY(account, thread_id))",
    )
    .map_err(|_| CHANGED)?;
    tx.execute("INSERT INTO engine_thread_workspaces(account,thread_id,owner,snapshot) VALUES(?1,?2,?3,?4)
        ON CONFLICT(account,thread_id) DO UPDATE SET owner=excluded.owner,snapshot=excluded.snapshot",
        params![key.account,key.thread,serde_json::to_string(key).map_err(|_|CHANGED)?,serde_json::to_string(&snapshot).map_err(|_|CHANGED)?]).map_err(|_|CHANGED)?;
    tx.execute(
        "DELETE FROM engine_sessions WHERE account=?1 AND conversation_id=?2",
        [&key.account, &key.thread],
    )
    .map_err(|_| CHANGED)?;
    super::resume::forget_conn(&tx, &key.account, &key.thread)?;
    check()?;
    tx.commit().map_err(|_| CHANGED)?;
    Ok(snapshot)
}

pub(super) fn resolve(
    db: &Store,
    key: &Key,
    snapshot: &Snapshot,
    protected: &[PathBuf],
) -> Result<PathBuf, String> {
    let conn = db.connect().map_err(|_| CHANGED)?;
    if current(&conn, key)? != *snapshot {
        return Err(CHANGED.into());
    }
    match snapshot.target.folder() {
        Some(folder) => approved(&conn, &key.account, folder, protected),
        None => crate::engines::chat_folder::working_folder(db, &key.thread),
    }
}

// A delayed CLI callback must not resurrect a session detached by a move.
pub(crate) fn accepts_session(
    conn: &Connection,
    account: &str,
    thread: &str,
    revision: Option<&str>,
) -> bool {
    match load(conn, account, thread) {
        Ok(None) => revision.is_none(),
        Ok(Some((owner, current))) => {
            let rotated = crate::server_api::device().is_some_and(|(dev, _)| dev != owner.device);
            if rotated {
                revision.and_then(|id| id.strip_prefix("reset-")) == Some(current.revision.as_str())
            } else {
                Some(current.revision.as_str()) == revision
            }
        }
        Err(_) => false,
    }
}

// A synced session references a CLI process on its original machine. After a
// move, keep only a matching local session. Never import the old cwd by ID.
pub(crate) fn allow_adoption(
    db: &Store,
    account: &str,
    thread: &str,
    engine: &str,
    id: &str,
) -> Result<bool, String> {
    if lookup(db, account, thread)?.is_none() {
        return Ok(true);
    }
    if store::chat_session(db, account, thread).is_some_and(|(e, s)| e == engine && s == id) {
        return Ok(false);
    }
    Err(CHANGED.into())
}
