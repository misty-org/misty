//! The person's own side of the versions kept of a file (`misty_core::files::versions`): how much is kept, and
//! the commands of Misty's windows.
use std::path::Path;

use misty_core::files::{
    disk::WalkFor,
    versions::{copy_of, keep_for, restore, restore_for, set_limit},
    Access,
};
use rusqlite::{params, OptionalExtension};
use serde_json::Value;

use super::{files_gate, listing::io_text, unfinished::Unfinished};

pub use misty_core::files::versions::{bytes_of, keep, list, Version};

const LIMIT_SCOPE: &str = "files:versions-limit";

/// Hands on how much the person chose to keep, when they did.
pub fn load_limit(store: &misty_core::storage::store::Store) {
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
    if let Some(chosen) = read.and_then(|text| serde_json::from_str::<Value>(&text).ok()) {
        set_limit(chosen.as_u64().unwrap_or(u64::MAX));
    }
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
        set_limit(bytes.unwrap_or(u64::MAX));
        Ok(())
    })
    .await
}

/// As `keep`, for a change made in the person's Files windows, which reach more than the rest of
/// Misty does.
pub(crate) fn keep_for_files(path: &Path, who: &str) -> Option<i64> {
    keep_for(path, who, WalkFor::Files)
}

/// Brings a version back for the person's own windows. What a crash leaves half made is cleared at
/// the next start.
pub(crate) fn restore_for_files(path: &Path, id: i64, who: &str) -> Result<(), String> {
    let (folder, _) = files_gate::parent(path, Access::Write).map_err(|error| io_text(&error))?;
    let made = Unfinished::new(folder.path());
    restore_for(path, id, who, WalkFor::Files, made.name()).map_err(|error| io_text(&error))
}

#[tauri::command]
pub async fn files_versions(webview: tauri::Webview, path: String) -> Result<Vec<Version>, String> {
    crate::project::person_window(&webview)?;
    let path = super::asked_path(&path)?;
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
    let path = super::asked_path(&path)?;
    super::blocking(move || {
        // The person's windows open everything but Misty's own folders, where an agent's chat keeps
        // its files.
        if files_gate::parent(&path, Access::Write).is_ok() {
            restore_for_files(&path, id, "person")
        } else {
            restore(&path, id, "person").map_err(|error| error.to_string())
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
    let path = super::asked_path(&path)?;
    super::blocking(move || copy_of(&path, id).map(|copy| copy.display().to_string())).await
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::{Mutex, MutexGuard, PoisonError};

    use super::*;

    /// The most a version may take is one setting for them all, so tests that change it go one at a time.
    pub(crate) fn serial() -> MutexGuard<'static, ()> {
        static SERIAL: Mutex<()> = Mutex::new(());
        SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[test]
    fn a_window_brings_a_version_back_and_leaves_nothing_half_made() {
        let dir = tempfile::Builder::new()
            .prefix("misty-versions-")
            .tempdir()
            .unwrap();
        let path = dir.path().join("plan.md");
        std::fs::write(&path, "first").unwrap();
        let kept = keep(&path, "agent").expect("a version");
        std::fs::write(&path, "second").unwrap();
        restore_for_files(&path, kept, "person").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first");
        assert_eq!(list(&path).len(), 2);
        std::fs::remove_file(&path).unwrap();
        restore_for_files(&path, kept, "person").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "first");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
