//! The hidden items Files is making outside its queue: an archive being unpacked, a duplicate, a
//! download. Each is noted in Misty's own folder before it is made, and cleared when the work ends
//! whichever way it ends, so one left by a crash or a lost drive is found and cleared at a later
//! start. A transfer finds its own again, since its job goes on after a restart.
use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

use misty_core::files::disk::{is_held, settle, walk::WalkFor};

use super::files_gate;

fn folder() -> Option<PathBuf> {
    misty_core::files::paths::misty_shared_dir("unfinished")
}

fn note(path: &Path) -> Option<PathBuf> {
    let folder = folder()?;
    let note = folder.join(path.file_name()?);
    misty_core::files::fs::create_dir_all(&folder).ok()?;
    misty_core::files::fs::write(&note, path.to_str()?).ok()?;
    Some(note)
}

/// Clears the item, and the note once the item is known to be gone.
fn clear(path: &Path, note: Option<&Path>) {
    let cleared = settle::discard_tree(path, WalkFor::Files);
    if let (Ok(true), Some(note)) = (cleared, note) {
        let _ = misty_core::files::fs::remove_file(note);
    }
}

/// Clears what a job of the queue made and won't finish, now or once its drive is back.
pub(crate) fn clear_part(path: &Path) {
    if !matches!(settle::discard_tree(path, WalkFor::Files), Ok(true)) {
        note(path);
    }
}

/// A hidden name in a folder, and whatever is made under it. Once that has its final name there is
/// nothing left here to clear.
pub(crate) struct Unfinished {
    path: PathBuf,
    name: OsString,
    note: Option<PathBuf>,
}

impl Unfinished {
    pub(crate) fn new(folder: &Path) -> Self {
        let name = files_gate::held_name();
        let path = folder.join(&name);
        let note = note(&path);
        Self { path, name, note }
    }

    pub(crate) fn name(&self) -> &OsStr {
        &self.name
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        clear(&self.path, self.note.as_deref());
    }
}

/// What earlier runs of Misty left. Read before any work starts, so none of it is in use.
pub(crate) fn left_over() -> Vec<PathBuf> {
    folder()
        .and_then(|folder| misty_core::files::fs::read_dir(folder).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect()
}

pub(crate) fn clear_left_over(notes: Vec<PathBuf>) {
    for note in notes {
        let Ok(path) = misty_core::files::fs::read_to_string(&note).map(PathBuf::from) else {
            continue;
        };
        let own = path.file_name().is_some_and(is_held) && path.file_name() == note.file_name();
        if own {
            clear(&path, Some(&note));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_crash_left_is_cleared_at_the_next_start_and_nothing_else() {
        let scratch = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(scratch.path()).unwrap();
        let half = Unfinished::new(&root);
        std::fs::create_dir_all(half.path().join("in")).unwrap();
        std::fs::write(half.path().join("in/a.txt"), "half").unwrap();
        let (path, noted) = (half.path().to_path_buf(), half.note.clone().unwrap());
        // As a crash does: nothing runs on the way out.
        std::mem::forget(half);
        assert!(left_over().contains(&noted));

        let away = root.join("away").join(files_gate::held_name());
        clear_part(&away);
        let waits = folder().unwrap().join(away.file_name().unwrap());
        let theirs = root.join("notes.txt");
        std::fs::write(&theirs, "words").unwrap();
        let planted = folder().unwrap().join("notes.txt");
        std::fs::write(&planted, theirs.to_str().unwrap()).unwrap();

        clear_left_over(vec![noted.clone(), waits.clone(), planted.clone()]);
        assert!(!path.exists() && !noted.exists());
        assert!(waits.exists(), "its drive may only be away");
        assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "words");

        std::fs::create_dir_all(away.parent().unwrap()).unwrap();
        std::fs::write(&away, "half").unwrap();
        clear_left_over(vec![waits.clone()]);
        assert!(!away.exists() && !waits.exists());
        std::fs::remove_file(planted).unwrap();
    }

    #[test]
    fn what_was_finished_stays_and_what_was_not_goes() {
        let scratch = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(scratch.path()).unwrap();
        for finish in [true, false] {
            let made = Unfinished::new(&root);
            std::fs::write(made.path(), "whole").unwrap();
            if finish {
                std::fs::rename(made.path(), root.join("done.txt")).unwrap();
            }
            let noted = made.note.clone().unwrap();
            assert!(noted.exists());
            drop(made);
            assert!(!noted.exists());
        }
        let left: Vec<_> = std::fs::read_dir(&root).unwrap().flatten().collect();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].file_name(), "done.txt");
    }
}
