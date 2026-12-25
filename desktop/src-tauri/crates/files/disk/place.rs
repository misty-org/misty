use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io,
    path::PathBuf,
};

use super::checked::{CheckedDir, Gate, ItemKind};
use super::{closed, closed_places, same_place, sys};
use crate::Access;

fn counter_base(stem: &str) -> (&str, u32) {
    match stem.rsplit_once(' ') {
        Some((base, number)) if !base.is_empty() && !number.starts_with('0') => {
            match number.parse::<u32>() {
                Ok(number) if number >= 2 => (base, number + 1),
                _ => (stem, 2),
            }
        }
        _ => (stem, 2),
    }
}

fn numbered(name: &str, n: u32) -> String {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => (stem, Some(ext)),
        _ => (name, None),
    };
    let (base, _) = counter_base(stem);
    match ext {
        Some(ext) => format!("{base} {n}.{ext}"),
        None => format!("{base} {n}"),
    }
}

pub fn keep_both_names(name: &str) -> impl Iterator<Item = String> + '_ {
    let stem = name.rsplit_once('.').map_or(name, |(stem, ext)| {
        if stem.is_empty() || ext.is_empty() {
            name
        } else {
            stem
        }
    });
    let (_, start) = counter_base(stem);
    (start..start.saturating_add(10_000)).map(move |n| numbered(name, n))
}

fn placement(
    from_dir: &CheckedDir,
    from: &OsStr,
    to_dir: &CheckedDir,
    to: &OsStr,
) -> io::Result<(PathBuf, PathBuf)> {
    let source = from_dir.admit_child(from, Access::Write)?;
    let target = to_dir.admit_child(to, Access::Write)?;
    if from_dir.gate() != Gate::App {
        if let Some(why) = closed_places().inside(&source) {
            return Err(closed(&source, why));
        }
    }
    if target != source && target.starts_with(&source) || sits_in(to_dir, from_dir, from) {
        return Err(inside_itself(from));
    }
    Ok((source, target))
}

pub(crate) fn inside_itself(name: &OsStr) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("{} can't go inside itself.", name.to_string_lossy()),
    )
}

/// Whether `dir` is the folder `name` in `parent`, or is anywhere inside it. Asks the disk which
/// folder each one is, so another spelling of the same path is still the same folder.
pub(crate) fn sits_in(dir: &CheckedDir, parent: &CheckedDir, name: &OsStr) -> bool {
    let Ok(outer) = parent.stat_at(name) else {
        return false;
    };
    if outer.kind != ItemKind::Dir || outer.ino == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        dir.path().ancestors().any(|folder| {
            std::fs::symlink_metadata(folder)
                .is_ok_and(|meta| meta.ino() == outer.ino && meta.dev() == outer.dev)
        })
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        false
    }
}

fn same_item(from_dir: &CheckedDir, from: &OsStr, to_dir: &CheckedDir, to: &OsStr) -> bool {
    if from == to || !same_place(from_dir.path(), to_dir.path()) {
        return false;
    }
    let same_text = from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase();
    same_text
        && match (from_dir.stat_at(from), to_dir.stat_at(to)) {
            (Ok(a), Ok(b)) => a.ino == b.ino && a.dev == b.dev && a.ino != 0,
            _ => false,
        }
}

pub fn rename_new(
    from_dir: &CheckedDir,
    from: &OsStr,
    to_dir: &CheckedDir,
    to: &OsStr,
) -> io::Result<()> {
    placement(from_dir, from, to_dir, to)?;
    if same_item(from_dir, from, to_dir, to) {
        return sys::rename(from_dir.sys(), from, to_dir.sys(), to, true);
    }
    sys::rename(from_dir.sys(), from, to_dir.sys(), to, false)
}

pub fn rename_keep_both(
    from_dir: &CheckedDir,
    from: &OsStr,
    to_dir: &CheckedDir,
    to: &OsStr,
) -> io::Result<OsString> {
    match rename_new(from_dir, from, to_dir, to) {
        Ok(()) => return Ok(to.to_owned()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error),
    }
    let wanted = to.to_string_lossy().into_owned();
    for candidate in keep_both_names(&wanted) {
        let candidate = OsString::from(candidate);
        match rename_new(from_dir, from, to_dir, &candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "Every name like this one is taken.",
    ))
}

pub fn replace_with(
    from_dir: &CheckedDir,
    from: &OsStr,
    to_dir: &CheckedDir,
    to: &OsStr,
) -> io::Result<()> {
    placement(from_dir, from, to_dir, to)?;
    sys::rename(from_dir.sys(), from, to_dir.sys(), to, true)
}

pub fn clone_or_copy_new(
    from_dir: &CheckedDir,
    from: &OsStr,
    to_dir: &CheckedDir,
    to: &OsStr,
) -> io::Result<u64> {
    let source = from_dir.admit_child(from, Access::Read)?;
    to_dir.admit_child(to, Access::Write)?;
    match from_dir.stat_at(from)?.kind {
        ItemKind::File => copy_file(from_dir, from, to_dir, to),
        ItemKind::Link => {
            let points = from_dir.read_link(from)?;
            to_dir.sys().symlink(&points, to, &source)?;
            Ok(0)
        }
        ItemKind::Dir => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "That's a folder.",
        )),
        ItemKind::Other => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Only files, folders and links can be copied.",
        )),
    }
}

fn finish(target: &File, meta: &std::fs::Metadata) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        target.set_permissions(std::fs::Permissions::from_mode(meta.mode() & 0o1777))?;
    }
    #[cfg(not(unix))]
    target.set_permissions(meta.permissions())?;
    if let Ok(modified) = meta.modified() {
        target.set_modified(modified)?;
    }
    Ok(())
}

/// As `finish`, with the rest of what a copy of the person's own file keeps: tags and the other
/// extended attributes, whether it is hidden, and when it was made.
fn finish_for(
    gate: Gate,
    source: &File,
    target: &File,
    meta: &std::fs::Metadata,
) -> io::Result<()> {
    if gate != Gate::Files {
        return finish(target, meta);
    }
    sys::copy_file_extended(source, target);
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        sys::copy_file_flags(target, meta.st_flags());
    }
    finish(target, meta)?;
    // Last, since macOS moves this date back when an item is said to have changed before it.
    if let Ok(created) = meta.created() {
        let _ = target.set_times(sys::made_on(created));
    }
    Ok(())
}

pub(crate) fn copy_file(
    from_dir: &CheckedDir,
    from: &OsStr,
    to_dir: &CheckedDir,
    to: &OsStr,
) -> io::Result<u64> {
    to_dir.admit_child(to, Access::Write)?;
    let mut source = from_dir.open_file(from)?;
    let meta = source.metadata()?;
    if sys::clone_file(&source, to_dir.sys(), to)? {
        #[cfg(target_os = "macos")]
        {
            use std::os::macos::fs::MetadataExt as _;
            use std::os::unix::fs::MetadataExt;
            if from_dir.gate() == Gate::Files && sys::locked(meta.st_flags()) {
                to_dir.sys().unlock(to, meta.st_flags())?;
            }
            if meta.mode() & 0o6000 != 0 {
                if let Err(error) = to_dir.sys().set_mode_at(to, meta.mode() & 0o1777) {
                    let _ = to_dir.sys().unlink(to);
                    return Err(error);
                }
            }
        }
        return Ok(meta.len());
    }
    let mut target = to_dir.create_file(to)?;
    let copied = io::copy(&mut source, &mut target)
        .and_then(|bytes| finish_for(from_dir.gate(), &source, &target, &meta).map(|()| bytes));
    if copied.is_err() {
        drop(target);
        let _ = to_dir.sys().unlink(to);
    }
    copied
}
