use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::Webview;

use crate::project::person_window;

const COREDATA_EPOCH_OFFSET: i64 = 978_307_200;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IMessageEntry {
    pub id: i64,
    pub handle: String,
    pub text: String,
    pub is_from_me: bool,
    pub timestamp_unix: i64,
}

pub fn coredata_to_unix_seconds(raw: i64) -> i64 {
    if raw > 1_000_000_000_000 {
        raw / 1_000_000_000 + COREDATA_EPOCH_OFFSET
    } else if raw > 0 {
        raw + COREDATA_EPOCH_OFFSET
    } else {
        0
    }
}

pub fn validate_draft(recipient: &str, body: &str, confirmed: bool) -> Result<(), String> {
    if !confirmed {
        return Err("iMessage send requires explicit user confirmation.".into());
    }
    let clean_recipient = recipient.trim();
    if clean_recipient.is_empty()
        || clean_recipient.len() > 128
        || clean_recipient
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, '\n' | '\r' | '\0'))
    {
        return Err("Invalid iMessage recipient.".into());
    }
    let clean_body = body.trim();
    if clean_body.is_empty() || clean_body.len() > 4000 || clean_body.contains('\0') {
        return Err("Invalid iMessage body (1..=4000 bytes).".into());
    }
    Ok(())
}

pub fn read_recent_from_db(path: &Path, limit: usize) -> Result<Vec<IMessageEntry>, String> {
    if !path.exists() {
        return Err("imessage_db_not_found: Messages database not found.".into());
    }
    let clamped = limit.clamp(1, 100) as i64;
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| {
        "full_disk_access_required: Grant Full Disk Access to Misty in System Settings > Privacy & Security.".to_owned()
    })?;

    let mut stmt = conn
        .prepare(
            "SELECT m.ROWID, COALESCE(h.id, ''), COALESCE(m.text, ''), m.is_from_me, COALESCE(m.date, 0) \
             FROM message m \
             LEFT JOIN handle h ON m.handle_id = h.ROWID \
             WHERE m.text IS NOT NULL AND m.text != '' \
             ORDER BY m.date DESC LIMIT ?1",
        )
        .map_err(|e| format!("Could not query Messages database: {e}"))?;

    let rows = stmt
        .query_map([clamped], |row| {
            Ok(IMessageEntry {
                id: row.get(0)?,
                handle: row.get(1)?,
                text: row.get(2)?,
                is_from_me: row.get::<_, i64>(3)? != 0,
                timestamp_unix: coredata_to_unix_seconds(row.get(4)?),
            })
        })
        .map_err(|e| format!("Could not read Messages rows: {e}"))?;

    let mut out = Vec::new();
    for item in rows {
        if let Ok(entry) = item {
            out.push(entry);
        }
    }
    Ok(out)
}

#[cfg(target_os = "macos")]
fn default_chat_db_path() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Messages/chat.db"))
}

#[tauri::command]
pub fn ext_imessage_status(webview: Webview) -> Result<Value, String> {
    person_window(&webview)?;
    #[cfg(target_os = "macos")]
    {
        let Some(path) = default_chat_db_path() else {
            return Ok(json!({
                "supported": true,
                "dbExists": false,
                "fullDiskAccess": false,
                "message": "HOME directory is unavailable.",
            }));
        };
        let db_exists = path.exists();
        if !db_exists {
            return Ok(json!({
                "supported": true,
                "dbExists": false,
                "fullDiskAccess": false,
                "message": "Messages database not found at ~/Library/Messages/chat.db.",
            }));
        }
        let readable = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .is_ok();
        Ok(json!({
            "supported": true,
            "dbExists": true,
            "fullDiskAccess": readable,
            "message": if readable {
                "Read-only access to Messages database is ready."
            } else {
                "Grant Full Disk Access to Misty in System Settings > Privacy & Security."
            },
        }))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(json!({
            "supported": false,
            "dbExists": false,
            "fullDiskAccess": false,
            "message": "iMessage bridge is only available on macOS.",
        }))
    }
}

#[tauri::command]
pub fn ext_imessage_recent(webview: Webview, limit: Option<usize>) -> Result<Value, String> {
    person_window(&webview)?;
    #[cfg(target_os = "macos")]
    {
        let path = default_chat_db_path()
            .ok_or_else(|| "imessage_db_not_found: HOME directory is unavailable.".to_owned())?;
        let messages = read_recent_from_db(&path, limit.unwrap_or(20))?;
        Ok(json!({ "messages": messages }))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = limit;
        Err("iMessage bridge is only available on macOS.".into())
    }
}

#[tauri::command]
pub async fn ext_imessage_send_draft(
    webview: Webview,
    recipient: String,
    body: String,
    confirmed: bool,
) -> Result<Value, String> {
    person_window(&webview)?;
    validate_draft(&recipient, &body, confirmed)?;
    #[cfg(target_os = "macos")]
    {
        let target = recipient.trim().to_owned();
        let text = body.trim().to_owned();
        let output = tokio::process::Command::new("/usr/bin/osascript")
            .args([
                "-e",
                "on run argv",
                "-e",
                "tell application \"Messages\"",
                "-e",
                "set targetService to 1st account whose service type = iMessage",
                "-e",
                "set targetBuddy to participant (item 1 of argv) of targetService",
                "-e",
                "send (item 2 of argv) to targetBuddy",
                "-e",
                "end tell",
                "-e",
                "end run",
                "--",
            ])
            .arg(&target)
            .arg(&text)
            .output()
            .await
            .map_err(|e| format!("Could not run osascript: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("Messages AppleScript failed: {}", stderr.trim()));
        }
        Ok(json!({ "sent": true }))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("iMessage bridge is only available on macOS.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_drafts_converts_timestamps_and_reads_chat_db_readonly() {
        assert!(validate_draft("+15551234567", "hello", false).is_err());
        assert!(validate_draft("+1555\n123", "hello", true).is_err());
        assert!(validate_draft("", "hello", true).is_err());
        assert!(validate_draft("+15551234567", "", true).is_err());
        assert!(validate_draft("+15551234567", "hello", true).is_ok());

        assert_eq!(
            coredata_to_unix_seconds(700_000_000_000_000_000),
            700_000_000 + COREDATA_EPOCH_OFFSET
        );

        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.db");
        assert!(read_recent_from_db(&missing, 10)
            .unwrap_err()
            .contains("imessage_db_not_found"));

        let db_path = dir.path().join("chat.db");
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE handle (ROWID INTEGER PRIMARY KEY, id TEXT);
             CREATE TABLE message (ROWID INTEGER PRIMARY KEY, handle_id INTEGER, text TEXT, is_from_me INTEGER, date INTEGER);
             INSERT INTO handle (ROWID, id) VALUES (1, '+15559990000');
             INSERT INTO message (ROWID, handle_id, text, is_from_me, date) VALUES (10, 1, 'See you at standup', 0, 700000000000000000);",
        )
        .unwrap();
        drop(conn);

        let rows = read_recent_from_db(&db_path, 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].handle, "+15559990000");
        assert_eq!(rows[0].text, "See you at standup");
        assert!(!rows[0].is_from_me);
    }
}
