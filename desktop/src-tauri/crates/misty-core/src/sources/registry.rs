// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! The list of sources (`sources.db`), each source's store, the content index and the
//! watchers of the sources on this computer. One `Sources` for the app, opened at launch.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock},
    time::Duration,
};

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::sources::{
    content_index::ContentIndex,
    model::{Availability, Origin, Source, SourceId, SourceKind},
    now_ms,
    store::Store,
    SourceError, SourceResult,
};

const MIGRATIONS: &[&str] = &[
    "CREATE TABLE source (
        id TEXT PRIMARY KEY,
        kind TEXT NOT NULL,
        name TEXT NOT NULL,
        origin TEXT NOT NULL,
        contents INTEGER NOT NULL DEFAULT 0,
        versions INTEGER NOT NULL DEFAULT 0,
        availability TEXT NOT NULL DEFAULT 'live',
        created_at INTEGER NOT NULL,
        indexed_at INTEGER
    ) WITHOUT ROWID;
    CREATE TABLE sync_rule (
        id TEXT PRIMARY KEY,
        from_source TEXT NOT NULL,
        from_path TEXT NOT NULL,
        to_source TEXT NOT NULL,
        to_path TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        last_run INTEGER,
        last_copied INTEGER NOT NULL DEFAULT 0,
        last_error TEXT
    ) WITHOUT ROWID;
    CREATE INDEX sync_rule_from ON sync_rule (from_source);",
    // What each original was when it was last copied, by its path below the rule's folder.
    "CREATE TABLE sync_copied (
        rule TEXT NOT NULL,
        path TEXT NOT NULL,
        size INTEGER NOT NULL,
        modified INTEGER NOT NULL,
        PRIMARY KEY (rule, path)
    ) WITHOUT ROWID;",
];

static SOURCES: OnceLock<Sources> = OnceLock::new();

pub struct Sources {
    dir: PathBuf,
    db: Mutex<Connection>,
    stores: Mutex<HashMap<SourceId, Arc<Store>>>,
    content: ContentIndex,
    pub(crate) watchers: Mutex<HashMap<SourceId, crate::sources::watch::Watch>>,
}

fn row(row: &Row<'_>) -> rusqlite::Result<Source> {
    let origin: String = row.get("origin")?;
    let kind: String = row.get("kind")?;
    let availability: String = row.get("availability")?;
    Ok(Source {
        id: SourceId(row.get("id")?),
        kind: SourceKind::parse(&kind),
        name: row.get("name")?,
        origin: serde_json::from_str(&origin).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, error.into())
        })?,
        contents: row.get::<_, i64>("contents")? != 0,
        versions: row.get::<_, i64>("versions")? != 0,
        availability: Availability::parse(&availability),
        created_at: row.get("created_at")?,
        indexed_at: row.get("indexed_at")?,
        records: 0,
        bytes: 0,
    })
}

impl Sources {
    pub fn open(dir: &Path) -> SourceResult<&'static Sources> {
        if let Some(open) = SOURCES.get() {
            return Ok(open);
        }
        crate::files::fs::create_dir_all(dir)?;
        let db = crate::files::fs::open_sqlite(dir.join("sources.db"))?;
        db.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        db.busy_timeout(Duration::from_secs(5))?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        for (index, migration) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            db.execute_batch(migration)?;
            db.pragma_update(None, "user_version", (index + 1) as i64)?;
        }
        let content = ContentIndex::open(&dir.join("content-index"))?;
        let rebuilt = content.fresh;
        let _ = SOURCES.set(Sources {
            dir: dir.to_path_buf(),
            db: Mutex::new(db),
            stores: Mutex::new(HashMap::new()),
            content,
            watchers: Mutex::new(HashMap::new()),
        });
        if rebuilt {
            if let Some(opened) = SOURCES.get() {
                opened.fill_again();
            }
        }
        SOURCES
            .get()
            .ok_or_else(|| SourceError::Store("Sources didn't open.".into()))
    }

    fn fill_again(&self) {
        let Ok(sources) = self.list() else {
            return;
        };
        for source in sources {
            let Ok(store) = self.store(&source.id) else {
                continue;
            };
            let _ = store.forget_text();
        }
        let _ = self.content.commit();
    }

    pub fn get() -> SourceResult<&'static Sources> {
        SOURCES
            .get()
            .ok_or_else(|| SourceError::Store("Misty's places haven't opened yet.".into()))
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.db
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn cache(&self) -> PathBuf {
        self.dir.join("cache")
    }

    pub fn content(&self) -> &ContentIndex {
        &self.content
    }

    pub fn has(&self, id: &SourceId) -> SourceResult<bool> {
        Ok(self
            .lock()
            .query_row("SELECT 1 FROM source WHERE id = ?1", params![id.0], |_| {
                Ok(())
            })
            .optional()?
            .is_some())
    }

    pub fn store(&self, id: &SourceId) -> SourceResult<Arc<Store>> {
        let mut stores = self
            .stores
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(store) = stores.get(id) {
            return Ok(store.clone());
        }
        // Opening it would make the folder of a place that was removed meanwhile again.
        if !self.has(id)? {
            return Err(SourceError::NotFound);
        }
        let store = Arc::new(Store::open(&self.dir.join(&id.0))?);
        stores.insert(id.clone(), store.clone());
        Ok(store)
    }

    pub fn add(
        &self,
        kind: SourceKind,
        name: &str,
        origin: Origin,
        contents: bool,
    ) -> SourceResult<Source> {
        let text = serde_json::to_string(&origin)
            .map_err(|error| SourceError::Invalid(error.to_string()))?;
        if let Some(existing) = self.find_origin(&text)? {
            if contents && !existing.contents {
                self.set_contents(&existing.id, true)?;
                return self.source(&existing.id);
            }
            return Ok(existing);
        }
        let source = Source {
            id: SourceId::new(),
            kind,
            name: name.to_owned(),
            origin,
            contents,
            versions: false,
            availability: Availability::Live,
            created_at: now_ms(),
            indexed_at: None,
            records: 0,
            bytes: 0,
        };
        self.lock().execute(
            "INSERT INTO source (id, kind, name, origin, contents, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                source.id.0,
                kind.as_str(),
                source.name,
                text,
                contents as i64,
                source.created_at
            ],
        )?;
        Ok(source)
    }

    fn find_origin(&self, origin: &str) -> SourceResult<Option<Source>> {
        Ok(self
            .lock()
            .query_row(
                "SELECT * FROM source WHERE origin = ?1",
                params![origin],
                row,
            )
            .optional()?)
    }

    pub fn source(&self, id: &SourceId) -> SourceResult<Source> {
        let mut source = self
            .lock()
            .query_row("SELECT * FROM source WHERE id = ?1", params![id.0], row)
            .optional()?
            .ok_or(SourceError::NotFound)?;
        if let Ok(store) = self.store(id) {
            if let Ok((records, bytes)) = store.totals() {
                source.records = records;
                source.bytes = bytes;
            }
        }
        Ok(source)
    }

    pub fn list(&self) -> SourceResult<Vec<Source>> {
        let ids: Vec<SourceId> = {
            let connection = self.lock();
            let mut statement = connection.prepare("SELECT id FROM source ORDER BY created_at")?;
            let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
                .into_iter()
                .map(SourceId)
                .collect()
        };
        Ok(ids.iter().filter_map(|id| self.source(id).ok()).collect())
    }

    pub fn holding(&self, path: &Path) -> SourceResult<Option<Source>> {
        Ok(self
            .list()?
            .into_iter()
            .filter(|source| {
                source
                    .local_root()
                    .is_some_and(|root| !root.as_os_str().is_empty() && path.starts_with(root))
            })
            .max_by_key(|source| {
                source
                    .local_root()
                    .map(|root| root.components().count())
                    .unwrap_or(0)
            }))
    }

    pub fn set_availability(&self, id: &SourceId, availability: Availability) -> SourceResult<()> {
        self.lock().execute(
            "UPDATE source SET availability = ?2 WHERE id = ?1",
            params![id.0, availability.as_str()],
        )?;
        Ok(())
    }

    pub fn set_indexed(&self, id: &SourceId) -> SourceResult<()> {
        self.lock().execute(
            "UPDATE source SET indexed_at = ?2 WHERE id = ?1",
            params![id.0, now_ms()],
        )?;
        Ok(())
    }

    pub fn set_contents(&self, id: &SourceId, contents: bool) -> SourceResult<()> {
        self.lock().execute(
            "UPDATE source SET contents = ?2 WHERE id = ?1",
            params![id.0, contents as i64],
        )?;
        // Every file is read again: for what it says, or to take what it said out of the index.
        self.store(id)?.forget_text()
    }

    pub fn set_versions(&self, id: &SourceId, versions: bool) -> SourceResult<()> {
        self.lock().execute(
            "UPDATE source SET versions = ?2 WHERE id = ?1",
            params![id.0, versions as i64],
        )?;
        Ok(())
    }

    pub fn rename(&self, id: &SourceId, name: &str) -> SourceResult<()> {
        self.lock().execute(
            "UPDATE source SET name = ?2 WHERE id = ?1",
            params![id.0, name],
        )?;
        Ok(())
    }

    /// Has a place lead somewhere else, or there in another way, and keep its rules, tags and all
    /// else that goes by its id. `elsewhere` says that what was found there no longer holds.
    pub fn set_origin(
        &self,
        id: &SourceId,
        name: &str,
        origin: &Origin,
        elsewhere: bool,
    ) -> SourceResult<()> {
        let text = serde_json::to_string(origin)
            .map_err(|error| SourceError::Invalid(error.to_string()))?;
        if let Some(other) = self.find_origin(&text)?.filter(|other| other.id != *id) {
            return Err(SourceError::Invalid(format!(
                "{} leads there already.",
                other.name
            )));
        }
        let changed = self.lock().execute(
            "UPDATE source SET name = ?2, origin = ?3 WHERE id = ?1",
            params![id.0, name, text],
        )?;
        if changed == 0 {
            return Err(SourceError::NotFound);
        }
        if elsewhere {
            self.store(id)?.forget_all()?;
            self.content.remove_source(&id.0)?;
            let _ = crate::files::fs::remove_dir_all(self.cache().join(&id.0));
            self.lock().execute(
                "DELETE FROM sync_copied WHERE rule IN
                 (SELECT id FROM sync_rule WHERE from_source = ?1 OR to_source = ?1)",
                params![id.0],
            )?;
        }
        Ok(())
    }

    pub fn add_rule(&self, rule: &crate::sources::sync::Rule) -> SourceResult<()> {
        self.lock().execute(
            "INSERT INTO sync_rule (id, from_source, from_path, to_source, to_path, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                rule.id,
                rule.from_source,
                rule.from_path,
                rule.to_source,
                rule.to_path,
                rule.created_at
            ],
        )?;
        Ok(())
    }

    pub fn rules(&self) -> SourceResult<Vec<crate::sources::sync::Rule>> {
        let connection = self.lock();
        let mut statement = connection.prepare(
            "SELECT id, from_source, from_path, to_source, to_path, created_at, last_run,
                    last_copied, last_error
             FROM sync_rule ORDER BY created_at",
        )?;
        let rows = statement.query_map([], |row| {
            let copied: i64 = row.get(7)?;
            Ok(crate::sources::sync::Rule {
                id: row.get(0)?,
                from_source: row.get(1)?,
                from_path: row.get(2)?,
                to_source: row.get(3)?,
                to_path: row.get(4)?,
                created_at: row.get(5)?,
                last_run: row.get(6)?,
                last_copied: copied.max(0) as u64,
                last_error: row.get(8)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn rule(&self, id: &str) -> SourceResult<Option<crate::sources::sync::Rule>> {
        Ok(self.rules()?.into_iter().find(|rule| rule.id == id))
    }

    pub fn remove_rule(&self, id: &str) -> SourceResult<()> {
        let db = self.lock();
        db.execute("DELETE FROM sync_rule WHERE id = ?1", params![id])?;
        db.execute("DELETE FROM sync_copied WHERE rule = ?1", params![id])?;
        Ok(())
    }

    /// The size and modified time each original had when a rule last copied it.
    pub(crate) fn copied(&self, rule: &str) -> SourceResult<HashMap<String, (u64, i64)>> {
        let db = self.lock();
        let mut statement =
            db.prepare("SELECT path, size, modified FROM sync_copied WHERE rule = ?1")?;
        let rows = statement.query_map(params![rule], |row| {
            let size: i64 = row.get(1)?;
            Ok((row.get(0)?, (size.max(0) as u64, row.get(2)?)))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub(crate) fn note_copied(
        &self,
        rule: &str,
        originals: &[(String, u64, i64)],
    ) -> SourceResult<()> {
        let mut db = self.lock();
        let transaction = db.transaction()?;
        {
            // Not for a rule that was removed meanwhile.
            let mut note = transaction.prepare_cached(
                "INSERT OR REPLACE INTO sync_copied (rule, path, size, modified)
                 SELECT id, ?2, ?3, ?4 FROM sync_rule WHERE id = ?1",
            )?;
            for (path, size, modified) in originals {
                note.execute(params![rule, path, *size as i64, modified])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn set_rule_result(&self, id: &str, copied: u64, error: Option<&str>) -> SourceResult<()> {
        self.lock().execute(
            "UPDATE sync_rule SET last_run = ?2, last_copied = ?3, last_error = ?4 WHERE id = ?1",
            params![id, now_ms(), copied as i64, error],
        )?;
        Ok(())
    }

    pub fn remove(&self, id: &SourceId) -> SourceResult<()> {
        crate::sources::watch::stop(self, id);
        self.lock().execute(
            "DELETE FROM sync_rule WHERE from_source = ?1 OR to_source = ?1",
            params![id.0],
        )?;
        self.lock().execute(
            "DELETE FROM sync_copied WHERE rule NOT IN (SELECT id FROM sync_rule)",
            [],
        )?;
        self.lock()
            .execute("DELETE FROM source WHERE id = ?1", params![id.0])?;
        crate::sources::index::stop_work(id);
        self.stores
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(id);
        self.content.remove_source(&id.0)?;
        let _ = crate::files::fs::remove_dir_all(self.dir.join(&id.0));
        let _ = crate::files::fs::remove_dir_all(self.cache().join(&id.0));
        Ok(())
    }
}
