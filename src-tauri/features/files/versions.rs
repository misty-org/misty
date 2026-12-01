//! Earlier versions of files on this computer, kept before something replaces them: an agent's
//! write, Files replacing on a copy or a move. The bytes go into Misty's data folder
//! (`<shared>/versions/`), named by their BLAKE3 hash so a version saved twice is kept once, and
//! `versions.db` says which file each was, when, and who replaced it. Versions are thinned by age
//! (every one from the last day, the newest of each hour to a week, of each day to 30 days, none
//! older) and capped by the size chosen in Settings (10 GB unless changed; oldest first). Restoring keeps the bytes it replaces as a version too.
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::Value;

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
    file_access::paths::misty_shared_dir("versions")
}

fn open() -> Option<Connection> {
    let dir = dir()?;
    file_access::fs::create_dir_all(dir.join("blobs")).ok()?;
    let db = file_access::fs::open_sqlite(dir.join("versions.db")).ok()?;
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

fn hash_of(path: &Path) -> Option<String> {
    let mut file = file_access::fs::File::open(path).ok()?;
    let mut hasher = blake3::Hasher::new();
    std::io::copy(&mut file, &mut hasher).ok()?;
    Some(hasher.finalize().to_hex().to_string())
}

fn limit() -> u64 {
    CHOSEN_LIMIT.load(std::sync::atomic::Ordering::SeqCst)
}

pub fn load_limit(store: &database::store::Store) {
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
            cap(&db);
        }
        Ok(())
    })
    .await
}

pub fn keep(path: &Path, who: &str) -> Option<i64> {
    let metadata = file_access::fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MOST_FILE {
        return None;
    }
    let _held = LOCK.lock().ok()?;
    let hash = hash_of(path)?;
    let stored = blob(&hash)?;
    if !file_access::fs::is_file(&stored) {
        file_access::fs::create_dir_all(stored.parent()?).ok()?;
        let partial = stored.with_extension("partial");
        file_access::fs::copy(path, &partial).ok()?;
        file_access::fs::rename(&partial, &stored).ok()?;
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
        params![key(path), hash, metadata.len() as i64, at, who],
    )
    .ok()?;
    let id = db.last_insert_rowid();
    thin(&db, &key(path), at);
    cap(&db);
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
            let _ = file_access::fs::remove_file(stored);
        }
    }
}

fn cap(db: &Connection) {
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
                "SELECT id FROM version ORDER BY at_ms ASC LIMIT 1",
                [],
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
        .filter(|stored| file_access::fs::is_file(stored))
        .ok_or_else(|| "That version isn't kept any more.".to_string())
}

pub fn restore(path: &Path, id: i64, who: &str) -> Result<(), String> {
    let stored = stored_for(path, id)?;
    if file_access::fs::is_file(path) {
        keep(path, who).ok_or("Misty couldn't keep the current version first.")?;
    }
    let parent = path.parent().ok_or("That file has no folder.")?;
    let name = path
        .file_name()
        .ok_or("That file has no name.")?
        .to_string_lossy()
        .into_owned();
    let partial = parent.join(format!(".misty-{}.part", uuid::Uuid::new_v4().simple()));
    file_access::fs::copy(&stored, &partial).map_err(|error| error.to_string())?;
    if let Err(error) = file_access::fs::rename(&partial, parent.join(&name)) {
        let _ = file_access::fs::remove_file(&partial);
        return Err(error.to_string());
    }
    crate::files::search::note_added(path);
    Ok(())
}

pub fn copy_of(path: &Path, id: i64) -> Result<PathBuf, String> {
    let stored = stored_for(path, id)?;
    let dir = dir()
        .ok_or("Misty has no folder for versions.")?
        .join("open")
        .join(id.to_string());
    file_access::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let name = path.file_name().ok_or("That file has no name.")?;
    let copy = dir.join(name);
    file_access::fs::copy(&stored, &copy).map_err(|error| error.to_string())?;
    Ok(copy)
}

#[tauri::command]
pub async fn files_versions(webview: tauri::Webview, path: String) -> Result<Vec<Version>, String> {
    crate::project::person_window(&webview)?;
    let path = super::asked_paths(&[path])?
        .into_iter()
        .next()
        .ok_or("Name a file.")?;
    super::gated::stat(&path).map_err(|error| error.to_string())?;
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
    super::blocking(move || restore(&path, id, "person")).await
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
