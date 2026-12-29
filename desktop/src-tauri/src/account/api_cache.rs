use misty_core::files::fs;
use std::{
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::{params, Connection};
use serde::Serialize;
use tauri::State;

use crate::app::runtime::MistyRuntime;

const MAX_BYTES: i64 = 128 * 1024 * 1024;
const MAX_ENTRY_BYTES: usize = 8 * 1024 * 1024;

struct Cache {
    connection: Connection,
    total_bytes: i64,
}

static CACHE: OnceLock<Mutex<Option<Cache>>> = OnceLock::new();

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct APICacheHit {
    pub body: String,
    pub fetched_at: i64,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

fn open(dir: PathBuf) -> Result<Cache, String> {
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // An older version's sealed cache; everything in it can be fetched again.
    for old in ["cache.sqlite", "cache.sqlite-wal", "cache.sqlite-shm"] {
        let _ = fs::remove_file(dir.join(old));
    }
    let path = dir.join("responses.sqlite");
    let connection = fs::open_sqlite(&path).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    connection
        .execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS entries(
               account TEXT NOT NULL,
               key TEXT NOT NULL,
               body TEXT NOT NULL,
               fetched_at INTEGER NOT NULL,
               size INTEGER NOT NULL,
               PRIMARY KEY(account, key)
             );
             CREATE INDEX IF NOT EXISTS entries_age ON entries(fetched_at);",
        )
        .map_err(|e| e.to_string())?;
    let total_bytes: i64 = connection
        .query_row("SELECT COALESCE(SUM(size),0) FROM entries", [], |row| {
            row.get(0)
        })
        .unwrap_or(0);
    Ok(Cache {
        connection,
        total_bytes,
    })
}

fn with_cache<T>(
    cache_dir: PathBuf,
    work: impl FnOnce(&mut Cache) -> Result<T, String>,
) -> Result<T, String> {
    let slot = CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = slot
        .lock()
        .map_err(|_| "The cache is unavailable".to_string())?;
    if guard.is_none() {
        *guard = Some(open(cache_dir)?);
    }
    work(guard.as_mut().expect("opened above"))
}

fn get(cache: &Cache, account: &str, key: &str) -> Result<Option<APICacheHit>, String> {
    Ok(cache
        .connection
        .query_row(
            "SELECT body, fetched_at FROM entries WHERE account=?1 AND key=?2",
            params![account, key],
            |row| {
                Ok(APICacheHit {
                    body: row.get(0)?,
                    fetched_at: row.get(1)?,
                })
            },
        )
        .ok())
}

fn put(cache: &mut Cache, account: &str, key: &str, body: &str) -> Result<(), String> {
    if body.len() > MAX_ENTRY_BYTES {
        return Ok(());
    }
    let size = body.len() as i64;
    let previous_size: i64 = cache
        .connection
        .query_row(
            "SELECT size FROM entries WHERE account=?1 AND key=?2",
            params![account, key],
            |row| row.get(0),
        )
        .unwrap_or(0);
    cache
        .connection
        .execute(
            "INSERT INTO entries(account, key, body, fetched_at, size) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(account, key) DO UPDATE SET body=?3, fetched_at=?4, size=?5",
            params![account, key, body, now_ms(), size],
        )
        .map_err(|e| e.to_string())?;
    cache.total_bytes = (cache.total_bytes - previous_size + size).max(0);
    evict(cache)
}

fn evict(cache: &mut Cache) -> Result<(), String> {
    if cache.total_bytes <= MAX_BYTES {
        return Ok(());
    }
    loop {
        let total: i64 = cache
            .connection
            .query_row("SELECT COALESCE(SUM(size),0) FROM entries", [], |row| {
                row.get(0)
            })
            .map_err(|e| e.to_string())?;
        cache.total_bytes = total;
        if total <= MAX_BYTES {
            return Ok(());
        }
        cache
            .connection
            .execute(
                "DELETE FROM entries WHERE rowid IN
                 (SELECT rowid FROM entries ORDER BY fetched_at ASC LIMIT 200)",
                [],
            )
            .map_err(|e| e.to_string())?;
    }
}

fn prefix_upper_bound(prefix: &str) -> Option<String> {
    let mut chars: Vec<char> = prefix.chars().collect();
    while let Some(last) = chars.pop() {
        if let Some(next) = char::from_u32(last as u32 + 1) {
            chars.push(next);
            return Some(chars.into_iter().collect());
        }
    }
    None
}

#[tauri::command]
pub async fn api_cache_get(
    runtime: State<'_, MistyRuntime>,
    account: String,
    key: String,
) -> Result<Option<APICacheHit>, String> {
    let dir = runtime.environment.cache_dir().join("api");
    tauri::async_runtime::spawn_blocking(move || {
        with_cache(dir, |cache| get(cache, &account, &key))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn api_cache_put(
    runtime: State<'_, MistyRuntime>,
    account: String,
    key: String,
    body: String,
) -> Result<(), String> {
    let dir = runtime.environment.cache_dir().join("api");
    tauri::async_runtime::spawn_blocking(move || {
        with_cache(dir, |cache| put(cache, &account, &key, &body))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn api_cache_delete_prefix(
    runtime: State<'_, MistyRuntime>,
    account: String,
    prefix: String,
) -> Result<(), String> {
    let dir = runtime.environment.cache_dir().join("api");
    tauri::async_runtime::spawn_blocking(move || {
        with_cache(dir, |cache| {
            let removed_bytes: i64 = if let Some(upper) = prefix_upper_bound(&prefix) {
                let sum: i64 = cache
                    .connection
                    .query_row(
                        "SELECT COALESCE(SUM(size),0) FROM entries WHERE account=?1 AND key>=?2 AND key<?3",
                        params![account, prefix, upper],
                        |row| row.get(0),
                    )
                    .unwrap_or(0);
                cache
                    .connection
                    .execute(
                        "DELETE FROM entries WHERE account=?1 AND key>=?2 AND key<?3",
                        params![account, prefix, upper],
                    )
                    .map_err(|e| e.to_string())?;
                sum
            } else {
                let sum: i64 = cache
                    .connection
                    .query_row(
                        "SELECT COALESCE(SUM(size),0) FROM entries WHERE account=?1 AND key>=?2",
                        params![account, prefix],
                        |row| row.get(0),
                    )
                    .unwrap_or(0);
                cache
                    .connection
                    .execute(
                        "DELETE FROM entries WHERE account=?1 AND key>=?2",
                        params![account, prefix],
                    )
                    .map_err(|e| e.to_string())?;
                sum
            };
            cache.total_bytes = (cache.total_bytes - removed_bytes).max(0);
            Ok(())
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn api_cache_clear(
    runtime: State<'_, MistyRuntime>,
    account: String,
) -> Result<(), String> {
    let dir = runtime.environment.cache_dir().join("api");
    tauri::async_runtime::spawn_blocking(move || {
        with_cache(dir, |cache| {
            let removed_bytes: i64 = cache
                .connection
                .query_row(
                    "SELECT COALESCE(SUM(size),0) FROM entries WHERE account=?1",
                    params![account],
                    |row| row.get(0),
                )
                .unwrap_or(0);
            cache
                .connection
                .execute("DELETE FROM entries WHERE account=?1", params![account])
                .map_err(|e| e.to_string())?;
            cache.total_bytes = (cache.total_bytes - removed_bytes).max(0);
            Ok(())
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_cache() -> Cache {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch(
                "CREATE TABLE entries(account TEXT NOT NULL, key TEXT NOT NULL, body TEXT NOT NULL,
                 fetched_at INTEGER NOT NULL, size INTEGER NOT NULL, PRIMARY KEY(account, key));",
            )
            .unwrap();
        Cache {
            connection,
            total_bytes: 0,
        }
    }

    #[test]
    fn entries_round_trip_and_stay_with_their_account() {
        let mut cache = test_cache();
        put(&mut cache, "a", "/spaces", "{\"spaces\":[]}").unwrap();
        assert_eq!(
            get(&cache, "a", "/spaces").unwrap().unwrap().body,
            "{\"spaces\":[]}"
        );
        assert!(get(&cache, "b", "/spaces").unwrap().is_none());
    }
}
