// Adapted from Spacedrive (Apache-2.0, Copyright 2026 Spacedrive Technology Inc.). See NOTICE.
//! One source's store, `sources/<id>/source.db`. `record` is what the origin reported, one row per
//! item by its path inside the source ("" is the source itself), stamped with the walk that last saw
//! it; a finished walk sweeps the rows it didn't see. When that would take more than half of a source
//! of over a hundred items at once, the origin may have gone missing instead, so the sweep waits for
//! the next finished walk to miss the same rows. `tag` is what people added and no walk touches.
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use unicode_normalization::UnicodeNormalization;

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
        placeholder INTEGER NOT NULL DEFAULT 0,
        seen INTEGER NOT NULL
    ) WITHOUT ROWID;
    CREATE INDEX record_parent ON record (parent, name);
    CREATE INDEX record_content ON record (content_id);
    CREATE INDEX record_pending ON record (kind, text_state);
    CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
    CREATE TABLE tag (
        path TEXT NOT NULL,
        name TEXT NOT NULL,
        color INTEGER NOT NULL DEFAULT 0,
        at INTEGER NOT NULL,
        PRIMARY KEY (path, name)
    ) WITHOUT ROWID;
    CREATE INDEX tag_name ON tag (name);
    CREATE TABLE media (
        path TEXT PRIMARY KEY,
        details TEXT NOT NULL,
        taken_at INTEGER
    ) WITHOUT ROWID;
    CREATE INDEX media_taken ON media (taken_at);"];

pub const FOLDER: i64 = 1;
pub const FILE: i64 = 2;
pub const LINK: i64 = 3;

/// How far a file's contents have been read, 0 being not yet.
pub const READ: i64 = 1;
/// Only identified, since the place isn't read for its contents.
pub const IDENTIFIED: i64 = 2;
/// It couldn't be read. The next walk has it tried again.
pub const UNREADABLE: i64 = 3;

const SWEEP_FUSE_FROM: i64 = 100;

fn too_many(gone: i64, of: i64) -> bool {
    of > SWEEP_FUSE_FROM && gone * 2 > of
}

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
    /// Shown by the place, with no bytes to copy.
    pub online_only: bool,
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

/// A name or path as a disk or a service compares it that takes no note of capitals, or of the two
/// ways to write an accent.
pub fn folded(path: &str) -> String {
    path.nfd().flat_map(char::to_lowercase).nfc().collect()
}

/// Whether two names are one to such a disk or service.
pub fn same_name(one: &str, other: &str) -> bool {
    folded(one) == folded(other)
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
        online_only: row.get::<_, i64>("placeholder")? != 0,
    })
}

pub enum Sweep {
    Swept(Vec<String>),
    Refused { would_remove: i64, of: i64 },
}

pub struct Store {
    db: Mutex<Connection>,
}

pub type Located = (Record, f64, f64, Option<i64>);

impl Store {
    pub fn open(dir: &Path) -> SourceResult<Self> {
        files::fs::create_dir_all(dir)?;
        let db = files::fs::open_sqlite(dir.join("source.db"))?;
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
        transaction.commit()?;
        Ok(gone)
    }

    /// Keeps what a folder held when the walk couldn't read it.
    pub fn keep_under(&self, walk: i64, folder: &str) -> SourceResult<()> {
        self.lock().execute(
            "UPDATE record SET seen = ?1 WHERE substr(path, 1, length(?2)) = ?2",
            params![walk, format!("{folder}/")],
        )?;
        Ok(())
    }

    pub fn sweep(&self, walk: i64) -> SourceResult<Sweep> {
        let doubted: Option<i64> = self
            .meta("doubted_walk")?
            .and_then(|value| value.parse().ok());
        let mut connection = self.lock();
        let total: i64 =
            connection.query_row("SELECT count(*) FROM record", [], |row| row.get(0))?;
        let stale: i64 = connection.query_row(
            "SELECT count(*) FROM record WHERE seen < ?1",
            params![walk],
            |row| row.get(0),
        )?;
        // What the walk before this one missed too is really gone.
        let twice: i64 = connection.query_row(
            "SELECT count(*) FROM record WHERE seen < ?1",
            params![doubted.unwrap_or(0)],
            |row| row.get(0),
        )?;
        if too_many(stale, total) && too_many(stale - twice, total - twice) {
            drop(connection);
            self.set_meta("doubted_walk", &walk.to_string())?;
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
        transaction.execute("DELETE FROM meta WHERE key = 'doubted_walk'", [])?;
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

    /// What has every word in its name, in a folder and all it holds.
    pub fn find_names(
        &self,
        words: &[String],
        folder: &str,
        limit: usize,
    ) -> SourceResult<Vec<Record>> {
        let connection = self.lock();
        let mut statement = connection.prepare(
            "SELECT * FROM record WHERE path != '' AND path != ?1
             AND (?1 = '' OR substr(path, 1, length(?1) + 1) = ?1 || '/')
             ORDER BY length(path) LIMIT 200000",
        )?;
        let rows = statement.query_map(params![folder], record)?;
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
             AND text_state = 0 LIMIT ?2",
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

    /// As `set_content`, only if the file is still the one that was read.
    pub fn set_read(
        &self,
        read: &Record,
        content_id: Option<&str>,
        text_state: i64,
    ) -> SourceResult<()> {
        self.lock().execute(
            "UPDATE record SET content_id = COALESCE(?2, content_id), text_state = ?3
             WHERE path = ?1 AND size = ?4 AND modified = ?5",
            params![
                read.path,
                content_id,
                text_state,
                read.size as i64,
                read.modified
            ],
        )?;
        Ok(())
    }

    /// Has the files that couldn't be read before tried once more.
    pub fn retry_unreadable(&self) -> SourceResult<()> {
        self.lock().execute(
            "UPDATE record SET text_state = 0 WHERE text_state = ?1",
            params![UNREADABLE],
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

    pub fn tags_of(&self, path: &str) -> SourceResult<Vec<Tag>> {
        let connection = self.lock();
        let mut statement =
            connection.prepare_cached("SELECT name, color FROM tag WHERE path = ?1 ORDER BY at")?;
        let rows = statement.query_map(params![path], |row| {
            Ok(Tag {
                name: row.get(0)?,
                color: row.get(1)?,
            })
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

    /// Has tags follow an item, and all that is in it, to its new path.
    pub fn move_tags(&self, from: &str, to: &str) -> SourceResult<()> {
        self.lock().execute(
            "UPDATE OR REPLACE tag SET path = ?2 || substr(path, length(?1) + 1)
             WHERE path = ?1 OR substr(path, 1, length(?1) + 1) = ?1 || '/'",
            params![from, to],
        )?;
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

    pub fn located(&self, limit: usize) -> SourceResult<Vec<Located>> {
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

    /// Forgets everything found here, for a place that now leads somewhere else. The person's tags
    /// stay, and show again on what has the same path there.
    pub fn forget_all(&self) -> SourceResult<()> {
        self.lock().execute_batch(
            "BEGIN; DELETE FROM record; DELETE FROM media;
             DELETE FROM meta WHERE key = 'doubted_walk'; COMMIT;",
        )?;
        Ok(())
    }

    pub fn forget_text(&self) -> SourceResult<()> {
        self.lock()
            .execute("UPDATE record SET text_state = 0", [])?;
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

/// Whether a name a place gave can stand for one item on this computer. A server may answer with
/// any text, and one such as `..` must never climb out of a folder.
pub fn nameable(name: &str) -> bool {
    !(name.is_empty()
        || name == "."
        || name == ".."
        || name.contains(['/', '\0'])
        || (cfg!(windows) && name.contains(['\\', ':'])))
}

/// Whether every name in a path below a place's top is one `nameable` takes.
pub fn plain_path(path: &str) -> bool {
    path.is_empty() || path.split('/').all(nameable)
}

pub fn absolute(root: &Path, relative: &str) -> SourceResult<PathBuf> {
    let mut path = root.to_path_buf();
    for part in relative.split('/').filter(|part| !part.is_empty()) {
        if !nameable(part) {
            return Err(crate::SourceError::Invalid(
                "That name can't be used.".into(),
            ));
        }
        path.push(part);
    }
    Ok(path)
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
    fn what_two_walks_in_a_row_miss_is_gone_however_much_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let all: Vec<Seen> = (0..200).map(|n| seen(&format!("f{n}"))).collect();
        let walk = |found: &[Seen]| {
            let walk = store.begin_walk().unwrap();
            store.put(walk, found).unwrap();
            store.sweep(walk).unwrap()
        };
        walk(&all);
        assert!(matches!(
            walk(&all[..60]),
            Sweep::Refused {
                would_remove: 140,
                of: 200
            }
        ));
        // Too many others are missing this time, so nothing is settled yet.
        assert!(matches!(walk(&all[60..110]), Sweep::Refused { .. }));
        assert_eq!(store.totals().unwrap().0, 200);
        assert!(matches!(walk(&all[60..110]), Sweep::Swept(gone) if gone.len() == 150));
        assert_eq!(store.totals().unwrap().0, 50);
        // Files that came back end the doubt.
        walk(&all);
        assert!(matches!(walk(&all[..20]), Sweep::Refused { .. }));
        assert!(matches!(walk(&all), Sweep::Swept(gone) if gone.is_empty()));
        assert!(matches!(walk(&all[..20]), Sweep::Refused { .. }));
    }

    #[test]
    fn a_folder_that_could_not_be_read_keeps_what_it_held() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let first = store.begin_walk().unwrap();
        store
            .put(
                first,
                &["shut/a", "shut/deep/b", "shutter", "open"].map(seen),
            )
            .unwrap();
        let second = store.begin_walk().unwrap();
        store.put(second, &[seen("open")]).unwrap();
        store.keep_under(second, "shut").unwrap();
        assert!(matches!(store.sweep(second).unwrap(), Sweep::Swept(gone) if gone == ["shutter"]));
        assert!(store.get("shut/deep/b").unwrap().is_some());
    }

    #[test]
    fn paths_split_into_parent_and_name() {
        assert_eq!(parent_of("a/b/c.txt"), "a/b");
        assert_eq!(name_of("a/b/c.txt"), "c.txt");
        assert_eq!(parent_of("c.txt"), "");
    }

    #[test]
    fn a_path_from_a_place_never_climbs_out_of_its_folder() {
        let root = Path::new("/top");
        assert_eq!(
            absolute(root, "/a/b.txt").unwrap(),
            Path::new("/top/a/b.txt")
        );
        for bad in ["..", "a/../../b", "./a", "a\0b"] {
            assert!(absolute(root, bad).is_err(), "{bad:?}");
            assert!(!plain_path(bad), "{bad:?}");
        }
        assert!(plain_path("a/b") && plain_path("") && !plain_path("a//b"));
    }
}
