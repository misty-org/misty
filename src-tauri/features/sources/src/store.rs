// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! One source's store, `sources/<id>/source.db`. `record` is what the origin reported, one row per
//! item by its path inside the source ("" is the source itself), stamped with the walk that last saw
//! it; a finished walk sweeps the rows it didn't see, unless that would take more than half of a
//! source of over a hundred items at once, which says the origin went missing rather than that its
//! files were deleted. `note` and `tag` are what people added and no walk touches. `revision` counts every
//! change, so an agent's write can name the state it read.
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;

use crate::{now_ms, SourceResult};

const MIGRATIONS: &[&str] = &["CREATE TABLE record (
        path TEXT PRIMARY KEY,
        parent TEXT NOT NULL,
        name TEXT NOT NULL,
        kind INTEGER NOT NULL,
        size INTEGER NOT NULL DEFAULT 0,
        modified INTEGER NOT NULL DEFAULT 0,
        inode INTEGER,
        content_id TEXT,
        text_state INTEGER NOT NULL DEFAULT 0,
        seen INTEGER NOT NULL
    ) WITHOUT ROWID;
    CREATE INDEX record_parent ON record (parent, name);
    CREATE INDEX record_content ON record (content_id);
    CREATE INDEX record_pending ON record (kind, content_id, text_state);
    CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
    CREATE TABLE note (path TEXT PRIMARY KEY, note TEXT NOT NULL, at INTEGER NOT NULL) WITHOUT ROWID;", "CREATE TABLE tag (
        path TEXT NOT NULL,
        name TEXT NOT NULL,
        color INTEGER NOT NULL DEFAULT 0,
        at INTEGER NOT NULL,
        PRIMARY KEY (path, name)
    ) WITHOUT ROWID;
    CREATE INDEX tag_name ON tag (name);", "CREATE TABLE media (
        path TEXT PRIMARY KEY,
        details TEXT NOT NULL,
        taken_at INTEGER
    ) WITHOUT ROWID;
    CREATE INDEX media_taken ON media (taken_at);", "CREATE TABLE transcript (
        path TEXT PRIMARY KEY,
        content_id TEXT,
        phrases TEXT NOT NULL,
        at INTEGER NOT NULL
    ) WITHOUT ROWID;", "ALTER TABLE record ADD COLUMN placeholder INTEGER NOT NULL DEFAULT 0;"];

pub const FOLDER: i64 = 1;
pub const FILE: i64 = 2;
pub const LINK: i64 = 3;

const SWEEP_FUSE_FROM: i64 = 100;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub path: String,
    pub parent: String,
    pub name: String,
    pub folder: bool,
    pub size: u64,
    pub modified: i64,
    pub content_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub color: i64,
}

#[derive(Clone, Debug)]
pub struct Seen {
    pub path: String,
    pub kind: i64,
    pub size: u64,
    pub modified: i64,
    pub inode: Option<u64>,
}

fn like_escaped(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub fn parent_of(path: &str) -> &str {
    path.rfind('/').map(|at| &path[..at]).unwrap_or("")
}

pub fn name_of(path: &str) -> &str {
    path.rfind('/').map(|at| &path[at + 1..]).unwrap_or(path)
}

fn record(row: &Row<'_>) -> rusqlite::Result<Record> {
    let kind: i64 = row.get("kind")?;
    let size: i64 = row.get("size")?;
    Ok(Record {
        path: row.get("path")?,
        parent: row.get("parent")?,
        name: row.get("name")?,
        folder: kind == FOLDER,
        size: size.max(0) as u64,
        modified: row.get("modified")?,
        content_id: row.get("content_id")?,
    })
}

pub enum Sweep {
    Swept(Vec<String>),
    Refused { would_remove: i64, of: i64 },
}

pub struct Store {
    db: Mutex<Connection>,
}

impl Store {
    pub fn open(dir: &Path) -> SourceResult<Self> {
        file_access::fs::create_dir_all(dir)?;
        let db = file_access::fs::open_sqlite(dir.join("source.db"))?;
        db.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
        db.busy_timeout(Duration::from_secs(5))?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        for (index, migration) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            db.execute_batch(migration)?;
            db.pragma_update(None, "user_version", (index + 1) as i64)?;
        }
        Ok(Self { db: Mutex::new(db) })
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.db
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn meta(&self, key: &str) -> SourceResult<Option<String>> {
        Ok(self
            .lock()
            .query_row(
                "SELECT value FROM meta WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> SourceResult<()> {
        self.lock().execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn revision(&self) -> SourceResult<i64> {
        Ok(self
            .meta("revision")?
            .and_then(|value| value.parse().ok())
            .unwrap_or(0))
    }

    fn bump(connection: &Connection) -> rusqlite::Result<()> {
        connection.execute(
            "INSERT INTO meta (key, value) VALUES ('revision', '1')
             ON CONFLICT (key) DO UPDATE SET value = CAST(value AS INTEGER) + 1",
            [],
        )?;
        Ok(())
    }

    pub fn begin_walk(&self) -> SourceResult<i64> {
        let walk = self
            .meta("walk")?
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(0)
            + 1;
        self.set_meta("walk", &walk.to_string())?;
        Ok(walk)
    }

    pub fn put(&self, walk: i64, batch: &[Seen]) -> SourceResult<Vec<String>> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        let mut changed = Vec::new();
        {
            let mut existing = transaction
                .prepare_cached("SELECT size, modified, kind FROM record WHERE path = ?1")?;
            let mut upsert = transaction.prepare_cached(
                "INSERT INTO record (path, parent, name, kind, size, modified, inode, seen)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (path) DO UPDATE SET
                   kind = excluded.kind, size = excluded.size, modified = excluded.modified,
                   inode = excluded.inode, seen = excluded.seen,
                   content_id = CASE WHEN record.size = excluded.size
                       AND record.modified = excluded.modified THEN record.content_id ELSE NULL END,
                   text_state = CASE WHEN record.size = excluded.size
                       AND record.modified = excluded.modified THEN record.text_state ELSE 0 END",
            )?;
            for item in batch {
                let before: Option<(i64, i64, i64)> = existing
                    .query_row(params![item.path], |row| {
                        Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                    })
                    .optional()?;
                if before != Some((item.size as i64, item.modified, item.kind)) {
                    changed.push(item.path.clone());
                }
                upsert.execute(params![
                    item.path,
                    parent_of(&item.path),
                    name_of(&item.path),
                    item.kind,
                    item.size as i64,
                    item.modified,
                    item.inode.map(|inode| inode as i64),
                    walk
                ])?;
            }
        }
        if !changed.is_empty() {
            Self::bump(&transaction)?;
        }
        transaction.commit()?;
        Ok(changed)
    }

    pub fn remove_under(&self, path: &str) -> SourceResult<Vec<String>> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        let prefix = format!("{path}/");
        let gone: Vec<String> = {
            let mut statement = transaction.prepare(
                "SELECT path FROM record WHERE path = ?1 OR substr(path, 1, length(?2)) = ?2",
            )?;
            let rows = statement.query_map(params![path, prefix], |row| row.get(0))?;
            rows.collect::<rusqlite::Result<Vec<String>>>()?
        };
        transaction.execute(
            "DELETE FROM record WHERE path = ?1 OR substr(path, 1, length(?2)) = ?2",
            params![path, prefix],
        )?;
        if !gone.is_empty() {
            Self::bump(&transaction)?;
        }
        transaction.commit()?;
        Ok(gone)
    }

    pub fn sweep(&self, walk: i64) -> SourceResult<Sweep> {
        let mut connection = self.lock();
        let total: i64 =
            connection.query_row("SELECT count(*) FROM record", [], |row| row.get(0))?;
        let stale: i64 = connection.query_row(
            "SELECT count(*) FROM record WHERE seen < ?1",
            params![walk],
            |row| row.get(0),
        )?;
        if total > SWEEP_FUSE_FROM && stale * 2 > total {
            return Ok(Sweep::Refused {
                would_remove: stale,
                of: total,
            });
        }
        let transaction = connection.transaction()?;
        let gone: Vec<String> = {
            let mut statement = transaction.prepare("SELECT path FROM record WHERE seen < ?1")?;
            let rows = statement.query_map(params![walk], |row| row.get(0))?;
            rows.collect::<rusqlite::Result<Vec<String>>>()?
        };
        transaction.execute("DELETE FROM record WHERE seen < ?1", params![walk])?;
        if !gone.is_empty() {
            Self::bump(&transaction)?;
        }
        transaction.commit()?;
        Ok(Sweep::Swept(gone))
    }

    pub fn get(&self, path: &str) -> SourceResult<Option<Record>> {
        Ok(self
            .lock()
            .query_row(
                "SELECT * FROM record WHERE path = ?1",
                params![path],
                record,
            )
            .optional()?)
    }

    pub fn size_under(&self, path: &str) -> SourceResult<(u64, u64)> {
        let (bytes, files): (i64, i64) = self.lock().query_row(
            "SELECT COALESCE(SUM(size), 0), COUNT(*) FROM record
             WHERE kind = ?1 AND (?2 = '' OR path LIKE ?3 ESCAPE '\\')",
            params![FILE, path, format!("{}/%", like_escaped(path))],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok((bytes.max(0) as u64, files.max(0) as u64))
    }

    pub fn children(&self, parent: &str, limit: usize) -> SourceResult<Vec<Record>> {
        let connection = self.lock();
        let mut statement = connection.prepare(
            "SELECT * FROM record WHERE parent = ?1 AND path != ''
             ORDER BY kind, name COLLATE NOCASE LIMIT ?2",
        )?;
        let rows = statement.query_map(params![parent, limit as i64], record)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn find_names(&self, words: &[String], limit: usize) -> SourceResult<Vec<Record>> {
        let connection = self.lock();
        let mut statement = connection
            .prepare("SELECT * FROM record WHERE path != '' ORDER BY length(path) LIMIT 200000")?;
        let rows = statement.query_map([], record)?;
        let mut found = Vec::new();
        for row in rows {
            let row = row?;
            let lower = row.name.to_lowercase();
            if words.iter().all(|word| lower.contains(word.as_str())) {
                found.push(row);
                if found.len() >= limit {
                    break;
                }
            }
        }
        Ok(found)
    }

    pub fn pending_content(&self, limit: usize) -> SourceResult<Vec<Record>> {
        let connection = self.lock();
        let mut statement = connection.prepare(
            "SELECT * FROM record WHERE kind = ?1 AND placeholder = 0
             AND (content_id IS NULL OR text_state = 0) LIMIT ?2",
        )?;
        let rows = statement.query_map(params![FILE, limit as i64], record)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn set_content(
        &self,
        path: &str,
        content_id: Option<&str>,
        text_state: i64,
    ) -> SourceResult<()> {
        self.lock().execute(
            "UPDATE record SET content_id = COALESCE(?2, content_id), text_state = ?3 WHERE path = ?1",
            params![path, content_id, text_state],
        )?;
        Ok(())
    }

    pub fn totals(&self) -> SourceResult<(u64, u64)> {
        let (count, bytes): (i64, i64) = self.lock().query_row(
            "SELECT count(*), COALESCE(sum(size), 0) FROM record WHERE kind = ?1",
            params![FILE],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Ok((count.max(0) as u64, bytes.max(0) as u64))
    }

    pub fn holding(&self, content_id: &str) -> SourceResult<Vec<String>> {
        let connection = self.lock();
        let mut statement =
            connection.prepare("SELECT path FROM record WHERE content_id = ?1 LIMIT 50")?;
        let rows = statement.query_map(params![content_id], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<String>>>()?)
    }

    pub fn identified(&self) -> SourceResult<Vec<(String, String, u64)>> {
        let connection = self.lock();
        let mut statement = connection.prepare(
            "SELECT content_id, path, size FROM record WHERE kind = ?1 AND content_id IS NOT NULL",
        )?;
        let rows = statement.query_map(params![FILE], |row| {
            let size: i64 = row.get(2)?;
            Ok((row.get(0)?, row.get(1)?, size.max(0) as u64))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn files(&self) -> SourceResult<u64> {
        let count: i64 = self.lock().query_row(
            "SELECT COUNT(*) FROM record WHERE kind = ?1",
            params![FILE],
            |row| row.get(0),
        )?;
        Ok(count.max(0) as u64)
    }

    pub fn tags_under(&self, parent: &str) -> SourceResult<Vec<(String, Tag)>> {
        let connection = self.lock();
        let mut statement = connection.prepare(
            "SELECT tag.path, tag.name, tag.color FROM tag JOIN record ON record.path = tag.path
             WHERE record.parent = ?1 ORDER BY tag.at",
        )?;
        let rows = statement.query_map(params![parent], |row| {
            Ok((
                row.get(0)?,
                Tag {
                    name: row.get(1)?,
                    color: row.get(2)?,
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn set_tags(&self, path: &str, tags: &[Tag]) -> SourceResult<()> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        transaction.execute("DELETE FROM tag WHERE path = ?1", params![path])?;
        let at = now_ms();
        for (order, tag) in tags.iter().enumerate() {
            transaction.execute(
                "INSERT INTO tag (path, name, color, at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (path, name) DO UPDATE SET color = excluded.color",
                params![path, tag.name, tag.color, at + order as i64],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn tagged(&self, name: &str) -> SourceResult<Vec<Record>> {
        let connection = self.lock();
        let mut statement = connection.prepare(
            "SELECT record.* FROM record JOIN tag ON tag.path = record.path
             WHERE tag.name = ?1 ORDER BY record.name LIMIT 2000",
        )?;
        let rows = statement.query_map(params![name], record)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn change_tag(&self, name: &str, to: Option<&Tag>) -> SourceResult<()> {
        let connection = self.lock();
        match to {
            Some(tag) => {
                connection.execute(
                    "UPDATE OR REPLACE tag SET name = ?2, color = ?3 WHERE name = ?1",
                    params![name, tag.name, tag.color],
                )?;
            }
            None => {
                connection.execute("DELETE FROM tag WHERE name = ?1", params![name])?;
            }
        }
        Ok(())
    }

    pub fn tag_names(&self) -> SourceResult<Vec<Tag>> {
        let connection = self.lock();
        let mut statement =
            connection.prepare("SELECT name, MAX(color) FROM tag GROUP BY name ORDER BY name")?;
        let rows = statement.query_map([], |row| {
            Ok(Tag {
                name: row.get(0)?,
                color: row.get(1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn set_media(&self, path: &str, media: &crate::media::Media) -> SourceResult<()> {
        let details = serde_json::to_string(media)
            .map_err(|error| crate::SourceError::Store(error.to_string()))?;
        self.lock().execute(
            "INSERT INTO media (path, details, taken_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (path) DO UPDATE SET details = excluded.details, taken_at = excluded.taken_at",
            params![path, details, media.taken_at],
        )?;
        Ok(())
    }

    pub fn media(&self, path: &str) -> SourceResult<Option<crate::media::Media>> {
        let details: Option<String> = self
            .lock()
            .query_row(
                "SELECT details FROM media WHERE path = ?1",
                params![path],
                |row| row.get(0),
            )
            .optional()?;
        Ok(details.and_then(|text| serde_json::from_str(&text).ok()))
    }

    pub fn located(&self, limit: usize) -> SourceResult<Vec<(Record, f64, f64, Option<i64>)>> {
        let connection = self.lock();
        let mut statement = connection.prepare(
            "SELECT record.*, media.taken_at AS taken,
                json_extract(media.details, '$.latitude') AS lat,
                json_extract(media.details, '$.longitude') AS lon
             FROM media JOIN record ON record.path = media.path
             WHERE json_extract(media.details, '$.latitude') IS NOT NULL
               AND json_extract(media.details, '$.longitude') IS NOT NULL
             ORDER BY COALESCE(media.taken_at, record.modified) DESC LIMIT ?1",
        )?;
        let rows = statement.query_map(params![limit as i64], |row| {
            Ok((
                record(row)?,
                row.get::<_, f64>("lat")?,
                row.get::<_, f64>("lon")?,
                row.get::<_, Option<i64>>("taken")?,
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn by_date(&self, limit: usize) -> SourceResult<Vec<(Record, Option<i64>)>> {
        let connection = self.lock();
        let mut statement = connection.prepare(
            "SELECT record.*, media.taken_at AS taken FROM media JOIN record ON record.path = media.path
             WHERE json_extract(media.details, '$.kind') IN ('picture', 'video')
             ORDER BY COALESCE(media.taken_at, record.modified) DESC LIMIT ?1",
        )?;
        let rows = statement.query_map(params![limit as i64], |row| {
            Ok((record(row)?, row.get::<_, Option<i64>>("taken")?))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn set_placeholders(&self, paths: &[(String, bool)]) -> SourceResult<()> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        {
            let mut mark =
                transaction.prepare_cached("UPDATE record SET placeholder = ?2 WHERE path = ?1")?;
            for (path, placeholder) in paths {
                mark.execute(params![path, *placeholder as i64])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn transcripts(&self) -> SourceResult<Vec<(String, String)>> {
        let connection = self.lock();
        let mut statement = connection.prepare("SELECT path, phrases FROM transcript")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn forget_text(&self) -> SourceResult<()> {
        self.lock()
            .execute("UPDATE record SET text_state = 0", [])?;
        Ok(())
    }

    pub fn set_transcript(
        &self,
        path: &str,
        content_id: Option<&str>,
        phrases: &str,
    ) -> SourceResult<()> {
        self.lock().execute(
            "INSERT INTO transcript (path, content_id, phrases, at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (path) DO UPDATE SET content_id = excluded.content_id,
                 phrases = excluded.phrases, at = excluded.at",
            params![path, content_id, phrases, now_ms()],
        )?;
        Ok(())
    }

    pub fn transcript(&self, path: &str) -> SourceResult<Option<(Option<String>, String)>> {
        Ok(self
            .lock()
            .query_row(
                "SELECT content_id, phrases FROM transcript WHERE path = ?1",
                params![path],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?)
    }

    pub fn note(&self, path: &str) -> SourceResult<Option<String>> {
        Ok(self
            .lock()
            .query_row(
                "SELECT note FROM note WHERE path = ?1",
                params![path],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn set_note(&self, path: &str, note: &str) -> SourceResult<()> {
        let connection = self.lock();
        if note.trim().is_empty() {
            connection.execute("DELETE FROM note WHERE path = ?1", params![path])?;
        } else {
            connection.execute(
                "INSERT INTO note (path, note, at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (path) DO UPDATE SET note = excluded.note, at = excluded.at",
                params![path, note, now_ms()],
            )?;
        }
        Ok(())
    }

    pub fn snapshot(&self, to: &Path) -> SourceResult<()> {
        let connection = self.lock();
        let _ = file_access::fs::remove_file(to);
        connection.execute("VACUUM INTO ?1", params![to.to_string_lossy()])?;
        Ok(())
    }
}

pub fn relative(root: &Path, path: &Path) -> Option<String> {
    let inside = path.strip_prefix(root).ok()?;
    let parts: Vec<String> = inside
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    Some(parts.join("/"))
}

pub fn absolute(root: &Path, relative: &str) -> PathBuf {
    let mut path = root.to_path_buf();
    for part in relative.split('/').filter(|part| !part.is_empty()) {
        path.push(part);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(path: &str) -> Seen {
        Seen {
            path: path.into(),
            kind: FILE,
            size: 1,
            modified: 1,
            inode: None,
        }
    }

    #[test]
    fn a_walk_sweeps_what_it_did_not_see_unless_that_is_most_of_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let first = store.begin_walk().unwrap();
        let all: Vec<Seen> = (0..200).map(|n| seen(&format!("f{n}"))).collect();
        store.put(first, &all).unwrap();
        let second = store.begin_walk().unwrap();
        store.put(second, &all[..150]).unwrap();
        assert!(matches!(store.sweep(second).unwrap(), Sweep::Swept(gone) if gone.len() == 50));
        let third = store.begin_walk().unwrap();
        store.put(third, &all[..10]).unwrap();
        assert!(matches!(store.sweep(third).unwrap(), Sweep::Refused { .. }));
        assert_eq!(store.totals().unwrap().0, 150);
    }

    #[test]
    fn paths_split_into_parent_and_name() {
        assert_eq!(parent_of("a/b/c.txt"), "a/b");
        assert_eq!(name_of("a/b/c.txt"), "c.txt");
        assert_eq!(parent_of("c.txt"), "");
    }
}
