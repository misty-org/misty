// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
//! The Trash for agents' changes, and putting back what they replaced. Items go to the system's own
//! Trash, the one Finder and Explorer show, and Misty keeps a ledger of where each one came from
//! (`files_trash_ledger` in `misty.db`, and in memory), since the Trash itself can't be listed on
//! macOS without Full Disk Access. Put Back never replaces what is there now: the item comes back
//! under the next free name. An item in the Trash is known by its identity as well as its place, so a
//! different item that has taken its name there is never put back for it. Never a drive, the home
//! folder or Misty's own data.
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

use ::files::disk::{fs_disk, settle::identity, walk::WalkFor};
use ::files::Access;
use tauri::AppHandle;

use super::entry::{entry_for, FileKind};
use super::listing::io_text;
use super::{failed, gated};

#[derive(Clone, Debug)]
pub struct TrashedItem {
    pub id: String,
    pub original_path: String,
    pub trashed_path: String,
    pub trashed_at: i64,
    pub kind: FileKind,
    pub size: u64,
    /// None for an item from before Misty noted it, or where the system has no such thing.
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
                Ok(TrashedItem {
                    id: row.get(0)?,
                    original_path: row.get(1)?,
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
fn protected(path: &Path) -> Option<&'static str> {
    if path.parent().is_none() {
        return Some(DRIVE);
    }
    let home = dirs::home_dir();
    let misty = ::files::paths::misty_root_dir();
    if home.as_ref().is_some_and(|home| home.starts_with(path)) {
        return Some(HOME);
    }
    if misty
        .as_ref()
        .is_some_and(|misty| misty.starts_with(path) || path.starts_with(misty))
        && !::files::disk::in_agents_own(path)
    {
        return Some(MISTY);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let place = |path: &Path| {
            fs_disk::symlink_metadata(path)
                .ok()
                .map(|meta| (meta.dev(), meta.ino()))
        };
        let here = place(path)?;
        let above = path
            .parent()
            .and_then(|up| fs_disk::metadata(up).ok())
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
        use ::files::{disk::place, Access};
        let text = |error: std::io::Error| super::io_text(&error);
        let folder = test_trash();
        ::files::fs::create_dir_all(&folder).map_err(text)?;
        let held = super::gated::dir(&folder, Access::Write, WalkFor::Person).map_err(text)?;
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

    /// Whether the Trash that held an item isn't there now, as while its drive is unplugged.
    fn away(trashed: &str) -> bool {
        use ::files::disk::fs_disk;
        let trash = Path::new(trashed).parent().unwrap_or(Path::new("/"));
        let missing = |path: &Path| matches!(fs_disk::symlink_metadata(path), Err(error) if error.kind() == std::io::ErrorKind::NotFound);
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
        let dev = |path: &Path| ::files::disk::fs_disk::metadata(path).map(|meta| meta.dev());
        Some(dev(path).ok()? == dev(path.parent()?).ok()?)
    }

    /// The way to an item Misty itself put in the Trash. The person's gate opens no Trash
    /// otherwise.
    pub(super) const IN_TRASH: WalkFor = WalkFor::Trash;

    /// Whether the item at that place is the one Misty put there. One that can't be looked at is
    /// left to the change itself to be refused.
    pub(super) fn is_the_same(trashed: &str, identity: Option<&str>) -> bool {
        let Some(was) = identity else { return true };
        match super::identity(Path::new(trashed), IN_TRASH) {
            Ok(Some(now)) => now == was,
            _ => true,
        }
    }

    pub(super) fn put_back(trashed: &str, original: &Path) -> Result<PathBuf, String> {
        use ::files::disk::place;
        use ::files::Access;
        let text = |error: std::io::Error| super::io_text(&error);
        if away(trashed) {
            return Err(super::DRIVE_AWAY.into());
        }
        let (held, name) = super::gated::parent_for(Path::new(trashed), Access::Write, IN_TRASH)
            .map_err(|error| super::still_in_trash(&error))?;
        let (folder, wanted) = super::gated::parent(original, Access::Write).map_err(text)?;
        let landed = place::rename_keep_both(&held, &name, &folder, &wanted)
            .map_err(|error| super::still_in_trash(&error))?;
        Ok(original.with_file_name(landed))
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

    pub(super) const IN_TRASH: WalkFor = WalkFor::Person;

    /// Here the system's own id names the item, so nothing else can stand in for it.
    pub(super) fn is_the_same(_trashed: &str, _identity: Option<&str>) -> bool {
        true
    }

    pub(super) fn put_back(trashed: &str, original: &Path) -> Result<std::path::PathBuf, String> {
        let item = find(trashed).ok_or("It isn't in the Trash anymore.")?;
        let from = item.original_path();
        trash::os_limited::restore_all([item]).map_err(|error| error.to_string())?;
        if from == original {
            return Ok(from);
        }
        // One that was replaced went to the Trash from the hidden folder it had stepped into.
        let text = |error: std::io::Error| super::io_text(&error);
        let (held, name) = super::gated::parent(&from, super::Access::Write).map_err(text)?;
        let (folder, wanted) =
            super::gated::parent(original, super::Access::Write).map_err(text)?;
        let landed =
            ::files::disk::place::rename_keep_both(&held, &name, &folder, &wanted).map_err(text)?;
        if let Some((up, aside)) = from
            .parent()
            .and_then(|aside| super::gated::split(aside).ok())
        {
            if let Ok(up) = super::gated::dir(up, super::Access::Write, WalkFor::Person) {
                let _ = up.remove_dir(aside);
            }
        }
        Ok(original.with_file_name(landed))
    }
}

/// Puts one item in the Trash and notes where it came from.
pub fn trash_path(path: &Path) -> Result<TrashedItem, String> {
    let item = put_in_trash(path).map_err(|error| failed(path, error))?;
    save(std::slice::from_ref(&item));
    ledger().push(item.clone());
    Ok(item)
}

fn put_in_trash(path: &Path) -> Result<TrashedItem, String> {
    if let Some(why) = protected(path).or_else(|| ::files::disk::holds_closed(path)) {
        return Err(why.into());
    }
    let entry = gated::parent(path, Access::Write)
        .and_then(|(folder, name)| folder.metadata(&name))
        .and_then(|_| entry_for(path))
        .map_err(|error| io_text(&error))?;
    let before = identity(path, WalkFor::Person).ok().flatten();
    let landed = system::trash(path)?;
    // Some disks give an item a new identity when it moves, so the one it has in the Trash is what
    // counts, when it can be read there.
    let identity = identity(Path::new(&landed), system::IN_TRASH)
        .ok()
        .flatten()
        .or(before);
    Ok(TrashedItem {
        id: uuid::Uuid::new_v4().to_string(),
        original_path: path.display().to_string(),
        trashed_path: landed,
        trashed_at: super::db::now_ms(),
        kind: entry.kind,
        size: entry.size,
        identity,
    })
}

fn noted(id: &str) -> Option<TrashedItem> {
    ledger().iter().find(|item| item.id == id).cloned()
}

/// Puts an item back where it came from, and says where it landed.
pub fn put_back(id: &str) -> Result<PathBuf, String> {
    let item = noted(id)
        .filter(|item| !item.original_path.is_empty())
        .ok_or("Misty doesn't know where that item came from.")?;
    let original = PathBuf::from(&item.original_path);
    if !system::is_the_same(&item.trashed_path, item.identity.as_deref()) {
        forget(&[item.id]);
        return Err(failed(&original, NOT_THE_SAME));
    }
    if let Some(parent) = original.parent() {
        fs_disk::create_dir_all(parent).map_err(|error| failed(&original, io_text(&error)))?;
    }
    let landed = system::put_back(&item.trashed_path, &original)
        .map_err(|error| failed(&original, error))?;
    forget(&[item.id]);
    Ok(landed)
}

const NOT_THE_SAME: &str = "It isn't in the Trash anymore.";
const DRIVE_AWAY: &str = "It's in the Trash of a drive that isn't connected.";

fn still_in_trash(error: &std::io::Error) -> String {
    format!("It's still in the Trash. {}", io_text(error))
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
        if let Some(misty) = ::files::paths::misty_root_dir() {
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
        ::files::fs::create_dir_all(&home).expect("the tests' own home folder");
        let spelled = home.to_string_lossy().to_uppercase();
        assert_eq!(protected(Path::new(&spelled)), Some(HOME));
        assert_eq!(protected(root.path()), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn put_back_keeps_both_when_the_name_is_taken() {
        let root = tempfile::tempdir().expect("temp folder");
        let held = root.path().join("held");
        let back = root.path().join("back");
        ::files::fs::create_dir_all(&held).expect("folder");
        ::files::fs::create_dir_all(&back).expect("folder");
        ::files::fs::write(held.join("notes.txt"), b"old").expect("write");
        ::files::fs::write(back.join("notes.txt"), b"new").expect("write");
        let landed = system::put_back(
            &held.join("notes.txt").display().to_string(),
            &back.join("notes.txt"),
        )
        .expect("put back");
        assert_eq!(landed, back.join("notes 2.txt"));
        assert_eq!(
            ::files::fs::read(back.join("notes.txt")).expect("read"),
            b"new"
        );
        assert_eq!(::files::fs::read(&landed).expect("read"), b"old");
    }
}
