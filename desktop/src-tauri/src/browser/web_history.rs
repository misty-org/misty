use rusqlite::{params, Connection, ToSql};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use misty_core::storage::store::Store;

static HISTORY: OnceLock<Mutex<Connection>> = OnceLock::new();
const KEPT_PAGES: i64 = 20_000;
const MAX_ADDRESS: usize = 2_000;
const UNAVAILABLE: &str = "Browsing history is unavailable.";

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis() as i64)
        .unwrap_or_default()
}

pub(crate) fn history() -> Result<MutexGuard<'static, Connection>, String> {
    if HISTORY.get().is_none() {
        let home = misty_core::files::paths::misty_home_dir().ok_or(UNAVAILABLE)?;
        let connection = Store::in_home(&home)
            .connect()
            .map_err(|error| error.to_string())?;
        let _ = HISTORY.set(Mutex::new(connection));
    }
    HISTORY
        .get()
        .ok_or(UNAVAILABLE)?
        .lock()
        .map_err(|_| UNAVAILABLE.to_owned())
}

/// Sign-in handoffs and links that carry a secret are never written down.
fn keeps(address: &str) -> bool {
    let Ok(url) = url::Url::parse(address) else {
        return false;
    };
    let secret = |key: &str| {
        let key = key.to_ascii_lowercase();
        matches!(key.as_str(), "code" | "state")
            || [
                "token",
                "password",
                "secret",
                "api_key",
                "api-key",
                "apikey",
                "signature",
            ]
            .iter()
            .any(|word| key.contains(word))
    };
    address.len() <= MAX_ADDRESS
        && matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
        && !url.query_pairs().any(|(key, _)| secret(&key))
        && !url::form_urlencoded::parse(url.fragment().unwrap_or_default().as_bytes())
            .any(|(key, _)| secret(&key))
}

fn store_of(store: &str) -> Result<&str, String> {
    let valid = store.len() == 64 && store.bytes().all(|byte| byte.is_ascii_hexdigit());
    valid.then_some(store).ok_or_else(|| UNAVAILABLE.to_owned())
}

fn pattern(query: &str) -> String {
    let query: String = query.trim().chars().take(200).collect();
    let escaped = query
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WebVisit {
    url: String,
    title: String,
    last_visit: i64,
}

fn visits(
    connection: &Connection,
    sql: &str,
    values: &[&dyn ToSql],
) -> Result<Vec<WebVisit>, String> {
    let mut statement = connection.prepare(sql).map_err(|error| error.to_string())?;
    let rows = statement
        .query_map(values, |row| {
            Ok(WebVisit {
                url: row.get(0)?,
                title: row.get(1)?,
                last_visit: row.get(2)?,
            })
        })
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
        .collect();
    Ok(rows)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebVisitRequest {
    store: String,
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    typed: bool,
}

fn record(connection: &Connection, request: &WebVisitRequest, at: i64) -> Result<(), String> {
    let store = store_of(&request.store)?;
    if !keeps(&request.url) {
        return Ok(());
    }
    let title: String = request.title.trim().chars().take(300).collect();
    connection
        .execute(
            "INSERT INTO web_history (store, url, title, visits, typed, last_visit)
             VALUES (?1, ?2, ?3, 1, ?4, ?5)
             ON CONFLICT(store, url) DO UPDATE SET
                 visits = visits + 1,
                 typed = typed + excluded.typed,
                 title = CASE WHEN excluded.title = '' THEN title ELSE excluded.title END,
                 last_visit = excluded.last_visit",
            params![store, request.url, title, i64::from(request.typed), at],
        )
        .map_err(|error| error.to_string())?;
    connection
        .execute(
            "DELETE FROM web_history WHERE store = ?1 AND url IN
             (SELECT url FROM web_history WHERE store = ?1
              ORDER BY last_visit DESC LIMIT -1 OFFSET ?2)",
            params![store, KEPT_PAGES],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn browser_history_record(request: WebVisitRequest) -> Result<(), String> {
    record(&*history()?, &request, now_ms())
}

#[tauri::command]
pub fn browser_history_title(request: WebVisitRequest) -> Result<(), String> {
    let store = store_of(&request.store)?;
    let title: String = request.title.trim().chars().take(300).collect();
    if title.is_empty() {
        return Ok(());
    }
    history()?
        .execute(
            "UPDATE web_history SET title = ?3 WHERE store = ?1 AND url = ?2",
            params![store, request.url, title],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebHistoryRequest {
    store: String,
    #[serde(default)]
    query: String,
    #[serde(default)]
    before: Option<i64>,
    #[serde(default)]
    limit: Option<u32>,
}

#[tauri::command]
pub fn browser_history_suggest(request: WebHistoryRequest) -> Result<Vec<WebVisit>, String> {
    if request.query.trim().is_empty() {
        return Ok(Vec::new());
    }
    let limit = i64::from(request.limit.unwrap_or(8).clamp(1, 20));
    visits(
        &*history()?,
        "SELECT url, title, last_visit FROM web_history
         WHERE store = ?1 AND (url LIKE ?2 ESCAPE '\\' OR title LIKE ?2 ESCAPE '\\')
         ORDER BY (typed * 4 + visits) DESC, last_visit DESC LIMIT ?3",
        &[&store_of(&request.store)?, &pattern(&request.query), &limit],
    )
}

#[tauri::command]
pub fn browser_history_list(request: WebHistoryRequest) -> Result<Vec<WebVisit>, String> {
    let before = request.before.unwrap_or(i64::MAX);
    let limit = i64::from(request.limit.unwrap_or(100).clamp(1, 200));
    visits(
        &*history()?,
        "SELECT url, title, last_visit FROM web_history
         WHERE store = ?1 AND last_visit < ?2
           AND (url LIKE ?3 ESCAPE '\\' OR title LIKE ?3 ESCAPE '\\')
         ORDER BY last_visit DESC LIMIT ?4",
        &[
            &store_of(&request.store)?,
            &before,
            &pattern(&request.query),
            &limit,
        ],
    )
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebHistoryForgetRequest {
    store: String,
    /// Leaving it out clears everything.
    #[serde(default)]
    url: Option<String>,
}

#[tauri::command]
pub fn browser_history_forget(request: WebHistoryForgetRequest) -> Result<(), String> {
    history()?
        .execute(
            "DELETE FROM web_history WHERE store = ?1 AND (?2 IS NULL OR url = ?2)",
            params![store_of(&request.store)?, request.url],
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub(crate) fn clear(store: &str) -> Result<(), String> {
    browser_history_forget(WebHistoryForgetRequest {
        store: store.to_owned(),
        url: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_that_carry_a_secret_are_not_kept() {
        assert!(keeps("https://example.com/docs?page=2"));
        for address in [
            "https://example.com/callback?code=1",
            "https://example.com/#access_token=1",
            "https://me:pass@example.com/",
            "file:///etc/hosts",
        ] {
            assert!(!keeps(address), "{address}");
        }
    }

    #[test]
    fn each_profile_keeps_its_own_pages() {
        let folder = tempfile::tempdir().unwrap();
        let connection = Store::at(folder.path().join("misty.db")).connect().unwrap();
        let visit = |store: &str, title: &str| WebVisitRequest {
            store: store.repeat(64),
            url: "https://example.com/".into(),
            title: title.into(),
            typed: false,
        };
        record(&connection, &visit("a", "First"), 1).unwrap();
        record(&connection, &visit("a", ""), 2).unwrap();
        record(&connection, &visit("b", "Other"), 3).unwrap();
        let rows = visits(
            &connection,
            "SELECT url, title, last_visit FROM web_history WHERE store = ?1",
            &[&"a".repeat(64)],
        )
        .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].title.as_str(), rows[0].last_visit), ("First", 2));
    }
}
