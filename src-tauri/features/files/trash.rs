// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
//! Move to Trash and Put Back. Items go to the system's own Trash, the one Finder and Explorer
//! show, and Misty keeps a ledger of where each one came from (`files_trash_ledger` in
//! `misty.db`, and in memory), since the Trash itself can't be listed on macOS without Full Disk
//! Access. The ledger drives undoing an agent's change. Put Back never replaces what is there now:
//! the item comes back under the next free name. Never the disk, the home folder or Misty's own
//! data.
//!
//! On macOS an item goes through NSFileManager's `trashItemAtURL`, which says where it landed;
//! elsewhere through the `trash` crate, which finds it again in the system's list.
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        LazyLock, Mutex, OnceLock,
    },
};

use file_access::disk::fs_disk;
use file_access::Access;
use serde::Serialize;
use tauri::AppHandle;

use super::entry::{entry_for, FileKind};
use super::listing::io_text;
use super::transfer::{Failure, TransferResult};
use super::{display_name, gated};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashedItem {
    pub id: String,
    pub name: String,
    pub original_path: String,
    pub trashed_path: String,
    pub trashed_at: i64,
    pub kind: FileKind,
    pub size: u64,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static LEDGER: LazyLock<Mutex<Vec<TrashedItem>>> = LazyLock::new(Mutex::default);

fn ledger() -> std::sync::MutexGuard<'static, Vec<TrashedItem>> {
    LEDGER
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn kind_text(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Folder => "folder",
        FileKind::File => "file",
        FileKind::Link => "link",
        FileKind::Package => "package",
    }
}

fn kind_from(text: &str) -> FileKind {
    match text {
        "folder" => FileKind::Folder,
        "link" => FileKind::Link,
        "package" => FileKind::Package,
        _ => FileKind::File,
    }
}

static LOADED: AtomicBool = AtomicBool::new(false);

fn db_text(error: rusqlite::Error) -> String {
    format!("Misty's data couldn't be read: {error}")
}

fn load(app: &AppHandle) -> Result<Vec<TrashedItem>, String> {
    super::db::with(app, |connection| {
        let mut statement = connection
            .prepare(
                "SELECT id, original_path, trashed_path, trashed_at, kind, size FROM files_trash_ledger",
            )
            .map_err(db_text)?;
        let rows = statement
            .query_map([], |row| {
                let original: String = row.get(1)?;
                Ok(TrashedItem {
                    id: row.get(0)?,
                    name: display_name(Path::new(&original)),
                    original_path: original,
                    trashed_path: row.get(2)?,
                    trashed_at: row.get(3)?,
                    kind: kind_from(&row.get::<_, String>(4)?),
                    size: u64::try_from(row.get::<_, i64>(5)?).unwrap_or(0),
                })
            })
            .map_err(db_text)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(db_text)
    })
}

pub(crate) fn attach(app: &AppHandle) {
    let _ = APP.set(app.clone());
    if LOADED.load(Ordering::SeqCst) {
        return;
    }
    let Ok(rows) = load(app) else { return };
    LOADED.store(true, Ordering::SeqCst);
    let mut ledger = ledger();
    for row in rows {
        if !ledger.iter().any(|item| item.id == row.id) {
            ledger.push(row);
        }
    }
}

fn save(items: &[TrashedItem]) {
    let Some(app) = APP.get() else { return };
    if items.is_empty() {
        return;
    }
    let saved = super::db::with(app, |connection| {
        let transaction = connection.transaction().map_err(db_text)?;
        {
            let mut statement = transaction
                .prepare(
                    "INSERT OR REPLACE INTO files_trash_ledger \
                     (id, original_path, trashed_path, trashed_at, kind, size) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                )
                .map_err(db_text)?;
            for item in items {
                statement
                    .execute(rusqlite::params![
                        item.id,
                        item.original_path,
                        item.trashed_path,
                        item.trashed_at,
                        kind_text(item.kind),
                        i64::try_from(item.size).unwrap_or(i64::MAX),
                    ])
                    .map_err(db_text)?;
            }
        }
        transaction.commit().map_err(db_text)
    });
    if let Err(error) = saved {
        eprintln!("Files couldn't note what went to the Trash: {error}");
    }
}

fn forget(ids: &[String]) {
    if ids.is_empty() {
        return;
    }
    ledger().retain(|item| !ids.contains(&item.id));
    let Some(app) = APP.get() else { return };
    let _ = super::db::with(app, |connection| {
        let transaction = connection.transaction().map_err(db_text)?;
        {
            let mut statement = transaction
                .prepare("DELETE FROM files_trash_ledger WHERE id = ?1")
                .map_err(db_text)?;
            for id in ids {
                statement.execute([id]).map_err(db_text)?;
            }
        }
        transaction.commit().map_err(db_text)
    });
}

fn protected(path: &Path) -> Option<&'static str> {
    if path.parent().is_none() {
        return Some("A whole drive can't be removed here.");
    }
    if dirs::home_dir().is_some_and(|home| home.starts_with(path)) {
        return Some("Your home folder can't be removed here.");
    }
    let misty = file_access::paths::misty_root_dir()
        .is_some_and(|misty| misty.starts_with(path) || path.starts_with(&misty));
    if misty {
        return Some("That folder holds Misty's own data.");
    }
    None
}

#[cfg(any(target_os = "macos", test))]
mod system {
    use std::path::{Path, PathBuf};

    #[cfg(test)]
    pub(super) fn test_trash() -> PathBuf {
        std::env::temp_dir().join(format!("misty-test-trash-{}", std::process::id()))
    }

    #[cfg(test)]
    pub(super) fn trash(path: &Path) -> Result<String, String> {
        use file_access::{disk::place, Access};
        let text = |error: std::io::Error| super::io_text(&error);
        let folder = test_trash();
        file_access::fs::create_dir_all(&folder).map_err(text)?;
        let held = file_access::disk::CheckedDir::open(&folder, Access::Write).map_err(text)?;
        let (from, name) = super::gated::parent(path, Access::Write).map_err(text)?;
        let landed = place::rename_keep_both(&from, &name, &held, &name).map_err(text)?;
        Ok(folder.join(landed).display().to_string())
    }

    #[cfg(not(test))]
    pub(super) fn trash(path: &Path) -> Result<String, String> {
        use objc2::rc::autoreleasepool;
        use objc2_foundation::{NSFileManager, NSString, NSURL};
        autoreleasepool(|_| {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
            let mut landed = None;
            NSFileManager::defaultManager()
                .trashItemAtURL_resultingItemURL_error(&url, Some(&mut landed))
                .map_err(|error| error.localizedDescription().to_string())?;
            Ok(landed
                .and_then(|url| url.path())
                .map(|path| path.to_string())
                .unwrap_or_default())
        })
    }

    pub(super) fn put_back(trashed: &str, original: &Path) -> Result<PathBuf, String> {
        use file_access::disk::place;
        use file_access::Access;
        let text = |error: std::io::Error| super::io_text(&error);
        let (held, name) = super::gated::parent(Path::new(trashed), Access::Write).map_err(text)?;
        let (folder, wanted) = super::gated::parent(original, Access::Write).map_err(text)?;
        let landed = place::rename_keep_both(&held, &name, &folder, &wanted).map_err(text)?;
        Ok(original.with_file_name(landed))
    }
}

#[cfg(all(not(target_os = "macos"), not(test)))]
mod system {
    use std::path::Path;

    fn find(id: &str) -> Option<trash::TrashItem> {
        trash::os_limited::list()
            .ok()?
            .into_iter()
            .find(|item| item.id.to_string_lossy() == id)
    }

    pub(super) fn trash(path: &Path) -> Result<String, String> {
        crate::project::files::move_to_trash(path).map_err(|error| error.to_string())?;
        Ok(trash::os_limited::list()
            .ok()
            .and_then(|items| {
                items
                    .into_iter()
                    .filter(|item| item.original_path() == path)
                    .max_by_key(|item| item.time_deleted)
            })
            .map(|item| item.id.to_string_lossy().into_owned())
            .unwrap_or_default())
    }

    pub(super) fn put_back(trashed: &str, original: &Path) -> Result<std::path::PathBuf, String> {
        let item = find(trashed).ok_or("It isn't in the Trash anymore.")?;
        trash::os_limited::restore_all([item]).map_err(|error| error.to_string())?;
        Ok(original.to_path_buf())
    }
}

pub fn trash_paths(paths: &[PathBuf]) -> (Vec<TrashedItem>, Vec<Failure>) {
    let mut trashed = Vec::new();
    let mut failures = Vec::new();
    for path in paths {
        if let Some(why) = protected(path) {
            failures.push(Failure::new(path, why));
            continue;
        }
        let checked =
            gated::parent(path, Access::Write).and_then(|(folder, name)| folder.metadata(&name));
        if let Err(error) = checked {
            failures.push(Failure::new(path, io_text(&error)));
            continue;
        }
        let entry = match entry_for(path) {
            Ok(entry) => entry,
            Err(error) => {
                failures.push(Failure::new(path, io_text(&error)));
                continue;
            }
        };
        match system::trash(path) {
            Ok(landed) => {
                trashed.push(TrashedItem {
                    id: uuid::Uuid::new_v4().to_string(),
                    name: entry.name,
                    original_path: path.display().to_string(),
                    trashed_path: landed,
                    trashed_at: super::db::now_ms(),
                    kind: entry.kind,
                    size: entry.size,
                });
            }
            Err(error) => failures.push(Failure::new(path, error)),
        }
    }
    save(&trashed);
    ledger().extend(trashed.iter().cloned());
    (trashed, failures)
}

pub fn put_back_ids(ids: &[String]) -> (TransferResult, Vec<String>) {
    let mut result = TransferResult::default();
    let mut done = Vec::new();
    let mut left = Vec::new();
    for id in ids {
        let Some(item) = ledger().iter().find(|item| &item.id == id).cloned() else {
            result.failed.push(Failure {
                path: id.clone(),
                error: "Misty doesn't know where that item came from.".into(),
            });
            continue;
        };
        let original = PathBuf::from(&item.original_path);
        if let Some(parent) = original.parent() {
            if let Err(error) = fs_disk::create_dir_all(parent) {
                result.failed.push(Failure::new(&original, io_text(&error)));
                left.push(item.id);
                continue;
            }
        }
        match system::put_back(&item.trashed_path, &original) {
            Ok(landed) => {
                result.created.push(landed.display().to_string());
                done.push(item.id);
            }
            Err(error) => {
                result.failed.push(Failure::new(&original, error));
                left.push(item.id);
            }
        }
    }
    forget(&done);
    (result, left)
}

#[cfg(test)]
#[path = "trash_tests.rs"]
mod trash_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn put_back_keeps_both_when_the_name_is_taken() {
        let root = tempfile::tempdir().expect("temp folder");
        let held = root.path().join("held");
        let back = root.path().join("back");
        file_access::fs::create_dir_all(&held).expect("folder");
        file_access::fs::create_dir_all(&back).expect("folder");
        file_access::fs::write(held.join("notes.txt"), b"old").expect("write");
        file_access::fs::write(back.join("notes.txt"), b"new").expect("write");
        let landed = system::put_back(
            &held.join("notes.txt").display().to_string(),
            &back.join("notes.txt"),
        )
        .expect("put back");
        assert_eq!(landed, back.join("notes 2.txt"));
        assert_eq!(
            file_access::fs::read(back.join("notes.txt")).expect("read"),
            b"new"
        );
        assert_eq!(file_access::fs::read(&landed).expect("read"), b"old");
    }
}
