use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        RwLock,
    },
};

static WHOLE_DISK: AtomicBool = AtomicBool::new(false);
static OPENED: RwLock<Option<HashSet<PathBuf>>> = RwLock::new(None);

pub fn set_whole_disk(on: bool) {
    WHOLE_DISK.store(on, Ordering::SeqCst);
}

pub fn whole_disk() -> bool {
    WHOLE_DISK.load(Ordering::SeqCst)
}

pub fn root_of(path: &Path) -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    if let Some(home) = dirs::home_dir() {
        if let Ok(inside) = path.strip_prefix(&home) {
            let mut parts = inside.components().map(|part| part.as_os_str());
            let first = parts.next()?;
            if first == "Desktop" || first == "Documents" || first == "Downloads" {
                return Some(home.join(first));
            }
            if first != "Library" {
                return None;
            }
            let library = home.join("Library");
            let second = parts.next()?;
            if second == "Mobile Documents" {
                return Some(library.join(second));
            }
            if second == "CloudStorage" {
                return Some(library.join(second).join(parts.next()?));
            }
            return None;
        }
    }
    let inside = path.strip_prefix("/Volumes").ok()?;
    let name = inside.components().next()?;
    Some(Path::new("/Volumes").join(name))
}

fn opened(root: &Path) -> bool {
    OPENED
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .is_some_and(|roots| roots.contains(root))
}

pub fn may_read_unasked(path: &Path) -> bool {
    whole_disk() || root_of(path).is_none_or(|root| opened(&root))
}

pub fn note_opened(path: &Path) -> Option<PathBuf> {
    let root = root_of(path)?;
    let mut roots = OPENED
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    roots
        .get_or_insert_with(HashSet::new)
        .insert(root.clone())
        .then_some(root)
}

pub fn load_opened(found: impl IntoIterator<Item = PathBuf>) {
    let mut roots = OPENED
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    roots.get_or_insert_with(HashSet::new).extend(found);
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn protected_folders_wait_until_opened() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(
            root_of(&home.join("Documents/a/b.txt")),
            Some(home.join("Documents"))
        );
        assert_eq!(
            root_of(&home.join("Library/CloudStorage/Dropbox/x")),
            Some(home.join("Library/CloudStorage/Dropbox"))
        );
        assert_eq!(
            root_of(Path::new("/Volumes/Backup/x")),
            Some(PathBuf::from("/Volumes/Backup"))
        );
        assert_eq!(root_of(&home.join("code/app")), None);
        assert_eq!(root_of(&home.join("Library/Caches")), None);
        let downloads = home.join("Downloads/misty-protected-test");
        assert!(!may_read_unasked(&downloads) || whole_disk());
        assert_eq!(note_opened(&downloads), Some(home.join("Downloads")));
        assert!(may_read_unasked(&downloads.join("file")));
        assert_eq!(note_opened(&downloads), None);
    }
}
