// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
//! Move to Trash and Put Back. Items go to the system's own Trash, the one Finder and Explorer
//! show, and Misty keeps a ledger of where each one came from (`files_trash_ledger` in
//! `misty.db`, and in memory), since the Trash itself can't be listed on macOS without Full Disk
//! Access. The ledger drives Files' Trash view, Put Back and Undo, and undoing an agent's change.
//! Put Back never replaces what is there now: the item comes back under the next free name. An item
//! in the Trash is known by its identity as well as its place, so a different item that has taken
//! its name there is never put back or deleted for it. Deleting for good is two separate calls,
//! only from the person's window after it asks. Never a drive, the home folder or Misty's own data.
//!
//! Agents' changes go through the person's narrower gate, and the Files windows through theirs:
//! `who` says which.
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

#[cfg(any(target_os = "macos", test))]
use misty_core::files::disk::place;
use misty_core::files::disk::{
    fs_disk, fs_files,
    settle::identity,
    walk::{self, WalkFor},
};
use misty_core::files::Access;
use serde::Serialize;
use tauri::AppHandle;

use super::entry::{entry_for, files_entry_for, FileKind};
use super::listing::io_text;
use super::transfer::{Failure, TransferResult};
use super::undo::{self, Change};
use super::{display_name, failed, files_gate, gated};

#[derive(Clone, Debug, Serialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct TrashedItem {
    pub id: String,
    pub name: String,
    pub original_path: String,
    pub trashed_path: String,
    #[ts(type = "number")]
    pub trashed_at: i64,
    pub kind: FileKind,
    #[ts(type = "number")]
    pub size: u64,
    /// None for an item from before Misty noted it, or where the system has no such thing.
    #[serde(skip)]
    pub identity: Option<String>,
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
                "SELECT id, original_path, trashed_path, trashed_at, kind, size, identity FROM files_trash_ledger",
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
                    identity: row.get(6)?,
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
                     (id, original_path, trashed_path, trashed_at, kind, size, identity) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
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
                        item.identity,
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

const DRIVE: &str = "A whole drive can't be removed here.";
const HOME: &str = "Your home folder can't be removed here.";
const MISTY: &str = "That folder holds Misty's own data.";

/// What is never removed, whoever asks and however the path is spelled.
pub(super) fn protected(path: &Path) -> Option<&'static str> {
    if path.parent().is_none() {
        return Some(DRIVE);
    }
    let home = dirs::home_dir();
    let misty = misty_core::files::paths::misty_root_dir();
    if home.as_ref().is_some_and(|home| home.starts_with(path)) {
        return Some(HOME);
    }
    if misty
        .as_ref()
        .is_some_and(|misty| misty.starts_with(path) || path.starts_with(misty))
        && !misty_core::files::disk::in_agents_own(path)
    {
        return Some(MISTY);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let place = |path: &Path| {
            fs_files::symlink_metadata(path)
                .ok()
                .map(|meta| (meta.dev(), meta.ino()))
        };
        let here = place(path)?;
        let above = path
            .parent()
            .and_then(|up| fs_files::metadata(up).ok())
            .map(|meta| meta.dev());
        if above.is_some_and(|above| above != here.0) {
            return Some(DRIVE);
        }
        let holds = |folder: &Option<PathBuf>| {
            folder
                .iter()
                .flat_map(|folder| folder.ancestors())
                .any(|folder| place(folder) == Some(here))
        };
        if holds(&home) {
            return Some(HOME);
        }
        if holds(&misty) {
            return Some(MISTY);
        }
    }
    None
}

#[cfg(any(target_os = "macos", test))]
mod system {
    use std::path::{Path, PathBuf};

    use super::WalkFor;

    #[cfg(test)]
    pub(super) fn test_trash() -> PathBuf {
        std::env::temp_dir().join(format!("misty-test-trash-{}", std::process::id()))
    }

    #[cfg(test)]
    pub(super) fn trash(path: &Path) -> Result<String, String> {
        use misty_core::files::{disk::place, Access};
        let text = |error: std::io::Error| super::io_text(&error);
        let folder = test_trash();
        misty_core::files::fs::create_dir_all(&folder).map_err(text)?;
        let held = super::files_gate::dir(&folder, Access::Write).map_err(text)?;
        let (from, name) = super::files_gate::parent(path, Access::Write).map_err(text)?;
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

    pub(super) fn still_there(trashed: &str) -> Option<bool> {
        if trashed.is_empty() {
            return Some(false);
        }
        match misty_core::files::disk::fs_files::symlink_metadata(trashed) {
            Ok(_) => Some(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound && !away(trashed) => {
                Some(false)
            }
            Err(_) => None,
        }
    }

    /// Whether the Trash that held an item isn't there now, as while its drive is unplugged.
    pub(super) fn away(trashed: &str) -> bool {
        use misty_core::files::disk::fs_files;
        let trash = Path::new(trashed).parent().unwrap_or(Path::new("/"));
        let missing = |path: &Path| matches!(fs_files::symlink_metadata(path), Err(error) if error.kind() == std::io::ErrorKind::NotFound);
        if !missing(trash) {
            return false;
        }
        let mut parts = trash.components().skip(1);
        let drive = match (parts.next(), parts.next()) {
            (Some(volumes), Some(name)) if volumes.as_os_str() == "Volumes" => {
                Path::new("/Volumes").join(name)
            }
            _ => return true,
        };
        // A drive that is here without that Trash has had it emptied.
        same_drive_as_folder(&drive) != Some(false)
    }

    fn same_drive_as_folder(path: &Path) -> Option<bool> {
        use std::os::unix::fs::MetadataExt;
        let dev =
            |path: &Path| misty_core::files::disk::fs_files::metadata(path).map(|meta| meta.dev());
        Some(dev(path).ok()? == dev(path.parent()?).ok()?)
    }

    /// Whether the item at that place is the one Misty put there. One that can't be looked at is
    /// left to the change itself to be refused.
    pub(super) fn is_the_same(trashed: &str, identity: Option<&str>, who: WalkFor) -> bool {
        let Some(was) = identity else { return true };
        match super::identity(Path::new(trashed), in_trash(who)) {
            Ok(Some(now)) => now == was,
            _ => true,
        }
    }

    /// The way to an item Misty itself put in the Trash. The person's narrower gate, which agents'
    /// changes keep to, opens no Trash otherwise.
    pub(super) fn in_trash(who: WalkFor) -> WalkFor {
        match who {
            WalkFor::Person => WalkFor::Trash,
            other => other,
        }
    }

    pub(super) fn put_back(
        trashed: &str,
        original: &Path,
        who: WalkFor,
    ) -> Result<PathBuf, String> {
        use misty_core::files::disk::place;
        use misty_core::files::Access;
        let text = |error: std::io::Error| super::io_text(&error);
        if away(trashed) {
            return Err(super::DRIVE_AWAY.into());
        }
        let (held, name) =
            super::gated::parent_for(Path::new(trashed), Access::Write, in_trash(who))
                .map_err(|error| super::still_in_trash(&error))?;
        let (folder, wanted) =
            super::gated::parent_for(original, Access::Write, who).map_err(text)?;
        let landed = place::rename_keep_both(&held, &name, &folder, &wanted)
            .map_err(|error| super::still_in_trash(&error))?;
        Ok(original.with_file_name(landed))
    }

    pub(super) fn delete(trashed: &str) -> Result<(), String> {
        if away(trashed) {
            return Err(super::DRIVE_AWAY.into());
        }
        super::walk::remove_tree_checked(Path::new(trashed), WalkFor::Files, &mut |_| true)
            .map_err(|error| super::io_text(&error))
    }
}

#[cfg(all(not(target_os = "macos"), not(test)))]
mod system {
    use std::path::Path;

    use super::WalkFor;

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

    pub(super) fn still_there(trashed: &str) -> Option<bool> {
        if trashed.is_empty() {
            return Some(false);
        }
        let items = trash::os_limited::list().ok()?;
        Some(
            items
                .iter()
                .any(|item| item.id.to_string_lossy() == trashed),
        )
    }

    pub(super) fn in_trash(who: WalkFor) -> WalkFor {
        who
    }

    /// Here the system's own id names the item, so nothing else can stand in for it.
    pub(super) fn is_the_same(_trashed: &str, _identity: Option<&str>, _who: WalkFor) -> bool {
        true
    }

    pub(super) fn put_back(
        trashed: &str,
        original: &Path,
        who: WalkFor,
    ) -> Result<std::path::PathBuf, String> {
        let item = find(trashed).ok_or("It isn't in the Trash anymore.")?;
        let from = item.original_path();
        trash::os_limited::restore_all([item]).map_err(|error| error.to_string())?;
        if from == original {
            return Ok(from);
        }
        // One that was replaced went to the Trash from the hidden folder it had stepped into.
        let text = |error: std::io::Error| super::io_text(&error);
        let (held, name) =
            super::gated::parent_for(&from, super::Access::Write, who).map_err(text)?;
        let (folder, wanted) =
            super::gated::parent_for(original, super::Access::Write, who).map_err(text)?;
        let landed =
            misty_core::files::disk::place::rename_keep_both(&held, &name, &folder, &wanted)
                .map_err(text)?;
        if let Some((up, aside)) = from
            .parent()
            .and_then(|aside| super::gated::split(aside).ok())
        {
            if let Ok(up) = super::gated::dir(up, super::Access::Write, who) {
                let _ = up.remove_dir(aside);
            }
        }
        Ok(original.with_file_name(landed))
    }

    pub(super) fn delete(trashed: &str) -> Result<(), String> {
        let item = find(trashed).ok_or("It isn't in the Trash anymore.")?;
        trash::os_limited::purge_all([item]).map_err(|error| error.to_string())
    }
}

/// For agents' changes, which keep to the person's narrower gate.
#[cfg(any(test, not(target_os = "macos")))]
pub fn trash_paths(paths: &[PathBuf]) -> (Vec<TrashedItem>, Vec<Failure>) {
    trash_for(paths, WalkFor::Person)
}

/// Puts one item in the Trash for an agent and notes where it came from.
pub fn trash_path(path: &Path) -> Result<TrashedItem, String> {
    let item = put_in_trash(path, path, WalkFor::Person).map_err(|error| failed(path, error))?;
    note(std::slice::from_ref(&item));
    Ok(item)
}

/// Moves what Files itself is done with to the Trash.
pub(crate) fn put_away(paths: &[PathBuf]) -> Result<(), String> {
    match trash_for(paths, WalkFor::Files).1.into_iter().next() {
        Some(failure) => Err(failure.error),
        None => Ok(()),
    }
}

pub(crate) fn trash_for(paths: &[PathBuf], who: WalkFor) -> (Vec<TrashedItem>, Vec<Failure>) {
    let mut trashed = Vec::new();
    let mut failures = Vec::new();
    let mut paths: Vec<&PathBuf> = paths.iter().collect();
    // What is in a folder that goes too goes before it, and `parents_first` brings it back after it.
    paths.sort_by_key(|path| std::cmp::Reverse(path.components().count()));
    for path in paths {
        match put_in_trash(path, path, who) {
            Ok(item) => trashed.push(item),
            Err(error) => failures.push(Failure::new(path, error)),
        }
    }
    note(&trashed);
    (trashed, failures)
}

/// Trashes an item that stepped aside for the one replacing it. Put Back takes it to where the
/// person had it, `was_at`.
pub(super) fn trash_from(path: &Path, was_at: &Path, who: WalkFor) -> Result<String, String> {
    let item = put_in_trash(path, was_at, who)?;
    note(std::slice::from_ref(&item));
    Ok(item.id)
}

fn note(trashed: &[TrashedItem]) {
    save(trashed);
    ledger().extend(trashed.iter().cloned());
}

fn put_in_trash(path: &Path, was_at: &Path, who: WalkFor) -> Result<TrashedItem, String> {
    if let Some(why) = protected(path).or_else(|| misty_core::files::disk::holds_closed(path)) {
        return Err(why.into());
    }
    let entry = gated::parent_for(path, Access::Write, who)
        .and_then(|(folder, name)| folder.metadata(&name))
        .and_then(|_| match who {
            WalkFor::Files => files_entry_for(path),
            _ => entry_for(path),
        })
        .map_err(|error| io_text(&error))?;
    let before = identity(path, who).ok().flatten();
    let landed = system::trash(path)?;
    // Some disks give an item a new identity when it moves, so the one it has in the Trash is what
    // counts, when it can be read there.
    let identity = identity(Path::new(&landed), system::in_trash(who))
        .ok()
        .flatten()
        .or(before);
    if who == WalkFor::Files {
        super::search::note_removed(was_at);
    }
    Ok(TrashedItem {
        id: uuid::Uuid::new_v4().to_string(),
        name: entry.name,
        original_path: was_at.display().to_string(),
        trashed_path: landed,
        trashed_at: super::db::now_ms(),
        kind: entry.kind,
        size: entry.size,
        identity,
    })
}

/// Whether the item Misty noted under this id is still in the Trash.
pub(crate) fn can_put_back(id: &str) -> bool {
    let Some(item) = ledger().iter().find(|item| item.id == id).cloned() else {
        return false;
    };
    system::still_there(&item.trashed_path) != Some(false)
        && system::is_the_same(
            &item.trashed_path,
            item.identity.as_deref(),
            WalkFor::Person,
        )
}

/// For agents' changes, which keep to the person's narrower gate.
pub fn put_back_ids(ids: &[String]) -> (TransferResult, Vec<String>) {
    put_back_for(ids, WalkFor::Person)
}

/// Puts one item back for an agent, and says where it landed.
pub fn put_back(id: &str) -> Result<PathBuf, String> {
    let (result, _) = put_back_for(std::slice::from_ref(&id.to_owned()), WalkFor::Person);
    match (
        result.created.into_iter().next(),
        result.failed.into_iter().next(),
    ) {
        (Some(landed), _) => Ok(PathBuf::from(landed)),
        (None, Some(failure)) => Err(failure.error),
        (None, None) => Err(NOT_THE_SAME.into()),
    }
}

/// The item an id names: one Misty noted, or on a Mac one that something else put in the Trash.
fn noted(id: &str) -> Option<TrashedItem> {
    let known = ledger().iter().find(|item| item.id == id).cloned();
    #[cfg(target_os = "macos")]
    let known = known.or_else(|| super::finder_trash::item(id));
    known
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, ts_rs::TS)]
#[serde(rename_all = "kebab-case")]
pub enum Doubt {
    Unknown,
    Gone,
    Taken,
}

/// Why an item can't simply go back: the Trash doesn't say where it was, that folder isn't there
/// any more, or something else has its name there now.
#[derive(Debug, Serialize, ts_rs::TS)]
pub struct PutBackDoubt {
    pub id: String,
    pub name: String,
    pub folder: String,
    pub why: Doubt,
}

/// What to ask the person before putting items back. One that isn't in the Trash any more is left
/// to `put_back_for` to say.
pub(crate) fn doubts(ids: &[String]) -> Vec<PutBackDoubt> {
    ids.iter()
        .filter_map(|id| noted(id))
        .filter_map(|item| {
            let original = Path::new(&item.original_path);
            let folder = original.parent().unwrap_or(Path::new(""));
            let why = if item.original_path.is_empty() {
                Doubt::Unknown
            } else if fs_files::exists(original) {
                Doubt::Taken
            } else if !fs_files::exists(folder) {
                Doubt::Gone
            } else {
                return None;
            };
            Some(PutBackDoubt {
                folder: folder.display().to_string(),
                id: item.id,
                name: item.name,
                why,
            })
        })
        .collect()
}

/// The order to put items back in: a folder before what was in it, or a new folder would take its
/// name. Of the rest, the last that went comes first.
pub(crate) fn parents_first(ids: &[String]) -> Vec<&String> {
    let mut ordered: Vec<(usize, &String)> = ids
        .iter()
        .rev()
        .map(|id| {
            let depth = noted(id).map(|item| Path::new(&item.original_path).components().count());
            (depth.unwrap_or(0), id)
        })
        .collect();
    ordered.sort_by_key(|(depth, _)| *depth);
    ordered.into_iter().map(|(_, id)| id).collect()
}

/// Puts items back where they came from, and says which ones still can be tried again.
pub(crate) fn put_back_for(ids: &[String], who: WalkFor) -> (TransferResult, Vec<String>) {
    let mut result = TransferResult::default();
    let mut done = Vec::new();
    let mut left = Vec::new();
    for id in parents_first(ids) {
        let Some(item) = noted(id).filter(|item| !item.original_path.is_empty()) else {
            result.failed.push(Failure {
                path: id.clone(),
                error: "Misty doesn't know where that item came from.".into(),
                code: None,
            });
            continue;
        };
        let original = PathBuf::from(&item.original_path);
        if !system::is_the_same(&item.trashed_path, item.identity.as_deref(), who) {
            result.failed.push(Failure::new(&original, NOT_THE_SAME));
            done.push(item.id);
            continue;
        }
        if let Some(parent) = original.parent() {
            let made = match who {
                WalkFor::Files => fs_files::create_dir_all(parent),
                _ => fs_disk::create_dir_all(parent),
            };
            if let Err(error) = made {
                result.failed.push(Failure::new(&original, io_text(&error)));
                left.push(item.id);
                continue;
            }
        }
        match system::put_back(&item.trashed_path, &original, who) {
            Ok(landed) => {
                if who == WalkFor::Files {
                    super::search::note_added(&landed);
                }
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

const NOT_THE_SAME: &str = "It isn't in the Trash anymore.";
const DRIVE_AWAY: &str = "It's in the Trash of a drive that isn't connected.";

fn still_in_trash(error: &std::io::Error) -> String {
    format!("It's still in the Trash. {}", io_text(error))
}

/// Gives a replaced item its place back from the Trash, and trashes the one that is there now. The
/// Trash is opened first, and until both have their places neither is lost: if anything fails, the
/// one there now keeps its name and the other goes back to the Trash.
#[cfg(any(target_os = "macos", test))]
pub(super) fn trade_back(path: &Path, id: &str) -> Result<Vec<String>, String> {
    let who = WalkFor::Person;
    let Some(item) = ledger().iter().find(|item| item.id == id).cloned() else {
        return Err("Misty doesn't know where that item came from.".into());
    };
    let text = |error: std::io::Error| io_text(&error);
    let (trash, trashed) =
        gated::parent_for(Path::new(&item.trashed_path), Access::Write, WalkFor::Trash)
            .map_err(|error| still_in_trash(&error))?;
    let (folder, name) = gated::parent_for(path, Access::Write, who).map_err(text)?;
    let mark = uuid::Uuid::new_v4().simple().to_string();
    // Not a name anything clears: until the swap is done this is the only copy.
    let held = std::ffi::OsString::from(format!(".misty-{mark}.back"));
    place::rename_new(&trash, &trashed, &folder, &held).map_err(|error| still_in_trash(&error))?;
    let swapped = super::swap::Swap {
        existing: path,
        target: &folder,
        name: &name,
        from: &folder,
        held: &held,
        aside: super::swap::aside_name(&mark),
        who,
    }
    .run();
    if let Err(error) = swapped {
        let why = io_text(&error);
        return Err(match place::rename_new(&folder, &held, &trash, &trashed) {
            Ok(()) => format!("{why} It's still in the Trash."),
            Err(_) => format!("{why} It's beside it, as {}.", held.to_string_lossy()),
        });
    }
    forget(&[item.id]);
    Ok(vec![path.display().to_string()])
}

/// Elsewhere the Trash gives an item back only to where it was, so the one there now goes first.
#[cfg(all(not(target_os = "macos"), not(test)))]
pub(super) fn trade_back(path: &Path, id: &str) -> Result<Vec<String>, String> {
    let (trashed, failures) = trash_paths(&[path.to_path_buf()]);
    if let Some(failure) = failures.into_iter().next() {
        return Err(failure.error);
    }
    let (result, _) = put_back_ids(&[id.to_owned()]);
    let Some(failure) = result.failed.into_iter().next() else {
        return Ok(result.created);
    };
    let ids: Vec<String> = trashed.into_iter().map(|item| item.id).collect();
    if put_back_ids(&ids).0.failed.is_empty() {
        Err(failure.error)
    } else {
        Err(format!(
            "{} The one that was there now is in the Trash too.",
            failure.error
        ))
    }
}

/// Moves items to the Trash for a Files window, and notes it for Undo. If any couldn't go, the
/// error says how many and why the first one couldn't, though the rest went.
pub(crate) fn trash_now(window: &str, paths: &[PathBuf]) -> Result<Vec<TrashedItem>, String> {
    let (trashed, failures) = trash_for(paths, WalkFor::Files);
    if !trashed.is_empty() {
        let ids = trashed.iter().map(|item| item.id.clone()).collect();
        undo::record(window, "Move to Trash", Change::Trashed(ids));
    }
    let count = failures.len();
    match failures.into_iter().next() {
        Some(failure) if paths.len() == 1 => Err(failure.error),
        Some(failure) => {
            let rest = if trashed.is_empty() {
                ""
            } else {
                " The rest did."
            };
            Err(format!(
                "{count} of {} items couldn't go to the Trash.{rest} The first: {}",
                paths.len(),
                failure.error
            ))
        }
        None => Ok(trashed),
    }
}

/// What Misty put in the Trash that is still there.
pub(crate) fn trashed_now() -> Vec<TrashedItem> {
    let items = ledger().clone();
    let mut present = Vec::new();
    let mut gone = Vec::new();
    for item in items {
        let identity = item.identity.as_deref();
        match system::still_there(&item.trashed_path) {
            Some(true) if system::is_the_same(&item.trashed_path, identity, WalkFor::Files) => {
                present.push(item)
            }
            Some(_) => gone.push(item.id),
            None => {}
        }
    }
    forget(&gone);
    present.sort_by_key(|item| std::cmp::Reverse(item.trashed_at));
    present
}

/// Deletes live items for good. Only for a window that has just asked the person.
pub(crate) fn delete_now(paths: &[PathBuf], stopped: &dyn Fn() -> bool) -> (Vec<Failure>, bool) {
    let mut failures = Vec::new();
    for path in paths {
        if stopped() {
            return (failures, true);
        }
        if let Some(why) = protected(path) {
            failures.push(Failure::new(path, why));
            continue;
        }
        match walk::remove_tree_checked(path, WalkFor::Files, &mut |_| !stopped()) {
            Ok(()) => super::search::note_removed(path),
            Err(error) if files_gate::is_cancel(&error) => {
                super::search::note_removed(path);
                return (failures, true);
            }
            Err(error) => failures.push(Failure::new(path, io_text(&error))),
        }
    }
    (failures, false)
}

/// Deletes for good what Misty put in the Trash. Only for a window that has just asked the person.
pub(crate) fn delete_trashed_now(ids: &[String]) -> Vec<Failure> {
    let mut failures = Vec::new();
    let mut emptied = Vec::new();
    for id in ids {
        let Some(item) = noted(id) else {
            failures.push(Failure {
                path: id.clone(),
                error: "That item isn't in the Trash anymore.".into(),
                code: None,
            });
            continue;
        };
        let same =
            system::is_the_same(&item.trashed_path, item.identity.as_deref(), WalkFor::Files);
        let gone = match system::still_there(&item.trashed_path) {
            Some(false) => Ok(()),
            _ if !same => Ok(()),
            _ => system::delete(&item.trashed_path),
        };
        match gone {
            Ok(()) => emptied.push(item.id),
            Err(error) => failures.push(Failure {
                path: if item.original_path.is_empty() {
                    item.trashed_path.clone()
                } else {
                    item.original_path.clone()
                },
                error: format!("{}: {error}", item.name),
                code: None,
            }),
        }
    }
    forget(&emptied);
    failures
}

#[cfg(test)]
#[path = "trash_tests.rs"]
mod trash_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drive_the_home_folder_and_misty_s_data_are_protected() {
        let home = dirs::home_dir().expect("a home folder");
        let mut asked = vec![PathBuf::from("/"), home.clone()];
        if let Some(up) = home.parent() {
            asked.push(up.to_path_buf());
        }
        if let Some(misty) = misty_core::files::paths::misty_root_dir() {
            asked.push(misty.join("dev"));
        }
        for path in &asked {
            assert!(protected(path).is_some(), "{}", path.display());
        }
        assert!(super::super::asked_path(&format!("{}/../x", home.display())).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_home_folder_spelled_another_way_is_protected_too() {
        let root = tempfile::tempdir().expect("temp folder");
        let home = dirs::home_dir().expect("a home folder");
        misty_core::files::fs::create_dir_all(&home).expect("the tests' own home folder");
        let spelled = home.to_string_lossy().to_uppercase();
        assert_eq!(protected(Path::new(&spelled)), Some(HOME));
        assert_eq!(protected(root.path()), None);
    }

    #[test]
    fn deleting_now_removes_a_folder_and_stops_when_asked() {
        let root = tempfile::tempdir().expect("temp folder");
        let folder = root.path().join("old");
        misty_core::files::fs::create_dir_all(folder.join("inner")).expect("folder");
        misty_core::files::fs::write(folder.join("inner/a.txt"), b"a").expect("write");
        let (failures, stopped) = delete_now(std::slice::from_ref(&folder), &|| false);
        assert!(failures.is_empty() && !stopped, "{failures:?}");
        assert!(!misty_core::files::fs::exists(&folder));
        let (_, stopped) = delete_now(&[root.path().join("x")], &|| true);
        assert!(stopped);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn put_back_keeps_both_when_the_name_is_taken() {
        let root = tempfile::tempdir().expect("temp folder");
        let held = root.path().join("held");
        let back = root.path().join("back");
        misty_core::files::fs::create_dir_all(&held).expect("folder");
        misty_core::files::fs::create_dir_all(&back).expect("folder");
        misty_core::files::fs::write(held.join("notes.txt"), b"old").expect("write");
        misty_core::files::fs::write(back.join("notes.txt"), b"new").expect("write");
        let landed = system::put_back(
            &held.join("notes.txt").display().to_string(),
            &back.join("notes.txt"),
            WalkFor::Person,
        )
        .expect("put back");
        assert_eq!(landed, back.join("notes 2.txt"));
        assert_eq!(
            misty_core::files::fs::read(back.join("notes.txt")).expect("read"),
            b"new"
        );
        assert_eq!(misty_core::files::fs::read(&landed).expect("read"), b"old");
    }
}
