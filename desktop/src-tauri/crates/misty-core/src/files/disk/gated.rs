//! Opens a folder, or the one an item is in, through the gate of whoever asks.
use std::{
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
};

use super::{place, walk::WalkFor, CheckedDir, CheckedFile as File};
use crate::files::Access;

pub fn split(path: &Path) -> io::Result<(&Path, &OsStr)> {
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => Ok((parent, name)),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "A whole drive can't be used here.",
        )),
    }
}

pub fn dir(path: &Path, access: Access, who: WalkFor) -> io::Result<CheckedDir> {
    match who {
        WalkFor::Person => CheckedDir::open(path, access),
        WalkFor::Files => CheckedDir::open_for_files(path, access),
        WalkFor::Agent => CheckedDir::open_for_agent(path, access),
        WalkFor::Trash => CheckedDir::open_in_trash(path, access),
    }
}

pub fn parent(path: &Path, access: Access) -> io::Result<(CheckedDir, OsString)> {
    parent_for(path, access, WalkFor::Person)
}

pub fn parent_for(path: &Path, access: Access, who: WalkFor) -> io::Result<(CheckedDir, OsString)> {
    if who == WalkFor::Agent {
        return CheckedDir::open_parent_for_agent(path, access);
    }
    let (folder, name) = split(path)?;
    Ok((dir(folder, access, who)?, name.to_owned()))
}

pub fn open_read(path: &Path) -> io::Result<File> {
    open_read_for(path, WalkFor::Person)
}

pub fn open_read_for(path: &Path, who: WalkFor) -> io::Result<File> {
    let (folder, name) = parent_for(path, Access::Read, who)?;
    folder.open_file(&name)
}

pub fn stat(path: &Path) -> io::Result<std::fs::Metadata> {
    let (folder, name) = parent(path, Access::Read)?;
    folder.metadata(&name)
}

pub fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "Cancelled.")
}

pub fn create_file_keep_both(folder: &CheckedDir, wanted: &str) -> io::Result<(OsString, File)> {
    let first = std::iter::once(wanted.to_owned());
    for name in first.chain(place::keep_both_names(wanted)) {
        let name = OsString::from(name);
        match folder.create_file(&name) {
            Ok(file) => return Ok((name, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "Every name like this one is taken.",
    ))
}

/// The next free name in a folder like one that is taken.
pub fn keep_both_name(dir: &Path, name: &str) -> PathBuf {
    let free = |candidate: &PathBuf| {
        matches!(
            std::fs::symlink_metadata(candidate),
            Err(error) if error.kind() == io::ErrorKind::NotFound
        )
    };
    place::keep_both_names(name)
        .map(|candidate| dir.join(candidate))
        .find(free)
        .unwrap_or_else(|| dir.join(format!("{name} {}", uuid::Uuid::new_v4())))
}

/// A name for an item Misty is still making. It is hidden, and no one else's.
pub fn held_name() -> OsString {
    format!(".misty-{}.part", uuid::Uuid::new_v4().simple()).into()
}
