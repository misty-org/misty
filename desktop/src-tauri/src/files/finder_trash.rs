//! What Finder and other apps put in the Trash on a Mac: each drive's own Trash is listed, and
//! what it holds is known by where it lies and its identity, since Misty never noted it. Where an
//! item came from is read from the `.DS_Store` Finder keeps there. One without that is listed all
//! the same, with no place to go back to. macOS shows Misty a Trash only with Full Disk Access.
use std::{
    collections::HashMap,
    ffi::OsStr,
    io::Read,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex},
};

use misty_core::files::{
    disk::{settle::identity, walk::WalkFor, CheckedDir},
    Access,
};

use super::ds_store::{self, Origin};
use super::entry::files_entry_for;
use super::files_gate;
use super::trash::TrashedItem;

const STORE: &str = ".DS_Store";
const FOUND: &str = "found";
const LISTED_MOST: usize = 20_000;

/// A Trash, and the drive its items' places are counted from.
pub(super) struct Root {
    pub trash: PathBuf,
    pub drive: PathBuf,
}

/// Tests never look at the person's own Trash.
#[cfg(test)]
fn roots() -> Vec<Root> {
    Vec::new()
}

#[cfg(not(test))]
fn roots() -> Vec<Root> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let mut roots = vec![Root {
        trash: home.join(".Trash"),
        drive: PathBuf::from("/"),
    }];
    let Ok(me) = misty_core::files::disk::fs_files::metadata(&home).map(|meta| meta.uid()) else {
        return roots;
    };
    let drives = files_gate::dir(Path::new("/Volumes"), Access::Read)
        .and_then(|volumes| volumes.read_dir())
        .unwrap_or_default();
    for drive in drives {
        let drive = Path::new("/Volumes").join(drive.name);
        // The startup drive is there too, as a link.
        if files_gate::is_dir(&drive) {
            roots.push(Root {
                trash: drive.join(".Trashes").join(me.to_string()),
                drive,
            });
        }
    }
    roots
}

type Origins = Arc<HashMap<String, Origin>>;

/// The store last read, by its identity, size and change time, since emptying the Trash asks for
/// it once for each item.
type Kept = ((u64, u64, u64, i64, i64), Origins);
static LAST: Mutex<Option<Kept>> = Mutex::new(None);

fn origins_in(folder: &CheckedDir) -> Origins {
    let read = || -> std::io::Result<Origins> {
        let file = folder.open_file(OsStr::new(STORE))?;
        let meta = file.metadata()?;
        let now = (
            meta.dev(),
            meta.ino(),
            meta.len(),
            meta.ctime(),
            meta.ctime_nsec(),
        );
        let last = || LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((was, origins)) = &*last() {
            if *was == now {
                return Ok(origins.clone());
            }
        }
        let mut bytes = Vec::new();
        file.take(ds_store::LARGEST).read_to_end(&mut bytes)?;
        let origins = Arc::new(ds_store::origins(&bytes));
        *last() = Some((now, origins.clone()));
        Ok(origins)
    };
    read().unwrap_or_default()
}

/// Where the item was, if the text can only mean a place on its own drive.
fn place(drive: &Path, trashed: &str, origin: &Origin) -> Option<PathBuf> {
    let mut path = drive.to_path_buf();
    for part in Path::new(origin.folder.as_ref()?).components() {
        match part {
            Component::Normal(name) => path.push(name),
            Component::RootDir | Component::CurDir => {}
            _ => return None,
        }
    }
    let name = origin.name.as_deref().unwrap_or(trashed);
    let mut parts = Path::new(name).components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(only)), None) if only == OsStr::new(name) => path.push(only),
        _ => return None,
    }
    Some(path)
}

fn item_at(root: &Root, name: &str, origin: Option<&Origin>) -> Option<TrashedItem> {
    let path = root.trash.join(name);
    let entry = files_entry_for(&path).ok()?;
    let identity = identity(&path, WalkFor::Files).ok()??;
    let was = origin.and_then(|origin| place(&root.drive, name, origin));
    let trashed_path = path.display().to_string();
    Some(TrashedItem {
        id: format!("{FOUND}|{identity}|{trashed_path}"),
        name: was.as_deref().map_or(entry.name, super::display_name),
        original_path: was.map_or_else(String::new, |was| was.display().to_string()),
        trashed_path,
        trashed_at: files_gate::stat(&path).map_or(0, |meta| meta.ctime().saturating_mul(1000)),
        kind: entry.kind,
        size: entry.size,
        identity: Some(identity),
    })
}

fn listed(roots: &[Root]) -> Vec<TrashedItem> {
    let mut items = Vec::new();
    for root in roots {
        let Ok(folder) = files_gate::dir(&root.trash, Access::Read) else {
            continue;
        };
        let origins = origins_in(&folder);
        for item in folder.read_dir().unwrap_or_default() {
            // A name that isn't text can't be named by the page.
            let Some(name) = item.name.to_str().filter(|name| *name != STORE) else {
                continue;
            };
            if items.len() >= LISTED_MOST {
                return items;
            }
            items.extend(item_at(root, name, origins.get(name)));
        }
    }
    items
}

/// What Misty noted, with what else is in the Trash after it, newest first.
pub(super) fn with_found(noted: Vec<TrashedItem>) -> Vec<TrashedItem> {
    joined(noted, listed(&roots()))
}

fn joined(mut noted: Vec<TrashedItem>, found: Vec<TrashedItem>) -> Vec<TrashedItem> {
    let known: std::collections::HashSet<String> =
        noted.iter().map(|item| item.trashed_path.clone()).collect();
    noted.extend(
        found
            .into_iter()
            .filter(|item| !known.contains(&item.trashed_path)),
    );
    noted.sort_by_key(|item| std::cmp::Reverse(item.trashed_at));
    noted
}

/// The item an id from the list names, if it is still that item and lies right in a Trash.
pub(super) fn item(id: &str) -> Option<TrashedItem> {
    item_in(&roots(), id)
}

fn item_in(roots: &[Root], id: &str) -> Option<TrashedItem> {
    let mut parts = id.splitn(3, '|');
    let (FOUND, was, path) = (parts.next()?, parts.next()?, parts.next()?) else {
        return None;
    };
    let path = super::asked_path(path).ok()?;
    let name = path.file_name()?.to_str().filter(|name| *name != STORE)?;
    let root = roots
        .iter()
        .find(|root| path.parent() == Some(root.trash.as_path()))?;
    let folder = files_gate::dir(&root.trash, Access::Read).ok()?;
    item_at(root, name, origins_in(&folder).get(name))
        .filter(|item| item.identity.as_deref() == Some(was))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::ds_store::tests::trash_store;

    /// A drive with a Trash of its own, in a throwaway folder.
    fn drive() -> (tempfile::TempDir, Root) {
        let dir = tempfile::Builder::new()
            .prefix("misty-finder-trash-")
            .tempdir()
            .unwrap();
        let drive = std::fs::canonicalize(dir.path()).unwrap();
        let trash = drive.join(".Trashes").join("501");
        std::fs::create_dir_all(&trash).unwrap();
        (dir, Root { trash, drive })
    }

    #[test]
    fn items_say_where_they_were_when_the_trash_knows() {
        let (_dir, root) = drive();
        std::fs::write(root.trash.join("a 2.txt"), "a").unwrap();
        std::fs::create_dir(root.trash.join("Old")).unwrap();
        std::fs::write(
            root.trash.join(STORE),
            trash_store(&[("a 2.txt", "Desk/Work/", "a.txt")]),
        )
        .unwrap();
        let mut items = listed(std::slice::from_ref(&root));
        items.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].name, "Old");
        assert_eq!(items[0].original_path, "");
        assert_eq!(items[1].name, "a.txt");
        assert_eq!(
            items[1].original_path,
            root.drive.join("Desk/Work/a.txt").display().to_string()
        );
        let again = item_in(std::slice::from_ref(&root), &items[1].id).unwrap();
        assert_eq!(again.trashed_path, items[1].trashed_path);
    }

    #[test]
    fn a_damaged_store_leaves_the_items_listed() {
        let (_dir, root) = drive();
        std::fs::write(root.trash.join("a.txt"), "a").unwrap();
        std::fs::write(root.trash.join(STORE), b"\0\0\0\x01Bud1\xff\xff\xff\xff").unwrap();
        let items = listed(&[root]);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].original_path, "");
    }

    #[test]
    fn a_place_outside_the_drive_is_no_place() {
        let at = |folder: &str, name: &str| {
            place(
                Path::new("/Volumes/Stick"),
                "x",
                &Origin {
                    folder: Some(folder.into()),
                    name: Some(name.into()),
                },
            )
        };
        assert_eq!(at("a/b/", "c"), Some(PathBuf::from("/Volumes/Stick/a/b/c")));
        assert_eq!(at("", "c"), Some(PathBuf::from("/Volumes/Stick/c")));
        assert_eq!(
            at("/etc/", "c"),
            Some(PathBuf::from("/Volumes/Stick/etc/c"))
        );
        assert_eq!(at("../Users/", "c"), None);
        assert_eq!(at("a/", "../c"), None);
        assert_eq!(at("a/", "b/c"), None);
        assert_eq!(at("a/", ""), None);
        assert_eq!(at("a/", ".."), None);
    }

    #[test]
    fn only_that_item_right_in_a_trash_is_named() {
        let (_dir, root) = drive();
        let trashed = root.trash.join("a.txt");
        std::fs::write(&trashed, "a").unwrap();
        std::fs::write(root.drive.join("live.txt"), "live").unwrap();
        let roots = [root];
        let id = listed(&roots)[0].id.clone();
        assert!(item_in(&roots, &id).is_some());
        let live = roots[0].drive.join("live.txt");
        let was = identity(&live, WalkFor::Files).unwrap().unwrap();
        assert!(item_in(&roots, &format!("{FOUND}|{was}|{}", live.display())).is_none());
        assert!(item_in(&roots, "found|1:1").is_none());
        assert!(item_in(&roots, "").is_none());
        // Held elsewhere first, so the new file can't be given the same identity.
        std::fs::rename(&trashed, roots[0].drive.join("moved.txt")).unwrap();
        std::fs::write(&trashed, "another").unwrap();
        assert!(item_in(&roots, &id).is_none());
    }

    #[test]
    fn what_misty_noted_is_not_listed_twice() {
        let (_dir, root) = drive();
        std::fs::write(root.trash.join("a.txt"), "a").unwrap();
        std::fs::write(root.trash.join("b.txt"), "b").unwrap();
        let found = listed(&[root]);
        let mut noted = found[0].clone();
        noted.id = "noted".into();
        let all = joined(vec![noted], found);
        assert_eq!(all.len(), 2);
        assert_eq!(all.iter().filter(|item| item.id == "noted").count(), 1);
    }
}
