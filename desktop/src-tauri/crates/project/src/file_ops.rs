//! File work for a project on another computer, where the Editor can't reach the disk itself.

use std::path::Path;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde::{Deserialize, Serialize};

use crate::disk;
use crate::files::{self, entry_revision};
use crate::path::resolve_workspace_path;

const CHANGED: &str =
    "This file changed on disk. Copy your edits or discard them and reopen the file.";
const ENTRY_CHANGED: &str = "The item changed. Refresh the file tree and try again.";
/// Shorter than any limit on how long a request may take.
const LONGEST_WAIT: Duration = Duration::from_secs(15);
const LOOK_EVERY: Duration = Duration::from_millis(500);
const MOST_BYTES: u64 = 4 * 1024 * 1024;
const LARGEST_FILE: u64 = 100 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectBytes {
    pub base64: String,
    pub size: u64,
    /// Changes when the file does, so parts of two versions never mix.
    pub version: String,
}

fn revision_of(path: &Path) -> Option<String> {
    let bytes = disk::read(path).ok()?;
    Some(blake3::hash(&bytes).to_hex().to_string())
}

/// Saves a file that still has the revision the Editor read, so the old text needn't be sent.
/// Saving the same text twice is fine, as after a connection was lost before the answer came.
pub fn write_file_at(
    root: &Path,
    relative: &str,
    revision: &str,
    content: &str,
) -> Result<String, String> {
    let wanted = blake3::hash(content.as_bytes()).to_hex().to_string();
    let now = files::read_file(root, relative).map_err(|_| CHANGED)?;
    let (Some(text), Some(on_disk)) = (now.text, now.revision) else {
        return Err(CHANGED.into());
    };
    if on_disk == wanted {
        return Ok(wanted);
    }
    if on_disk != revision {
        return Err(CHANGED.into());
    }
    files::write_file(root, relative, Some(&text), content)
}

/// Waits for a file to differ from a revision. False when it hasn't after a while.
pub fn wait_for_change(root: &Path, relative: &str, revision: &str) -> Result<bool, String> {
    let path = resolve_workspace_path(root, relative)?;
    let deadline = Instant::now() + LONGEST_WAIT;
    let mut seen = None;
    loop {
        let look = disk::metadata(&path)
            .ok()
            .map(|meta| (meta.len(), meta.modified().ok()));
        // Reads the file only when something about it moved.
        if seen.as_ref() != Some(&look) {
            if revision_of(&path).as_deref() != Some(revision) {
                return Ok(true);
            }
            seen = Some(look);
        }
        if Instant::now() >= deadline {
            return Ok(false);
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

pub fn read_bytes(
    root: &Path,
    relative: &str,
    offset: u64,
    length: Option<u64>,
) -> Result<ProjectBytes, String> {
    use std::io::{Read as _, Seek as _};
    let path = resolve_workspace_path(root, relative)?;
    let failed = |error: std::io::Error| format!("Couldn't read this file: {error}");
    let mut file = disk::open(&path).map_err(failed)?;
    let meta = file.metadata().map_err(failed)?;
    if !meta.is_file() {
        return Err("That path isn't a file.".into());
    }
    if meta.len() > LARGEST_FILE {
        return Err("This file is too large to preview.".into());
    }
    file.seek(std::io::SeekFrom::Start(offset))
        .map_err(failed)?;
    let mut bytes = Vec::new();
    file.take(length.unwrap_or(MOST_BYTES).min(MOST_BYTES))
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    Ok(ProjectBytes {
        base64: base64::engine::general_purpose::STANDARD.encode(bytes),
        size: meta.len(),
        version: entry_revision(&path, &meta).unwrap_or_default(),
    })
}

fn unchanged(root: &Path, relative: &str, expected: Option<&str>) -> Result<(), String> {
    let path = resolve_workspace_path(root, relative)?;
    let meta = disk::metadata(&path).map_err(|_| ENTRY_CHANGED)?;
    if expected.is_some() && entry_revision(&path, &meta).as_deref() != expected {
        return Err(ENTRY_CHANGED.into());
    }
    Ok(())
}

pub fn rename_entry(
    root: &Path,
    from: &str,
    to: &str,
    expected: Option<&str>,
) -> Result<(), String> {
    unchanged(root, from, expected)?;
    files::rename_entry(root, from, to)
}

/// Puts a file or folder in that computer's Trash, never deletes it.
pub fn trash_entry(root: &Path, relative: &str, expected: Option<&str>) -> Result<(), String> {
    unchanged(root, relative, expected)?;
    let path = resolve_workspace_path(root, relative)?;
    if disk::canonicalize(root).ok().as_deref() == Some(&path) {
        return Err("Can't delete the workspace folder itself.".into());
    }
    move_to_trash(&path).map_err(|_| "Couldn't move this item to the Trash.".into())
}

pub fn move_to_trash(path: &Path) -> Result<(), trash::Error> {
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut trash = trash::TrashContext::default();
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        trash.set_delete_method(DeleteMethod::NsFileManager);
    }
    trash.delete(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_needs_the_revision_it_started_from_and_can_be_sent_twice() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "one").unwrap();
        let first = files::read_file(dir.path(), "a.txt")
            .unwrap()
            .revision
            .unwrap();
        let second = write_file_at(dir.path(), "a.txt", &first, "two").unwrap();
        assert_eq!(
            write_file_at(dir.path(), "a.txt", &first, "two").unwrap(),
            second
        );
        std::fs::write(&file, "someone else").unwrap();
        assert_eq!(
            write_file_at(dir.path(), "a.txt", &second, "three").unwrap_err(),
            CHANGED
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "someone else");
    }

    #[test]
    fn a_change_is_noticed_while_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "one").unwrap();
        let revision = files::read_file(dir.path(), "a.txt")
            .unwrap()
            .revision
            .unwrap();
        assert!(wait_for_change(dir.path(), "a.txt", &"0".repeat(64)).unwrap());
        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            std::fs::write(&file, "two!").unwrap();
        });
        let started = Instant::now();
        assert!(wait_for_change(dir.path(), "a.txt", &revision).unwrap());
        assert!(started.elapsed() < Duration::from_secs(5));
        writer.join().unwrap();
        assert!(wait_for_change(dir.path(), "../a.txt", &revision).is_err());
    }

    #[test]
    fn bytes_come_in_ranges_and_an_item_that_changed_stays() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.png"), [0, 1, 2, 3]).unwrap();
        let part = read_bytes(dir.path(), "a.png", 1, Some(2)).unwrap();
        assert_eq!((part.base64.as_str(), part.size), ("AQI=", 4));
        assert!(trash_entry(dir.path(), "a.png", Some("old")).is_err());
        assert!(rename_entry(dir.path(), "a.png", "b.png", Some("old")).is_err());
        rename_entry(dir.path(), "a.png", "b.png", Some(&part.version)).unwrap();
        assert!(dir.path().join("b.png").exists());
    }
}
