use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use ::files::disk::{place, Attributes, CheckedDir};
use ::files::Access;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;

use super::{files_gate, listing::io_text};

const HOUR: i64 = 60 * 60 * 1000;
const DAY: i64 = 24 * HOUR;
const KEEP_DAYS: i64 = 30;
const LIMIT: u64 = 10 * 1024 * 1024 * 1024;
const MOST_FILE: u64 = 2 * 1024 * 1024 * 1024;

const LIMIT_SCOPE: &str = "files:versions-limit";

static LOCK: Mutex<()> = Mutex::new(());
static CHOSEN_LIMIT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(LIMIT);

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
    ::files::paths::misty_shared_dir("versions")
}

fn open() -> Option<Connection> {
    let dir = dir()?;
    ::files::fs::create_dir_all(dir.join("blobs")).ok()?;
    let db = ::files::fs::open_sqlite(dir.join("versions.db")).ok()?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS version (
            id INTEGER PRIMARY KEY, path TEXT NOT NULL, hash TEXT NOT NULL,
            size INTEGER NOT NULL, at_ms INTEGER NOT NULL, who TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS version_path ON version (path, at_ms);
         CREATE INDEX IF NOT EXISTS version_hash ON version (hash);",
    )
    .ok()?;
    Some(db)
}

fn blob(hash: &str) -> Option<PathBuf> {
    dir().map(|dir| dir.join("blobs").join(&hash[..2]).join(hash))
}

fn key(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn hash_of(mut file: impl io::Read) -> Option<String> {
    let mut hasher = blake3::Hasher::new();
    std::io::copy(&mut file, &mut hasher).ok()?;
    Some(hasher.finalize().to_hex().to_string())
}

fn limit() -> u64 {
    CHOSEN_LIMIT.load(std::sync::atomic::Ordering::SeqCst)
}

pub fn load_limit(store: &storage::store::Store) {
    let read = store.connect().ok().and_then(|connection| {
        connection
            .query_row(
                "SELECT document FROM settings_state WHERE scope = ?1",
                [LIMIT_SCOPE],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .ok()
            .flatten()
    });
    let chosen = read
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .map(|value| value.as_u64().unwrap_or(u64::MAX))
        .unwrap_or(LIMIT);
    CHOSEN_LIMIT.store(chosen, std::sync::atomic::Ordering::SeqCst);
}

#[tauri::command]
pub async fn files_set_versions_limit(
    webview: tauri::Webview,
    state: tauri::State<'_, crate::app::runtime::MistyRuntime>,
    bytes: Option<u64>,
) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    if bytes.is_some_and(|bytes| bytes < 100 * 1024 * 1024) {
        return Err("Keep at least 100 MB of versions.".into());
    }
    let store = state.environment.store();
    let value = bytes.map_or(Value::Null, Value::from);
    super::blocking(move || {
        let connection = store
            .connect()
            .map_err(|_| "Misty couldn't read its settings.".to_string())?;
        connection
            .execute(
                "INSERT INTO settings_state (scope, revision, document) VALUES (?1, 1, ?2)
                 ON CONFLICT(scope) DO UPDATE SET revision = revision + 1, document = excluded.document",
                params![LIMIT_SCOPE, value.to_string()],
            )
            .map_err(|_| "Misty couldn't save its settings.".to_string())?;
        CHOSEN_LIMIT.store(bytes.unwrap_or(u64::MAX), std::sync::atomic::Ordering::SeqCst);
        if let Some(db) = open() {
            let _held = LOCK.lock();
            cap(&db, None);
        }
        Ok(())
    })
    .await
}

pub fn keep(path: &Path, who: &str) -> Option<i64> {
    let metadata = ::files::fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MOST_FILE {
        return None;
    }
    let _held = LOCK.lock().ok()?;
    let hash = hash_of(::files::fs::File::open(path).ok()?)?;
    keep_as(path, who, hash, metadata.len(), |partial| {
        ::files::fs::copy(path, partial).map(drop)
    })
}

/// As `keep`, for a change made in the person's Files windows, which reach more than the rest of
/// Misty does.
pub(crate) fn keep_for_files(path: &Path, who: &str) -> Option<i64> {
    let metadata = files_gate::stat(path).ok()?;
    if !metadata.is_file() || metadata.len() > MOST_FILE {
        return None;
    }
    let _held = LOCK.lock().ok()?;
    let hash = hash_of(files_gate::open_read(path).ok()?)?;
    keep_as(path, who, hash, metadata.len(), |partial| {
        let mut from = files_gate::open_read(path)?;
        let mut to = ::files::fs::File::create(partial)?;
        io::copy(&mut from, &mut to)?;
        to.sync_all()?;
        ::files::fs::set_permissions(partial, metadata.permissions())
    })
}

fn keep_as(
    path: &Path,
    who: &str,
    hash: String,
    size: u64,
    store: impl FnOnce(&Path) -> io::Result<()>,
) -> Option<i64> {
    let stored = blob(&hash)?;
    if !::files::fs::is_file(&stored) {
        ::files::fs::create_dir_all(stored.parent()?).ok()?;
        let partial = stored.with_extension("partial");
        store(&partial).ok()?;
        ::files::fs::rename(&partial, &stored).ok()?;
    }
    let db = open()?;
    let at = now_ms();
    let same: Option<i64> = db
        .query_row(
            "SELECT id FROM version WHERE path = ?1 AND hash = ?2 ORDER BY at_ms DESC LIMIT 1",
            params![key(path), hash],
            |row| row.get(0),
        )
        .optional()
        .ok()?;
    if let Some(id) = same {
        let _ = db.execute(
            "UPDATE version SET at_ms = ?2, who = ?3 WHERE id = ?1",
            params![id, at, who],
        );
        return Some(id);
    }
    db.execute(
        "INSERT INTO version (path, hash, size, at_ms, who) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![key(path), hash, size as i64, at, who],
    )
    .ok()?;
    let id = db.last_insert_rowid();
    thin(&db, &key(path), at);
    cap(&db, Some(id));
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
            let _ = ::files::fs::remove_file(stored);
        }
    }
}

/// Drops the oldest versions until the rest fit the limit, but never the one just kept, which
/// someone may be about to rely on.
fn cap(db: &Connection, just_kept: Option<i64>) {
    let total = |db: &Connection| -> u64 {
        db.query_row(
            "SELECT COALESCE(sum(size), 0) FROM (SELECT hash, max(size) AS size FROM version GROUP BY hash)",
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap_or(0) as u64
    };
    let most = limit();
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
        "SELECT id, size, at_ms, who FROM version WHERE path = ?1 AND at_ms >= ?2 ORDER BY at_ms DESC",
    ) else {
        return Vec::new();
    };
    statement
        .query_map(params![key(path), now_ms() - KEEP_DAYS * DAY], |row| {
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

fn stored_for(path: &Path, id: i64) -> Result<PathBuf, String> {
    let db = open().ok_or("Misty couldn't open its versions.")?;
    let hash: String = db
        .query_row(
            "SELECT hash FROM version WHERE id = ?1 AND path = ?2",
            params![id, key(path)],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?
        .ok_or("That version isn't kept any more.")?;
    blob(&hash)
        .filter(|stored| ::files::fs::is_file(stored))
        .ok_or_else(|| "That version isn't kept any more.".to_string())
}

pub fn bytes_of(path: &Path, id: i64) -> Option<Vec<u8>> {
    ::files::fs::read(stored_for(path, id).ok()?).ok()
}

pub fn restore(path: &Path, id: i64, who: &str) -> Result<(), String> {
    let stored = stored_for(path, id)?;
    let parent = path.parent().ok_or("That file has no folder.")?;
    let name = path
        .file_name()
        .ok_or("That file has no name.")?
        .to_string_lossy()
        .into_owned();
    let partial = parent.join(format!(".misty-{}.part", uuid::Uuid::new_v4().simple()));
    // Copied before the current bytes are kept, since keeping them may drop an old version, and this
    // can be the one.
    let put = ::files::fs::copy(&stored, &partial)
        .map_err(|error| error.to_string())
        .and_then(|_| {
            if ::files::fs::is_file(path) {
                keep(path, who).ok_or("Misty couldn't keep the current version first.")?;
            }
            ::files::fs::rename(&partial, parent.join(&name)).map_err(|error| error.to_string())
        });
    if put.is_err() {
        let _ = ::files::fs::remove_file(&partial);
    }
    put
}

/// As `restore`, for the person's Files windows. The file keeps its permissions and tags, the
/// bytes it has now are kept as a version first, and it changes in one step or not at all.
pub(crate) fn restore_for_files(path: &Path, id: i64, who: &str) -> Result<(), String> {
    let stored = stored_for(path, id)?;
    let text = |error: io::Error| io_text(&error);
    let (dir, name) = files_gate::parent(path, Access::Write).map_err(text)?;
    let now = match dir.metadata(&name) {
        Ok(meta) if meta.is_file() => Some(meta),
        Ok(_) => return Err("That isn't a file any more.".into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(text(error)),
    };
    let made = super::unfinished::Unfinished::new(dir.path());
    let held = made.name();
    let Some(meta) = now else {
        return write_new(&dir, held, &stored)
            .and_then(|()| place::rename_new(&dir, held, &dir, &name))
            .map_err(text);
    };
    // Written out before the current bytes are kept, since keeping them may drop an old version, and
    // this can be the one.
    let mut from = ::files::fs::File::open(&stored).map_err(text)?;
    write_over_copy(&dir, &name, held, &mut from, &meta).map_err(text)?;
    keep_for_files(path, who).ok_or("Misty couldn't keep the current version first.")?;
    place::replace_with(&dir, held, &dir, &name).map_err(text)
}

fn write_new(dir: &CheckedDir, held: &OsStr, stored: &Path) -> io::Result<()> {
    let mut to = dir.create_file(held)?;
    let mut from = ::files::fs::File::open(stored)?;
    io::copy(&mut from, &mut to)?;
    to.set_permissions(::files::fs::metadata(stored)?.permissions())?;
    to.sync_all()
}

/// Writes new bytes into a copy of the file, which brings the file's tags and permissions along.
pub(super) fn write_over_copy(
    dir: &CheckedDir,
    name: &OsStr,
    held: &OsStr,
    from: &mut dyn io::Read,
    now: &std::fs::Metadata,
) -> io::Result<()> {
    place::clone_or_copy_new(dir, name, dir, held)?;
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        Some(now.permissions().mode())
    };
    #[cfg(not(unix))]
    let mode: Option<u32> = {
        let _ = now;
        None
    };
    let writable = Attributes {
        mode: mode.map(|mode| mode | 0o200),
        ..Attributes::default()
    };
    dir.set_attributes(held, &writable)?;
    let mut to = dir.open_write(held)?;
    to.set_len(0)?;
    io::copy(from, &mut to)?;
    let kept = Attributes {
        mode,
        ..Attributes::default()
    };
    dir.set_attributes(held, &kept)?;
    to.sync_all()
}

pub fn copy_of(path: &Path, id: i64) -> Result<PathBuf, String> {
    let stored = stored_for(path, id)?;
    let dir = dir()
        .ok_or("Misty has no folder for versions.")?
        .join("open")
        .join(id.to_string());
    ::files::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let name = path.file_name().ok_or("That file has no name.")?;
    let copy = dir.join(name);
    ::files::fs::copy(&stored, &copy).map_err(|error| error.to_string())?;
    Ok(copy)
}

#[tauri::command]
pub async fn files_versions(webview: tauri::Webview, path: String) -> Result<Vec<Version>, String> {
    crate::project::person_window(&webview)?;
    let path = super::asked_paths(&[path])?
        .into_iter()
        .next()
        .ok_or("Name a file.")?;
    files_gate::stat(&path).map_err(|error| error.to_string())?;
    super::blocking(move || Ok(list(&path))).await
}

#[tauri::command]
pub async fn files_version_restore(
    webview: tauri::Webview,
    path: String,
    id: i64,
) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    let path = super::asked_paths(&[path])?
        .into_iter()
        .next()
        .ok_or("Name a file.")?;
    super::blocking(move || {
        // Files opens more than the rest of Misty does, except Misty's own folders, where an
        // agent's chat keeps its files.
        if files_gate::parent(&path, Access::Write).is_ok() {
            restore_for_files(&path, id, "person")
        } else {
            restore(&path, id, "person")
        }
    })
    .await
}

#[tauri::command]
pub async fn files_version_copy(
    webview: tauri::Webview,
    path: String,
    id: i64,
) -> Result<String, String> {
    crate::project::person_window(&webview)?;
    let path = super::asked_paths(&[path])?
        .into_iter()
        .next()
        .ok_or("Name a file.")?;
    super::blocking(move || copy_of(&path, id).map(|copy| copy.display().to_string())).await
}

pub fn agent_versions(path: &Path) -> Value {
    serde_json::json!(list(path))
}

#[cfg(test)]
#[path = "versions_tests.rs"]
pub(crate) mod tests;
