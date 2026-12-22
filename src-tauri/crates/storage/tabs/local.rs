use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};

use crate::tabs::{document::ViewRecord, sealed::OldKey, Error, Result};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS records (
    profile TEXT NOT NULL,
    collection TEXT NOT NULL,
    id TEXT NOT NULL,
    body BLOB,
    edited_at INTEGER NOT NULL,
    version INTEGER NOT NULL DEFAULT 0,
    dirty INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (profile, collection, id)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS records_dirty ON records(dirty, edited_at);
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
";

pub struct LocalStore {
    connection: Connection,
    clock: u64,
}

const DELETES_KEPT_MS: u64 = 90 * 24 * 60 * 60 * 1000;

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// Saves the records an older version sealed as plain ones, once.
fn unseal(
    connection: &mut Connection,
    old_key: impl FnOnce() -> Result<Option<OldKey>>,
) -> Result<()> {
    if !crate::tabs::has_column(connection, "records", "sealed")? {
        return Ok(());
    }
    let tx = connection.transaction()?;
    let rows: Vec<(String, String, String, Vec<u8>)> = tx
        .prepare("SELECT profile, collection, id, sealed FROM records WHERE sealed IS NOT NULL")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?
        .collect::<std::result::Result<_, _>>()?;
    let key = old_key()?;
    if !rows.is_empty() {
        let key = key.as_ref().ok_or(Error::Unlock)?;
        let mut opened = 0;
        for (profile, collection, id, sealed) in &rows {
            let Ok(plain) = key.open_record(profile, collection, id, sealed) else {
                continue;
            };
            opened += 1;
            tx.execute(
                "UPDATE records SET sealed = ?4 WHERE profile = ?1 AND collection = ?2 AND id = ?3",
                params![profile, collection, id, plain],
            )?;
        }
        if opened == 0 {
            return Err(Error::Unlock);
        }
    }
    tx.execute_batch(
        "ALTER TABLE records RENAME COLUMN sealed TO body;
         DROP TABLE IF EXISTS local_agent_drafts;",
    )?;
    tx.commit()?;
    if let Some(key) = key {
        key.forget();
    }
    Ok(())
}

impl LocalStore {
    /// `old_key` is asked for only when an older version sealed this file.
    pub fn open(
        path: &Path,
        old_key: impl FnOnce() -> Result<Option<OldKey>>,
    ) -> Result<Self> {
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options
            .open(path)
            .map_err(|_| Error::Storage(rusqlite::Error::InvalidPath(path.into())))?;
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;")?;
        unseal(&mut connection, old_key)?;
        connection.execute_batch(SCHEMA)?;
        connection.execute(
            "DELETE FROM records WHERE body IS NULL AND dirty = 0 AND edited_at < ?1",
            params![now_ms().saturating_sub(DELETES_KEPT_MS) as i64],
        )?;
        let clock =
            connection.query_row("SELECT COALESCE(MAX(edited_at), 0) FROM records", [], |r| {
                r.get::<_, i64>(0)
            })? as u64;
        Ok(Self {
            connection,
            clock,
        })
    }

    fn tick(&mut self) -> u64 {
        self.clock = now_ms().max(self.clock + 1);
        self.clock
    }

    pub fn list(&self, profile: &str, collection: &str) -> Result<Vec<ViewRecord>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT body FROM records
             WHERE profile = ?1 AND collection = ?2 AND body IS NOT NULL",
        )?;
        let rows = statement
            .query_map(params![profile, collection], |row| row.get::<_, Vec<u8>>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows
            .into_iter()
            .filter_map(|body| serde_json::from_slice(&body).ok())
            .collect())
    }

    pub fn deleted_ids(&self, profile: &str, collection: &str) -> Result<Vec<String>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT id FROM records WHERE profile = ?1 AND collection = ?2 AND body IS NULL",
        )?;
        let rows = statement
            .query_map(params![profile, collection], |row| row.get(0))?
            .collect::<std::result::Result<Vec<String>, _>>()?;
        Ok(rows)
    }

    pub fn get(&self, profile: &str, collection: &str, id: &str) -> Result<Option<ViewRecord>> {
        let body: Option<Option<Vec<u8>>> = self
            .connection
            .query_row(
                "SELECT body FROM records WHERE profile = ?1 AND collection = ?2 AND id = ?3",
                params![profile, collection, id],
                |row| row.get(0),
            )
            .optional()?;
        match body.flatten() {
            Some(body) => Ok(Some(serde_json::from_slice(&body)?)),
            None => Ok(None),
        }
    }

    pub fn write(
        &mut self,
        profile: &str,
        collection: &str,
        writes: Vec<(String, Option<ViewRecord>)>,
    ) -> Result<usize> {
        let mut changed = 0;
        for (id, record) in writes {
            let plain = match &record {
                Some(record) => Some(serde_json::to_vec(record)?),
                None => None,
            };
            if self.write_one(
                profile,
                collection,
                &id,
                plain.as_deref(),
            )? {
                changed += 1;
            }
        }
        Ok(changed)
    }

    pub fn write_one(
        &mut self,
        profile: &str,
        collection: &str,
        id: &str,
        plain: Option<&[u8]>,
    ) -> Result<bool> {
        let row: Option<(Option<Vec<u8>>, u64)> = self
            .connection
            .query_row(
                "SELECT body, version FROM records
                 WHERE profile = ?1 AND collection = ?2 AND id = ?3",
                params![profile, collection, id],
                |row| Ok((row.get(0)?, row.get::<_, i64>(1)? as u64)),
            )
            .optional()?;
        let current = row.as_ref().and_then(|(body, _)| body.as_deref());
        if current == plain {
            return Ok(false);
        }
        let version = row.as_ref().map_or(0, |(_, version)| *version);
        if plain.is_none() && version == 0 {
            self.connection.execute(
                "DELETE FROM records WHERE profile = ?1 AND collection = ?2 AND id = ?3",
                params![profile, collection, id],
            )?;
            return Ok(true);
        }
        let edited_at = self.tick();
        self.connection.execute(
            "INSERT INTO records (profile, collection, id, body, edited_at, version, dirty)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1)
             ON CONFLICT (profile, collection, id) DO UPDATE SET
               body = excluded.body, edited_at = excluded.edited_at, dirty = 1",
            params![
                profile,
                collection,
                id,
                plain,
                edited_at as i64,
                version as i64
            ],
        )?;
        Ok(true)
    }

    pub fn atomic<T>(&mut self, work: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.connection.execute_batch("BEGIN IMMEDIATE")?;
        match work(self) {
            Ok(value) => {
                self.connection.execute_batch("COMMIT")?;
                Ok(value)
            }
            Err(error) => {
                let _ = self.connection.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    }
}

mod notes;

#[cfg(test)]
mod tests;
