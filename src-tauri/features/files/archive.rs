// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
//! Zip archives for agents' files.zip and files.extract: a zip is written and read here through
//! open, checked folder handles, with caps on the bytes and items one archive may unpack to. Links
//! inside archives are left out.
use std::{
    ffi::{OsStr, OsString},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

use file_access::disk::{walk, CheckedDir, CheckedFile as File, ItemKind};
use file_access::Access;
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

use super::gated;
use super::progress::Stop;

const ENTRIES_MOST: usize = 200_000;
const BYTES_MOST: u64 = 50 << 30;
const SPARE: u64 = 1 << 30;
const CHUNK: usize = 256 * 1024;

pub(crate) fn free_name(dir: &Path, name: &str) -> PathBuf {
    let wanted = dir.join(name);
    match file_access::disk::fs_disk::symlink_metadata(&wanted) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => wanted,
        _ => super::transfer::keep_both_name(dir, name),
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub bytes: u64,
    pub entries: usize,
}

impl Limits {
    pub(crate) fn for_folder(folder: &Path) -> Self {
        let room = free_space(folder)
            .map(|free| free.saturating_sub(SPARE))
            .unwrap_or(BYTES_MOST);
        Self {
            bytes: room.min(BYTES_MOST),
            entries: ENTRIES_MOST,
        }
    }
}

#[cfg(unix)]
fn free_space(path: &Path) -> io::Result<u64> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let name = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::other("The path holds a NUL byte."))?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `name` is NUL-terminated and outlives the call; `stat` is written on success.
    if unsafe { libc::statvfs(name.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: statvfs returned 0, so it filled `stat`.
    let stat = unsafe { stat.assume_init() };
    #[allow(clippy::useless_conversion)]
    let block = u64::from(stat.f_frsize);
    #[allow(clippy::useless_conversion)]
    let free = u64::from(stat.f_bavail);
    Ok(free.saturating_mul(block))
}

#[cfg(windows)]
fn free_space(path: &Path) -> io::Result<u64> {
    let text = path.display().to_string().to_lowercase();
    let text = text.trim_start_matches(r"\\?\");
    let disks = sysinfo::Disks::new_with_refreshed_list();
    disks
        .list()
        .iter()
        .filter(|disk| text.starts_with(&disk.mount_point().display().to_string().to_lowercase()))
        .max_by_key(|disk| disk.mount_point().as_os_str().len())
        .map(|disk| disk.available_space())
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
}

#[derive(Debug, Default)]
pub(crate) struct Tally {
    pub files: u64,
    pub bytes: u64,
    pub entries: usize,
    pub skipped: u64,
}

fn too_big() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "it unpacks to more than there is room for here",
    )
}

fn too_many() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "it holds more items than can be unpacked here",
    )
}

fn outside() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "an item in it would land outside its folder",
    )
}

pub(crate) fn safe_relative(name: &str) -> Option<PathBuf> {
    let normalized = name.replace('\\', "/");
    let mut relative = PathBuf::new();
    for component in Path::new(&normalized).components() {
        match component {
            Component::Normal(part) => relative.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!relative.as_os_str().is_empty()).then_some(relative)
}

fn open_inside(root: &CheckedDir, relative: &Path) -> io::Result<Option<CheckedDir>> {
    let mut current: Option<CheckedDir> = None;
    for part in relative.components() {
        let Component::Normal(name) = part else {
            return Err(outside());
        };
        let here = current.as_ref().unwrap_or(root);
        let next = match here.child(name, Access::Write) {
            Ok(dir) => dir,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                match here.create_dir(name) {
                    Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
                        return Err(error)
                    }
                    _ => {}
                }
                here.child(name, Access::Write)?
            }
            Err(error) => return Err(error),
        };
        current = Some(next);
    }
    Ok(current)
}

pub(crate) struct Unpacker<'a> {
    root: &'a CheckedDir,
    last: Option<(PathBuf, Option<CheckedDir>)>,
    limits: Limits,
    pub tally: Tally,
    stop: &'a Stop,
    progress: &'a mut dyn FnMut(u64, &str),
}

impl<'a> Unpacker<'a> {
    pub(crate) fn new(
        root: &'a CheckedDir,
        limits: Limits,
        stop: &'a Stop,
        progress: &'a mut dyn FnMut(u64, &str),
    ) -> Self {
        Self {
            root,
            last: None,
            limits,
            tally: Tally::default(),
            stop,
            progress,
        }
    }

    fn counted(&mut self) -> io::Result<()> {
        if self.stop.stopped() {
            return Err(gated::cancelled());
        }
        self.tally.entries += 1;
        if self.tally.entries > self.limits.entries {
            return Err(too_many());
        }
        Ok(())
    }

    fn folder(&mut self, relative: &Path) -> io::Result<&CheckedDir> {
        let fresh = !matches!(&self.last, Some((path, _)) if path.as_path() == relative);
        if fresh {
            let opened = open_inside(self.root, relative)?;
            self.last = Some((relative.to_path_buf(), opened));
        }
        Ok(match &self.last {
            Some((_, Some(dir))) => dir,
            _ => self.root,
        })
    }

    pub(crate) fn dir(&mut self, relative: &Path) -> io::Result<()> {
        self.counted()?;
        self.folder(relative).map(drop)
    }

    pub(crate) fn file(
        &mut self,
        relative: &Path,
        reader: &mut dyn Read,
        executable: bool,
    ) -> io::Result<()> {
        self.counted()?;
        let (Some(name), parent) = (
            relative.file_name().map(OsStr::to_owned),
            relative.parent().unwrap_or(Path::new("")).to_path_buf(),
        ) else {
            return Err(outside());
        };
        let shown = name.to_string_lossy().into_owned();
        let mut out = match self.folder(&parent)?.create_file(&name) {
            Ok(out) => out,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                self.tally.skipped += 1;
                return Ok(());
            }
            Err(error) => return Err(error),
        };
        let mut buffer = vec![0u8; CHUNK];
        loop {
            if self.stop.stopped() {
                return Err(gated::cancelled());
            }
            let read = match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            self.tally.bytes = self.tally.bytes.saturating_add(read as u64);
            if self.tally.bytes > self.limits.bytes {
                return Err(too_big());
            }
            out.write_all(&buffer[..read])?;
            (self.progress)(read as u64, &shown);
        }
        #[cfg(unix)]
        if executable {
            use std::os::unix::fs::PermissionsExt;
            let _ = out.set_permissions(std::fs::Permissions::from_mode(0o755));
        }
        #[cfg(not(unix))]
        let _ = executable;
        self.tally.files += 1;
        Ok(())
    }

    pub(crate) fn skip(&mut self) -> io::Result<()> {
        self.counted()?;
        self.tally.skipped += 1;
        Ok(())
    }
}

pub(crate) fn unpack_zip(file: File, into: &mut Unpacker<'_>) -> io::Result<()> {
    let mut zip = ZipArchive::new(file).map_err(io::Error::other)?;
    if zip.len() > into.limits.entries {
        return Err(too_many());
    }
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(io::Error::other)?;
        let relative = safe_relative(entry.name()).ok_or_else(outside)?;
        if relative.starts_with("__MACOSX") || entry.is_symlink() {
            into.skip()?;
            continue;
        }
        if entry.is_dir() {
            into.dir(&relative)?;
        } else {
            let executable = entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0);
            into.file(&relative, &mut entry, executable)?;
        }
    }
    Ok(())
}

fn zip_time(modified: Option<SystemTime>) -> Option<zip::DateTime> {
    use chrono::{Datelike, Timelike};
    let local = chrono::DateTime::<chrono::Local>::from(modified?);
    zip::DateTime::from_date_and_time(
        u16::try_from(local.year()).ok()?,
        local.month() as u8,
        local.day() as u8,
        local.hour() as u8,
        local.minute() as u8,
        (local.second() as u8).min(58),
    )
    .ok()
}

fn options_for(size: u64, modified: Option<SystemTime>, mode: u32) -> SimpleFileOptions {
    let mut options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(size >= u32::MAX as u64);
    if let Some(time) = zip_time(modified) {
        options = options.last_modified_time(time);
    }
    if cfg!(unix) {
        options = options.unix_permissions(mode & 0o777);
    }
    options
}

pub(crate) enum Naming<'a> {
    Exact(&'a str),
    KeepBoth(&'a str),
}

pub(crate) struct Packer<'a> {
    writer: ZipWriter<File>,
    who: walk::WalkFor,
    stop: &'a Stop,
    progress: &'a mut dyn FnMut(u64, &str),
    limits: Limits,
    pub tally: Tally,
}

fn zip_error(error: zip::result::ZipError) -> io::Error {
    io::Error::other(error)
}

#[cfg(unix)]
fn mode_of(meta: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode()
}

#[cfg(not(unix))]
fn mode_of(_meta: &std::fs::Metadata) -> u32 {
    0o644
}

impl<'a> Packer<'a> {
    fn room(&mut self, size: u64) -> io::Result<()> {
        if self.stop.stopped() {
            return Err(gated::cancelled());
        }
        self.tally.entries += 1;
        if self.tally.entries > self.limits.entries {
            return Err(too_many());
        }
        if self.tally.bytes.saturating_add(size) > self.limits.bytes {
            return Err(too_big());
        }
        Ok(())
    }

    fn copy_in(&mut self, mut source: File, name: &str) -> io::Result<()> {
        let mut buffer = vec![0u8; CHUNK];
        loop {
            if self.stop.stopped() {
                return Err(gated::cancelled());
            }
            let read = match source.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            self.writer.write_all(&buffer[..read])?;
            self.tally.bytes += read as u64;
            (self.progress)(read as u64, name);
        }
        self.tally.files += 1;
        Ok(())
    }

    fn file(
        &mut self,
        dir: &CheckedDir,
        name: &OsStr,
        inside: &str,
        size: u64,
        modified: Option<SystemTime>,
        mode: u32,
    ) -> io::Result<()> {
        self.room(size)?;
        let source = dir.open_file(name)?;
        self.writer
            .start_file(inside, options_for(size, modified, mode))
            .map_err(zip_error)?;
        self.copy_in(source, inside)
    }

    fn link(&mut self, dir: &CheckedDir, name: &OsStr, inside: &str) -> io::Result<()> {
        if self.who == walk::WalkFor::Agent {
            self.tally.skipped += 1;
            return Ok(());
        }
        self.room(0)?;
        let target = dir.read_link(name)?;
        self.writer
            .add_symlink(
                inside,
                target.to_string_lossy().replace('\\', "/"),
                options_for(0, None, 0o777),
            )
            .map_err(zip_error)
    }

    fn folder(&mut self, inside: &str, modified: Option<SystemTime>, mode: u32) -> io::Result<()> {
        self.room(0)?;
        self.writer
            .add_directory(format!("{inside}/"), options_for(0, modified, mode))
            .map_err(zip_error)
    }

    pub(crate) fn add(&mut self, source: &Path) -> io::Result<()> {
        let (parent, name) = gated::parent_for(source, Access::Read, self.who)?;
        let meta = parent.metadata(&name)?;
        let inside = name.to_string_lossy().into_owned();
        let modified = meta.modified().ok();
        if meta.file_type().is_symlink() {
            return self.link(&parent, &name, &inside);
        }
        if meta.is_file() {
            return self.file(
                &parent,
                &name,
                &inside,
                meta.len(),
                modified,
                mode_of(&meta),
            );
        }
        if !meta.is_dir() {
            self.tally.skipped += 1;
            return Ok(());
        }
        self.folder(&inside, modified, mode_of(&meta))?;
        let who = self.who;
        walk::walk(source, Access::Read, who, &mut |step| {
            if step.item.name == ".DS_Store" {
                return Ok(walk::WalkFlow::Continue);
            }
            let relative = step
                .relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            let path = format!("{inside}/{relative}");
            match step.item.kind {
                ItemKind::Dir => self.folder(&path, step.item.modified, step.item.mode)?,
                ItemKind::File => self.file(
                    step.dir,
                    &step.item.name,
                    &path,
                    step.item.len,
                    step.item.modified,
                    step.item.mode,
                )?,
                ItemKind::Link => self.link(step.dir, &step.item.name, &path)?,
                ItemKind::Other => self.tally.skipped += 1,
            }
            Ok(walk::WalkFlow::Continue)
        })
    }
}

pub(crate) fn pack(
    sources: &[PathBuf],
    dir: &CheckedDir,
    naming: Naming<'_>,
    who: walk::WalkFor,
    stop: &Stop,
    progress: &mut dyn FnMut(u64, &str),
) -> io::Result<(PathBuf, Tally)> {
    let (name, file) = match naming {
        Naming::Exact(name) => {
            let name = OsString::from(name);
            let file = dir.create_file(&name)?;
            (name, file)
        }
        Naming::KeepBoth(name) => gated::create_file_keep_both(dir, name)?,
    };
    let mut packer = Packer {
        writer: ZipWriter::new(file),
        who,
        stop,
        progress,
        limits: Limits {
            bytes: BYTES_MOST,
            entries: ENTRIES_MOST,
        },
        tally: Tally::default(),
    };
    let added = sources.iter().try_for_each(|source| packer.add(source));
    let Packer { writer, tally, .. } = packer;
    let packed = added.and_then(|()| writer.finish().map(drop).map_err(zip_error));
    match packed {
        Ok(()) => Ok((dir.path().join(&name), tally)),
        Err(error) => {
            let _ = dir.remove_file(&name);
            Err(error)
        }
    }
}

#[cfg(test)]
#[path = "archive_tests.rs"]
mod archive_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_paths_never_leave_their_folder() {
        assert_eq!(safe_relative("a/b.txt"), Some(PathBuf::from("a/b.txt")));
        assert_eq!(safe_relative("./a"), Some(PathBuf::from("a")));
        assert_eq!(safe_relative("../evil"), None);
        assert_eq!(safe_relative("a/../../evil"), None);
        assert_eq!(safe_relative("/etc/passwd"), None);
        assert_eq!(safe_relative("..\\evil"), None);
        assert_eq!(safe_relative(""), None);
    }

    fn zip_of(entries: &[(&str, &[u8])]) -> PathBuf {
        let root = tempfile::tempdir().expect("temp folder").keep();
        let archive = root.join("test.zip");
        let file = CheckedDir::open(&root, Access::Write)
            .and_then(|dir| dir.create_file(OsStr::new("test.zip")))
            .expect("create");
        let mut writer = ZipWriter::new(file);
        for (name, body) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .expect("entry");
            writer.write_all(body).expect("write");
        }
        writer.finish().expect("finish");
        archive
    }

    fn unpack(archive: &Path, limits: Limits) -> (io::Result<()>, PathBuf, Tally) {
        let parent = archive.parent().expect("folder");
        let into = parent.join("out");
        file_access::fs::create_dir_all(&into).expect("folder");
        let root = CheckedDir::open(&into, Access::Write).expect("open");
        let stop = Stop::default();
        let mut progress = |_: u64, _: &str| {};
        let mut unpacker = Unpacker::new(&root, limits, &stop, &mut progress);
        let file = gated::open_read(archive).expect("archive");
        let result = unpack_zip(file, &mut unpacker);
        (result, into, unpacker.tally)
    }

    #[test]
    fn a_zip_never_writes_outside_its_folder() {
        let archive = zip_of(&[("ok.txt", b"fine"), ("../evil.txt", b"bad")]);
        let parent = archive.parent().expect("folder").to_path_buf();
        let limits = Limits {
            bytes: 1 << 20,
            entries: 10,
        };
        let (result, into, _) = unpack(&archive, limits);
        assert!(result.is_err());
        assert!(!file_access::fs::exists(parent.join("evil.txt")));
        assert!(file_access::fs::exists(into.join("ok.txt")));
        let _ = file_access::fs::remove_dir_all(&parent);
    }

    #[test]
    fn a_zip_stops_at_its_item_and_byte_caps() {
        let archive = zip_of(&[("a.txt", b"1"), ("b.txt", b"2"), ("c.txt", b"3")]);
        let parent = archive.parent().expect("folder").to_path_buf();
        let (result, _, _) = unpack(
            &archive,
            Limits {
                bytes: 1 << 20,
                entries: 2,
            },
        );
        assert!(result.is_err());
        let _ = file_access::fs::remove_dir_all(&parent);
        let archive = zip_of(&[("big.bin", &[9u8; 4096])]);
        let parent = archive.parent().expect("folder").to_path_buf();
        let (result, _, _) = unpack(
            &archive,
            Limits {
                bytes: 1000,
                entries: 10,
            },
        );
        assert!(result.is_err());
        let archive_ok = zip_of(&[("dir/a.txt", b"hello")]);
        let parent_ok = archive_ok.parent().expect("folder").to_path_buf();
        let (result, into, tally) = unpack(
            &archive_ok,
            Limits {
                bytes: 1 << 20,
                entries: 10,
            },
        );
        assert!(result.is_ok());
        assert_eq!(tally.files, 1);
        assert_eq!(
            file_access::fs::read(into.join("dir/a.txt")).expect("read"),
            b"hello"
        );
        let _ = file_access::fs::remove_dir_all(&parent);
        let _ = file_access::fs::remove_dir_all(&parent_ok);
    }
}
