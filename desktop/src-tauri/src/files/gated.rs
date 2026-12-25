use std::{
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
};

use ::files::disk::{fs_disk, place, walk::WalkFor, CheckedDir, CheckedFile as File};
use ::files::Access;

pub(crate) fn split(path: &Path) -> io::Result<(&Path, &OsStr)> {
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => Ok((parent, name)),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "A whole drive can't be used here.",
        )),
    }
}

pub(crate) fn dir(path: &Path, access: Access, who: WalkFor) -> io::Result<CheckedDir> {
    match who {
        WalkFor::Person => CheckedDir::open(path, access),
        WalkFor::Files => CheckedDir::open_for_files(path, access),
        WalkFor::Agent => CheckedDir::open_for_agent(path, access),
        WalkFor::Trash => CheckedDir::open_in_trash(path, access),
    }
}

pub(crate) fn parent(path: &Path, access: Access) -> io::Result<(CheckedDir, OsString)> {
    parent_for(path, access, WalkFor::Person)
}

pub(crate) fn parent_for(
    path: &Path,
    access: Access,
    who: WalkFor,
) -> io::Result<(CheckedDir, OsString)> {
    if who == WalkFor::Agent {
        return CheckedDir::open_parent_for_agent(path, access);
    }
    let (folder, name) = split(path)?;
    Ok((dir(folder, access, who)?, name.to_owned()))
}

pub(crate) fn open_read(path: &Path) -> io::Result<File> {
    open_read_for(path, WalkFor::Person)
}

pub(crate) fn open_read_for(path: &Path, who: WalkFor) -> io::Result<File> {
    let (folder, name) = parent_for(path, Access::Read, who)?;
    folder.open_file(&name)
}

pub(crate) fn create_file_keep_both(
    folder: &CheckedDir,
    wanted: &str,
) -> io::Result<(OsString, File)> {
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
pub(crate) fn keep_both_name(dir: &Path, name: &str) -> PathBuf {
    let free = |candidate: &PathBuf| {
        matches!(
            fs_disk::symlink_metadata(candidate),
            Err(error) if error.kind() == io::ErrorKind::NotFound
        )
    };
    place::keep_both_names(name)
        .map(|candidate| dir.join(candidate))
        .find(free)
        .unwrap_or_else(|| dir.join(format!("{name} {}", uuid::Uuid::new_v4())))
}
