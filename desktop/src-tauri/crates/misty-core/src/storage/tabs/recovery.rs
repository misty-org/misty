use crate::storage::tabs::{sealed::OldRecovery, Error, Result};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub(crate) const MAX_BYTES: usize = 16 << 20;
const MAX_TOTAL_BYTES: u64 = 128 << 20;
const MAX_RECORDS: u64 = 128;
const MAX_ARCHIVES: u64 = 32;
const MAX_REVISION: u64 = 9_007_199_254_740_991;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryRecord {
    pub revision: u64,
    pub value: String,
    #[serde(default)]
    pub pending: bool,
}

pub struct RecoveryStore {
    connection: Connection,
    pub(crate) pending: PathBuf,
}

pub(crate) fn validate_key(key: &str) -> Result<()> {
    if key.is_empty()
        || key.len() > 200
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'-'))
    {
        return Err(Error::Invalid);
    }
    Ok(())
}
impl RecoveryStore {
    /// `old_key` is asked for only when an older version sealed this file.
    pub fn open(
        path: &Path,
        old_key: impl FnOnce() -> Result<Option<OldRecovery>>,
    ) -> Result<Self> {
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(path).map_err(|_| Error::Recovery)?;
        let connection = Connection::open(path)?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;")?;
        let mut store = Self {
            connection,
            pending: path.with_file_name("recovery-pending"),
        };
        store.unseal(old_key)?;
        store.connection.execute_batch("CREATE TABLE IF NOT EXISTS recovery_records(record_key TEXT PRIMARY KEY, revision INTEGER NOT NULL CHECK(revision>0), value TEXT NOT NULL);")?;
        let _ = store.replay_pending();
        Ok(store)
    }

    /// Saves what an older version sealed as plain records, once.
    fn unseal(&mut self, old_key: impl FnOnce() -> Result<Option<OldRecovery>>) -> Result<()> {
        if !crate::storage::tabs::has_column(&self.connection, "recovery_records", "envelope")? {
            return Ok(());
        }
        let old = old_key()?.ok_or(Error::Unlock)?;
        let tx = self.connection.transaction()?;
        let rows: Vec<(String, u64, String)> = tx
            .prepare("SELECT record_key,revision,envelope FROM recovery_records")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<std::result::Result<_, _>>()?;
        for (key, revision, envelope) in rows {
            let value = old.open(
                &format!("workspace-recovery:v1:{key}:{revision}"),
                &envelope,
            )?;
            tx.execute(
                "UPDATE recovery_records SET envelope=?2 WHERE record_key=?1",
                params![key, value],
            )?;
        }
        tx.execute_batch(
            "ALTER TABLE recovery_records RENAME COLUMN envelope TO value;
             DROP TABLE IF EXISTS recovery_identity;",
        )?;
        crate::storage::tabs::recovery_pending::unseal_slots(&self.pending, &old)?;
        tx.commit()?;
        old.key.forget();
        Ok(())
    }

    pub(crate) fn read_saved(&self, key: &str) -> Result<Option<RecoveryRecord>> {
        validate_key(key)?;
        let row: Option<(u64, String)> = self
            .connection
            .query_row(
                "SELECT revision,value FROM recovery_records WHERE record_key=?1",
                [key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((revision, value)) = row else {
            return Ok(None);
        };
        if revision > MAX_REVISION || value.len() > MAX_BYTES {
            return Err(Error::TooLarge);
        }
        Ok(Some(RecoveryRecord {
            revision,
            value,
            pending: false,
        }))
    }

    pub(crate) fn write_saved(
        &mut self,
        key: &str,
        expected: u64,
        value: &str,
    ) -> Result<RecoveryRecord> {
        validate_key(key)?;
        if value.len() > MAX_BYTES {
            return Err(Error::TooLarge);
        }
        let current = self.read_saved(key)?;
        if let Some(current) = current.as_ref().filter(|record| record.value == value) {
            return Ok(current.clone());
        }
        if current.as_ref().map_or(0, |record| record.revision) != expected {
            return Err(Error::Sequence);
        }
        if key.starts_with("archive:") && current.is_some() {
            return Err(Error::Sequence);
        }
        let revision = expected
            .checked_add(1)
            .filter(|v| *v <= MAX_REVISION)
            .ok_or(Error::TooLarge)?;
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let actual: Option<u64> = tx
            .query_row(
                "SELECT revision FROM recovery_records WHERE record_key=?1",
                [key],
                |r| r.get(0),
            )
            .optional()?;
        if actual.unwrap_or(0) != expected {
            return Err(Error::Sequence);
        }
        if actual.is_none() {
            let keep = MAX_ARCHIVES - u64::from(key.starts_with("archive:"));
            tx.execute(
                "DELETE FROM recovery_records WHERE substr(record_key,1,8)='archive:' AND rowid NOT IN (SELECT rowid FROM recovery_records WHERE substr(record_key,1,8)='archive:' ORDER BY rowid DESC LIMIT ?1)",
                [keep],
            )?;
        }
        let (count, bytes): (u64, u64) = tx.query_row("SELECT count(*),coalesce(sum(length(CAST(value AS BLOB))),0) FROM recovery_records WHERE record_key<>?1", [key], |r| Ok((r.get(0)?,r.get(1)?)))?;
        if count >= MAX_RECORDS || bytes + value.len() as u64 > MAX_TOTAL_BYTES {
            return Err(Error::TooLarge);
        }
        tx.execute("INSERT INTO recovery_records VALUES(?1,?2,?3) ON CONFLICT(record_key) DO UPDATE SET revision=excluded.revision,value=excluded.value", params![key,revision,value])?;
        tx.commit()?;
        Ok(RecoveryRecord {
            revision,
            value: value.into(),
            pending: false,
        })
    }
}
