//! The earlier versions of a file, kept when Misty or an agent changes it. The app and its background
//! program use one folder and one database, `versions` in Misty's shared data, so each finds what the
//! other kept. A version belongs to the file's real path.
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Serialize;

use crate::files::disk::{checked::Gate, gated, CheckedDir, WalkFor};
use crate::files::staged::Staged;
use crate::files::{real_path, Access};

const HOUR: i64 = 60 * 60 * 1000;
const DAY: i64 = 24 * HOUR;
const KEEP_DAYS: i64 = 30;
/// How much is kept in all, unless the person chose something else.
pub const LIMIT: u64 = 10 * 1024 * 1024 * 1024;
const MOST_FILE: u64 = 2 * 1024 * 1024 * 1024;
/// How long to wait for the other program to finish with the database.
const BUSY: Duration = Duration::from_secs(20);

static LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub id: i64,
    pub size: u64,
    pub at_ms: i64,
    pub who: String,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

fn dir() -> Option<PathBuf> {
    crate::files::paths::misty_shared_dir("versions")
}

fn blobs() -> Option<PathBuf> {
    dir().map(|dir| dir.join("blobs"))
}

fn open() -> Option<Connection> {
    crate::files::fs::create_dir_all(blobs()?).ok()?;
    let db = crate::files::fs::open_sqlite(dir()?.join("versions.db")).ok()?;
    db.busy_timeout(BUSY).ok()?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS version (
            id INTEGER PRIMARY KEY, path TEXT NOT NULL, hash TEXT NOT NULL,
            size INTEGER NOT NULL, at_ms INTEGER NOT NULL, who TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS version_path ON version (path, at_ms);
         CREATE INDEX IF NOT EXISTS version_hash ON version (hash);
         CREATE TABLE IF NOT EXISTS most_kept (one INTEGER PRIMARY KEY, bytes INTEGER NOT NULL);",
    )
    .ok()?;
    Some(db)
}

fn blob(hash: &str) -> Option<PathBuf> {
    blobs().map(|blobs| blobs.join(&hash[..2]).join(hash))
}

fn key(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The names a file's versions may be under: its real path, and the path that was asked for, which
/// is what they were kept under before.
fn keys(path: &Path) -> (String, String) {
    let real = real_path::resolve(path).unwrap_or_else(|_| path.to_path_buf());
    (key(&real), key(path))
}

/// Copies what is left of a file while working out its hash. Says how long it was too.
fn hash_into(mut file: impl Read, mut to: impl Write) -> io::Result<(String, u64)> {
    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let mut size = 0;
    loop {
        let read = match file.read(&mut buffer) {
            Ok(0) => return Ok((hasher.finalize().to_hex().to_string(), size)),
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        hasher.update(&buffer[..read]);
        to.write_all(&buffer[..read])?;
        size += read as u64;
    }
}

/// Sets how much is kept in all, for the app and its background program alike.
pub fn set_limit(bytes: u64) {
    if let Some(db) = open() {
        let _ = db.execute(
            "INSERT INTO most_kept (one, bytes) VALUES (1, ?1)
             ON CONFLICT (one) DO UPDATE SET bytes = excluded.bytes",
            [i64::try_from(bytes).unwrap_or(i64::MAX)],
        );
    }
}

fn limit(db: &Connection) -> u64 {
    db.query_row("SELECT bytes FROM most_kept WHERE one = 1", [], |row| {
        row.get::<_, i64>(0)
    })
    .optional()
    .ok()
    .flatten()
    .and_then(|bytes| u64::try_from(bytes).ok())
    .unwrap_or(LIMIT)
}

/// Keeps what a file says now. None when it couldn't be, and nothing may change the file then.
pub fn keep(path: &Path, who: &str) -> Option<i64> {
    let real = real_path::resolve(path).ok()?;
    keep_through(&real, who, Gate::App)
}

/// As `keep`, through the gate of whoever changes the file.
pub fn keep_for(path: &Path, who: &str, gate: WalkFor) -> Option<i64> {
    keep_through(path, who, gate.gate())
}

fn keep_through(path: &Path, who: &str, gate: Gate) -> Option<i64> {
    let (dir, name) = CheckedDir::open_parent(path, Access::Read, gate).ok()?;
    keep_open(path, who, dir.open_file(&name).ok()?)
}

/// What a file says, set aside among the kept ones until it gets its name there. Only one of these
/// is made at a time in a program, so the program's own number is enough of a name.
fn set_aside(file: &mut File) -> io::Result<(PathBuf, String, u64)> {
    let folder = blobs().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    let aside = folder.join(format!("{}.partial", std::process::id()));
    let _ = crate::files::fs::remove_file(&aside);
    file.seek(SeekFrom::Start(0))?;
    let permissions = file.metadata()?.permissions();
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    crate::files::check(&aside, Access::Write)?;
    let mut to = options.open(&aside)?;
    let (hash, size) = hash_into(file, &mut to)?;
    to.set_permissions(permissions)?;
    to.sync_all()?;
    Ok((aside, hash, size))
}

/// Keeps what an open file says. What is kept is what was read, whatever happens at its path.
pub(crate) fn keep_open(path: &Path, who: &str, mut file: File) -> Option<i64> {
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > MOST_FILE {
        return None;
    }
    let _held = LOCK.lock().ok()?;
    let mut db = open()?;
    let (mut hash, mut size) = hash_into(&mut file, io::sink()).ok()?;
    let mut aside = None;
    if !crate::files::fs::is_file(blob(&hash)?) {
        // The file may have changed since, so what counts is what was copied.
        let (at, copied, copied_size) = set_aside(&mut file).ok()?;
        (hash, size, aside) = (copied, copied_size, Some(at));
    }
    // From here on the other program changes nothing, so what is found kept stays.
    let work = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .ok()?;
    let stored = blob(&hash)?;
    if !crate::files::fs::is_file(&stored) {
        let from = match aside.take() {
            Some(at) => at,
            None => {
                let (at, copied, copied_size) = set_aside(&mut file).ok()?;
                if (&copied, copied_size) != (&hash, size) {
                    return None;
                }
                at
            }
        };
        crate::files::fs::create_dir_all(stored.parent()?).ok()?;
        crate::files::fs::rename(from, &stored).ok()?;
    }
    if let Some(left) = aside {
        let _ = crate::files::fs::remove_file(left);
    }
    let id = note(&work, path, who, &hash, size)?;
    work.commit().ok()?;
    Some(id)
}

fn note(db: &Connection, path: &Path, who: &str, hash: &str, size: u64) -> Option<i64> {
    let ((real, asked), at) = (keys(path), now_ms());
    let same: Option<i64> = db
        .query_row(
            "SELECT id FROM version WHERE path IN (?1, ?2) AND hash = ?3 ORDER BY at_ms DESC LIMIT 1",
            params![real, asked, hash],
            |row| row.get(0),
        )
        .optional()
        .ok()?;
    if let Some(id) = same {
        db.execute(
            "UPDATE version SET at_ms = ?2, who = ?3 WHERE id = ?1",
            params![id, at, who],
        )
        .ok()?;
        return Some(id);
    }
    db.execute(
        "INSERT INTO version (path, hash, size, at_ms, who) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![real, hash, size as i64, at, who],
    )
    .ok()?;
    let id = db.last_insert_rowid();
    thin(db, &real, at);
    cap(db, id);
    Some(id)
}

fn thin(db: &Connection, path: &str, now: i64) {
    let Ok(mut statement) =
        db.prepare("SELECT id, at_ms FROM version WHERE path = ?1 ORDER BY at_ms DESC")
    else {
        return;
    };
    let rows: Vec<(i64, i64)> = statement
        .query_map([path], |row| Ok((row.get(0)?, row.get(1)?)))
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    let mut drop = Vec::new();
    for (id, at) in rows {
        let age = now - at;
        let bucket = if age <= DAY {
            continue;
        } else if age <= 7 * DAY {
            ("hour", at / HOUR)
        } else if age <= KEEP_DAYS * DAY {
            ("day", at / DAY)
        } else {
            drop.push(id);
            continue;
        };
        if !seen.insert(bucket) {
            drop.push(id);
        }
    }
    for id in drop {
        forget(db, id);
    }
}

fn forget(db: &Connection, id: i64) {
    let hash: Option<String> = db
        .query_row("SELECT hash FROM version WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .optional()
        .ok()
        .flatten();
    let _ = db.execute("DELETE FROM version WHERE id = ?1", [id]);
    let Some(hash) = hash else {
        return;
    };
    let still: i64 = db
        .query_row(
            "SELECT count(*) FROM version WHERE hash = ?1",
            [&hash],
            |row| row.get(0),
        )
        .unwrap_or(1);
    if still == 0 {
        if let Some(stored) = blob(&hash) {
            let _ = crate::files::fs::remove_file(stored);
        }
    }
}

/// Drops the oldest versions until the rest fit the limit, but never the one just kept, which
/// someone may be about to rely on.
fn cap(db: &Connection, just_kept: i64) {
    let total = |db: &Connection| -> u64 {
        db.query_row(
            "SELECT COALESCE(sum(size), 0) FROM (SELECT hash, max(size) AS size FROM version GROUP BY hash)",
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap_or(0) as u64
    };
    let most = limit(db);
    while total(db) > most {
        let oldest: Option<i64> = db
            .query_row(
                "SELECT id FROM version WHERE id IS NOT ?1 ORDER BY at_ms ASC LIMIT 1",
                [just_kept],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten();
        match oldest {
            Some(id) => forget(db, id),
            None => break,
        }
    }
}

pub fn list(path: &Path) -> Vec<Version> {
    let Some(db) = open() else {
        return Vec::new();
    };
    let Ok(mut statement) = db.prepare(
        "SELECT id, size, at_ms, who FROM version
         WHERE path IN (?1, ?2) AND at_ms >= ?3 ORDER BY at_ms DESC",
    ) else {
        return Vec::new();
    };
    let (real, asked) = keys(path);
    statement
        .query_map(params![real, asked, now_ms() - KEEP_DAYS * DAY], |row| {
            Ok(Version {
                id: row.get(0)?,
                size: row.get::<_, i64>(1)? as u64,
                at_ms: row.get(2)?,
                who: row.get(3)?,
            })
        })
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default()
}

fn stored_for(path: &Path, id: i64) -> io::Result<PathBuf> {
    let db = open().ok_or_else(|| io::Error::other("Misty couldn't open its versions."))?;
    let (real, asked) = keys(path);
    let hash: Option<String> = db
        .query_row(
            "SELECT hash FROM version WHERE id = ?1 AND path IN (?2, ?3)",
            params![id, real, asked],
            |row| row.get(0),
        )
        .optional()
        .map_err(io::Error::other)?;
    hash.and_then(|hash| blob(&hash))
        .filter(|stored| crate::files::fs::is_file(stored))
        .ok_or_else(|| io::Error::other("That version isn't kept any more."))
}

pub fn bytes_of(path: &Path, id: i64) -> Option<Vec<u8>> {
    crate::files::fs::read(stored_for(path, id).ok()?).ok()
}

/// Brings a version back in a place that is open to Misty itself.
pub fn restore(path: &Path, id: i64, who: &str) -> io::Result<()> {
    let real = real_path::resolve(path)?;
    restore_through(&real, id, who, Gate::App, &gated::held_name())
}

/// As `restore`, through the gate of whoever wants the version back. `held` is the name the bytes
/// are under while they are written.
pub fn restore_for(path: &Path, id: i64, who: &str, gate: WalkFor, held: &OsStr) -> io::Result<()> {
    restore_through(path, id, who, gate.gate(), held)
}

/// The file keeps its permissions and tags, the bytes it has now are kept as a version first, and it
/// changes in one step or not at all.
fn restore_through(path: &Path, id: i64, who: &str, gate: Gate, held: &OsStr) -> io::Result<()> {
    let stored = stored_for(path, id)?;
    let (dir, name) = CheckedDir::open_parent(path, Access::Write, gate)?;
    let now = match dir.metadata(&name) {
        Ok(meta) if meta.is_file() => Some(meta),
        Ok(_) => return Err(io::Error::other("That isn't a file any more.")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    crate::files::check(&stored, Access::Read)?;
    let mut from = File::open(&stored)?;
    let Some(meta) = now else {
        let permissions = from.metadata()?.permissions();
        return Staged::new(&dir, held, &mut from, Some(permissions))?.land_new(&name);
    };
    // Written out before the current bytes are kept, since keeping them may drop an old version, and
    // this can be the one.
    let staged = Staged::over(&dir, &name, held, &mut from, &meta)?;
    let current = dir.open_file(&name)?;
    if keep_open(path, who, current).is_none() {
        return Err(io::Error::other(
            "Misty couldn't keep the current version first.",
        ));
    }
    staged.land_over(&name)
}

pub fn copy_of(path: &Path, id: i64) -> Result<PathBuf, String> {
    let stored = stored_for(path, id).map_err(|error| error.to_string())?;
    let dir = dir()
        .ok_or("Misty has no folder for versions.")?
        .join("open")
        .join(id.to_string());
    crate::files::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let name = path.file_name().ok_or("That file has no name.")?;
    let copy = dir.join(name);
    crate::files::fs::copy(&stored, &copy).map_err(|error| error.to_string())?;
    Ok(copy)
}

#[cfg(test)]
#[path = "versions_tests.rs"]
pub(crate) mod tests;
