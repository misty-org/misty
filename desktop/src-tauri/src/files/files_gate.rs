//! `gated` for the person's Files windows. These open the whole computer once the person allows
//! it, and until then only what the rest of Misty may open.
use std::{
    ffi::{OsStr, OsString},
    fs::Metadata,
    io,
    path::{Path, PathBuf},
};

use misty_core::files::{
    disk::{place, settle, walk::WalkFor, CheckedDir, CheckedFile as File},
    Access,
};

pub(crate) use super::gated::held_name;
pub(crate) use super::unfinished::clear_part;
use super::{gated, unfinished::Unfinished};

pub(crate) fn dir(path: &Path, access: Access) -> io::Result<CheckedDir> {
    gated::dir(path, access, WalkFor::Files)
}

pub(crate) fn parent(path: &Path, access: Access) -> io::Result<(CheckedDir, OsString)> {
    gated::parent_for(path, access, WalkFor::Files)
}

pub(crate) fn open_read(path: &Path) -> io::Result<File> {
    gated::open_read_for(path, WalkFor::Files)
}

pub(crate) fn stat(path: &Path) -> io::Result<Metadata> {
    let (folder, name) = parent(path, Access::Read)?;
    folder.metadata(&name)
}

pub(crate) fn is_dir(path: &Path) -> bool {
    stat(path).is_ok_and(|meta| meta.is_dir())
}

pub(crate) fn holds(folder: &CheckedDir, name: &OsStr) -> io::Result<bool> {
    match folder.metadata(name) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub(crate) fn is_cancel(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::Interrupted
}

/// Whether two open folders are the same one, however each was spelled.
pub(crate) fn same_folder(a: &CheckedDir, b: &CheckedDir) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if let (Ok(a), Ok(b)) = (
            misty_core::files::disk::fs_files::metadata(a.path()),
            misty_core::files::disk::fs_files::metadata(b.path()),
        ) {
            return a.dev() == b.dev() && a.ino() == b.ino();
        }
    }
    let fold = |path: &Path| path.to_string_lossy().to_lowercase();
    if cfg!(any(target_os = "macos", windows)) {
        fold(a.path()) == fold(b.path())
    } else {
        a.path() == b.path()
    }
}

/// A new file under a hidden name, which gets its own name only once it is whole and goes if it
/// never is.
pub(crate) struct Held {
    folder: CheckedDir,
    made: Unfinished,
}

impl Held {
    pub(crate) fn create(folder: &Path) -> io::Result<(Self, File)> {
        let folder = dir(folder, Access::Write)?;
        let made = Unfinished::new(folder.path());
        let file = folder.create_file(made.name())?;
        Ok((Self { folder, made }, file))
    }

    pub(crate) fn land(self, file: File, name: &str) -> io::Result<OsString> {
        file.sync_all()?;
        drop(file);
        land(&self.folder, self.made.name(), OsStr::new(name))
    }
}

/// Gives a finished item its name, or the next free one like it, and answers with the one it got.
pub(crate) fn land(folder: &CheckedDir, held: &OsStr, name: &OsStr) -> io::Result<OsString> {
    let landed = place::rename_keep_both(folder, held, folder, name)?;
    settle::flush_folder(folder)?;
    Ok(landed)
}

/// Gives an item another name in its folder, never one in use.
pub(crate) fn rename(folder: &CheckedDir, from: &OsStr, to: &OsStr) -> io::Result<()> {
    place::rename_new(folder, from, folder, to)
}

/// A name, then the ones an item gets when that is taken.
pub(crate) fn names_like(name: &str) -> impl Iterator<Item = String> + '_ {
    std::iter::once(name.to_owned()).chain(place::keep_both_names(name))
}

/// Whether an item's bytes are only in the cloud, so that reading it would fetch them.
pub(crate) fn online_only(meta: &Metadata) -> bool {
    misty_core::files::disk::placeholder(meta)
}

pub(crate) fn real_path(path: &Path) -> io::Result<PathBuf> {
    misty_core::files::disk::fs_files::canonicalize(path)
}

/// Tests that need Files' access on or off take turns, since the switch is one for the process.
#[cfg(all(test, unix))]
pub(crate) fn turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::files::{entry, tags};

    struct Allowed;

    impl Drop for Allowed {
        fn drop(&mut self) {
            misty_core::files::disk::revoke_files();
        }
    }

    #[test]
    fn letting_files_in_opens_files_alone() {
        let _turn = turn();
        let folder = Path::new("/usr/bin");
        assert!(stat(folder).is_err());
        assert!(entry::kind_and_size(folder).is_err());
        for who in [WalkFor::Files, WalkFor::Person] {
            assert!(gated::dir(folder, Access::Read, who).is_err());
        }
        // An agent's own gate answers here; the folders lent to it are checked per run, elsewhere.
        let agents = || {
            [
                folder,
                Path::new("/"),
                Path::new("/etc"),
                Path::new("/usr/bin/.env"),
            ]
            .map(|path| {
                (
                    gated::dir(path, Access::Read, WalkFor::Agent).is_ok(),
                    crate::files::agent_paths::admit_path(path, Access::Read).is_ok(),
                    crate::files::agent_paths::admit_path(path, Access::Write).is_ok(),
                )
            })
        };
        let before = agents();
        assert_eq!(
            before[3],
            (false, false, false),
            "an agent never opens .env"
        );
        misty_core::files::disk::allow_files();
        let allowed = Allowed;
        assert!(stat(folder).is_ok());
        assert!(entry::files_entry_for(folder).is_ok());
        assert!(crate::files::listing::list_folder(Path::new("/usr"), false).is_ok());

        assert!(gated::stat(folder).is_err());
        assert!(entry::entry_for(folder).is_err());
        assert!(gated::dir(folder, Access::Read, WalkFor::Person).is_err());
        assert_eq!(agents(), before);
        assert!(tags::read_tags(folder).is_empty());
        assert!(misty_core::files::disk::check_disk_link(folder, Access::Write).is_err());

        drop(allowed);
        assert!(stat(folder).is_err());
        assert!(entry::files_entry_for(folder).is_err());
        assert!(crate::files::listing::list_folder(Path::new("/usr"), false).is_err());
    }
}
