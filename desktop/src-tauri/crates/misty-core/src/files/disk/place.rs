use std::{
    ffi::{OsStr, OsString},
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::PathBuf,
};

use super::checked::{CheckedDir, Gate, ItemKind};
use super::{closed, closed_places, same_place, sys};
use crate::files::Access;

const CHUNK: usize = 1 << 20;

#[derive(Debug)]
pub(crate) struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Cancelled.")
    }
}

impl std::error::Error for Cancelled {}

pub(crate) fn cancelled() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, Cancelled)
}

pub(crate) fn is_cancelled(error: &io::Error) -> bool {
    error.get_ref().is_some_and(|inner| inner.is::<Cancelled>())
}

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
pub fn sits_in(dir: &CheckedDir, parent: &CheckedDir, name: &OsStr) -> bool {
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
        ItemKind::File => copy_file(from_dir, from, to_dir, to, false, &mut |_| true),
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

fn chunked(
    source: &mut File,
    target: &mut File,
    progress: &mut dyn FnMut(u64) -> bool,
) -> io::Result<u64> {
    let mut buffer = vec![0u8; CHUNK];
    let mut total = 0u64;
    loop {
        let read = match source.read(&mut buffer) {
            Ok(0) => return Ok(total),
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        target.write_all(&buffer[..read])?;
        total += read as u64;
        if !progress(read as u64) {
            return Err(cancelled());
        }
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

/// As `finish`, with the rest of what a copy keeps in the person's own Files: tags and the other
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
        let _ = target.set_times(sys::dates(None, Some(created)));
    }
    Ok(())
}

pub fn stream_file(
    from_dir: &CheckedDir,
    from: &OsStr,
    to_dir: &CheckedDir,
    to: &OsStr,
    offset: u64,
    progress: &mut dyn FnMut(u64) -> bool,
) -> io::Result<u64> {
    let mut source = from_dir.open_file(from)?;
    let meta = source.metadata()?;
    let (mut target, start) = if offset == 0 {
        (to_dir.create_file(to)?, 0)
    } else {
        let target = to_dir.open_write(to)?;
        let had = target.metadata()?.len();
        let start = had.min(offset).min(meta.len());
        target.set_len(start)?;
        (target, start)
    };
    source.seek(SeekFrom::Start(start))?;
    target.seek(SeekFrom::Start(start))?;
    let copied = chunked(&mut source, &mut target, progress)?;
    target.sync_data()?;
    finish_for(from_dir.gate(), &source, &target, &meta)?;
    Ok(start + copied)
}

pub(crate) fn copy_file(
    from_dir: &CheckedDir,
    from: &OsStr,
    to_dir: &CheckedDir,
    to: &OsStr,
    keep_partial: bool,
    progress: &mut dyn FnMut(u64) -> bool,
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
        if !progress(meta.len()) {
            return Err(cancelled());
        }
        return Ok(meta.len());
    }
    let mut target = to_dir.create_file(to)?;
    let copied = chunked(&mut source, &mut target, progress)
        .and_then(|bytes| finish_for(from_dir.gate(), &source, &target, &meta).map(|()| bytes));
    let keep = keep_partial && copied.as_ref().is_err_and(is_cancelled);
    if copied.is_err() && !keep {
        drop(target);
        let _ = to_dir.sys().unlink(to);
    }
    copied
}

/// Whether the file already copied so far holds the same bytes as the start of the original, so a
/// copy may go on from its end.
pub(crate) fn starts_the_same(
    from_dir: &CheckedDir,
    from: &OsStr,
    to_dir: &CheckedDir,
    to: &OsStr,
    goes_on: &mut dyn FnMut() -> bool,
) -> io::Result<bool> {
    let mut whole = from_dir.open_file(from)?;
    let mut part = to_dir.open_file(to)?;
    same_start(&mut whole, &mut part, goes_on)
}

/// Whether `part` is the start of `whole`.
pub(crate) fn same_start(
    whole: &mut File,
    part: &mut File,
    goes_on: &mut dyn FnMut() -> bool,
) -> io::Result<bool> {
    let mut left = part.metadata()?.len();
    let (mut ours, mut theirs) = (vec![0u8; CHUNK], vec![0u8; CHUNK]);
    while left > 0 {
        if !goes_on() {
            return Err(cancelled());
        }
        let size = left.min(CHUNK as u64) as usize;
        part.read_exact(&mut ours[..size])?;
        match whole.read_exact(&mut theirs[..size]) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(false),
            Err(error) => return Err(error),
        }
        if ours[..size] != theirs[..size] {
            return Ok(false);
        }
        left -= size as u64;
    }
    Ok(true)
}
