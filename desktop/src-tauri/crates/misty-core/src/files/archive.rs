// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
//! Zip archives, for agents' files.zip and files.extract and for the person's Compress and Extract
//! (`compress`): a zip is written and read here through open, checked folder handles, with caps on
//! the bytes and items one archive may unpack to. For the person, links that stay inside the folder
//! are made once everything else is there, so nothing is ever written through one; for an agent
//! every link is left out. Whatever is left out is counted. What comes out of an archive that came
//! from the internet gets the same mark the archive has, so macOS asks before opening it too.
use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

use crate::files::{
    disk::{gated, place, walk, CheckedDir, CheckedFile as File, ItemKind},
    quarantine::Mark,
    Access,
};

const ENTRIES_MOST: usize = 200_000;
const BYTES_MOST: u64 = 50 << 30;
const SPARE: u64 = 1 << 30;
const CHUNK: usize = 256 * 1024;

pub fn free_name(dir: &Path, name: &str) -> PathBuf {
    let wanted = dir.join(name);
    match std::fs::symlink_metadata(&wanted) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => wanted,
        _ => gated::keep_both_name(dir, name),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub bytes: u64,
    pub entries: usize,
}

impl Limits {
    pub fn for_folder(folder: &Path) -> Self {
        let room = crate::files::volume::capacity(folder)
            .map(|(free, _)| free.saturating_sub(SPARE))
            .unwrap_or(BYTES_MOST);
        Self {
            bytes: room.min(BYTES_MOST),
            entries: ENTRIES_MOST,
        }
    }
}

#[derive(Debug, Default)]
pub struct Tally {
    pub files: u64,
    pub bytes: u64,
    pub entries: usize,
    pub skipped: u64,
}

pub fn too_big() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "it unpacks to more than there is room for here",
    )
}

pub fn too_many() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "it holds more items than can be unpacked here",
    )
}

pub fn outside() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "an item in it would land outside its folder",
    )
}

pub fn safe_relative(name: &str) -> Option<PathBuf> {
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

fn open_inside(
    root: &CheckedDir,
    relative: &Path,
    mark: Option<&Mark>,
) -> io::Result<Option<CheckedDir>> {
    let mut current: Option<CheckedDir> = None;
    for part in relative.components() {
        let Component::Normal(name) = part else {
            return Err(outside());
        };
        let here = current.as_ref().unwrap_or(root);
        let next = match here.child(name, Access::Write) {
            Ok(dir) => dir,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let made = match here.create_dir(name) {
                    Err(error) if error.kind() != io::ErrorKind::AlreadyExists => {
                        return Err(error)
                    }
                    made => made.is_ok(),
                };
                let dir = here.child(name, Access::Write)?;
                if let (true, Some(mark)) = (made, mark) {
                    mark.put_on_folder(&dir)?;
                }
                dir
            }
            Err(error) => return Err(error),
        };
        current = Some(next);
    }
    Ok(current)
}

/// Whether a link `depth` folders down can only lead to something in the same folder tree. Going up
/// after going down is refused, since what it went down into may be a link itself.
pub fn link_stays_inside(depth: usize, target: &Path) -> bool {
    let (mut level, mut went_down) = (depth, false);
    for part in target.components() {
        match part {
            Component::Normal(_) => went_down = true,
            Component::CurDir => {}
            Component::ParentDir if level > 0 && !went_down => level -= 1,
            _ => return false,
        }
    }
    true
}

fn split(relative: &Path) -> io::Result<(&Path, &OsStr)> {
    match (relative.parent(), relative.file_name()) {
        (Some(parent), Some(name)) => Ok((parent, name)),
        _ => Err(outside()),
    }
}

/// Names what a path would add or change, when nothing may be made there.
pub type Refuse = fn(&Path) -> Option<String>;

/// How many of the items left out are named.
const LEFT_OUT_SHOWN: usize = 20;

/// Hears how many bytes went by and of what, and says when to stop. The default does neither.
#[derive(Default)]
pub struct Watch<'a> {
    pub stop: Option<&'a dyn Fn() -> bool>,
    pub progress: Option<&'a mut dyn FnMut(u64, &str)>,
}

impl Watch<'_> {
    fn stopped(&self) -> bool {
        self.stop.is_some_and(|stop| stop())
    }

    fn tell(&mut self, bytes: u64, item: &str) {
        if let Some(progress) = &mut self.progress {
            progress(bytes, item);
        }
    }
}

pub struct Unpacker<'a> {
    root: &'a CheckedDir,
    /// None leaves every link out. Otherwise the ones still to be made, and where each points.
    links: Option<Vec<(PathBuf, PathBuf)>>,
    last: Option<(PathBuf, Option<CheckedDir>)>,
    /// The items to unpack, with all they hold. None unpacks everything.
    only: Option<HashSet<PathBuf>>,
    /// Where the items go, and which of them aren't made there. The rest are unpacked.
    leave: Option<(PathBuf, Refuse)>,
    /// The first of the items left out.
    pub left_out: Vec<String>,
    mark: Option<Mark>,
    /// How many items of the archive were among those.
    pub picked: usize,
    limits: Limits,
    pub tally: Tally,
    watch: Watch<'a>,
}

impl<'a> Unpacker<'a> {
    pub fn new(root: &'a CheckedDir, limits: Limits) -> Self {
        Self {
            root,
            links: None,
            last: None,
            only: None,
            leave: None,
            left_out: Vec::new(),
            mark: None,
            picked: 0,
            limits,
            tally: Tally::default(),
            watch: Watch::default(),
        }
    }

    /// Says how far it is, and stops when asked.
    pub fn watched(mut self, watch: Watch<'a>) -> Self {
        self.watch = watch;
        self
    }

    /// For the person's own archives: makes the links in them too.
    pub fn with_links(mut self) -> Self {
        self.links = Some(Vec::new());
        self
    }

    pub fn only(mut self, only: Option<HashSet<PathBuf>>) -> Self {
        self.only = only;
        self
    }

    /// Unpacks all but the items whose final path, in `place`, is one that may not be made.
    pub fn leaving_out(mut self, place: PathBuf, leave: Refuse) -> Self {
        self.leave = Some((place, leave));
        self
    }

    fn left(&mut self, relative: &Path) -> bool {
        let left = self.leave.as_ref().is_some_and(|(place, leave)| {
            relative
                .ancestors()
                .filter(|item| *item != Path::new(""))
                .any(|item| leave(&place.join(item)).is_some())
        });
        if left {
            self.tally.skipped += 1;
            if self.left_out.len() < LEFT_OUT_SHOWN {
                self.left_out.push(relative.display().to_string());
            }
        }
        left
    }

    /// Puts the archive's own mark on every file and folder made.
    pub fn marked(mut self, mark: Option<Mark>) -> Self {
        self.mark = mark;
        self
    }

    /// Whether an item is to be unpacked. One that isn't still counts toward the most an archive
    /// may hold.
    pub fn wants(&mut self, relative: &Path) -> io::Result<bool> {
        let wanted = self
            .only
            .as_ref()
            .is_none_or(|only| relative.ancestors().any(|above| only.contains(above)))
            && !self.left(relative);
        if wanted {
            self.picked += 1;
        } else {
            self.counted()?;
        }
        Ok(wanted)
    }

    fn counted(&mut self) -> io::Result<()> {
        if self.watch.stopped() {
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
            let opened = open_inside(self.root, relative, self.mark.as_ref())?;
            self.last = Some((relative.to_path_buf(), opened));
        }
        Ok(match &self.last {
            Some((_, Some(dir))) => dir,
            _ => self.root,
        })
    }

    pub fn dir(&mut self, relative: &Path) -> io::Result<()> {
        self.counted()?;
        self.folder(relative).map(drop)
    }

    pub fn file(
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
        if let Some(mark) = &self.mark {
            mark.put_on_file(&out)?;
        }
        let mut buffer = vec![0u8; CHUNK];
        loop {
            if self.watch.stopped() {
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
            self.watch.tell(read as u64, &shown);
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

    pub fn skip(&mut self) -> io::Result<()> {
        self.counted()?;
        self.tally.skipped += 1;
        Ok(())
    }

    /// Passes over what only describes the archive, which the person has no use for.
    pub fn pass_over(&mut self) -> io::Result<()> {
        match self.links {
            Some(_) => self.counted(),
            None => self.skip(),
        }
    }

    pub fn link(&mut self, relative: &Path, points: &Path) -> io::Result<()> {
        let depth = relative.components().count().saturating_sub(1);
        match &mut self.links {
            Some(links) if !points.as_os_str().is_empty() && link_stays_inside(depth, points) => {
                links.push((relative.to_path_buf(), points.to_path_buf()));
                self.counted()
            }
            _ => self.skip(),
        }
    }

    /// A second name for a file already unpacked, which gets a copy of it.
    pub fn same_as(&mut self, relative: &Path, first: &Path) -> io::Result<()> {
        if self.links.is_none() {
            return self.skip();
        }
        self.counted()?;
        let (from, from_name) = split(first)?;
        let (into, name) = split(relative)?;
        let mut folder = None;
        for part in from.components() {
            match folder
                .as_ref()
                .unwrap_or(self.root)
                .child(part.as_os_str(), Access::Read)
            {
                Ok(next) => folder = Some(next),
                Err(_) => {
                    self.tally.skipped += 1;
                    return Ok(());
                }
            }
        }
        let folder = folder.as_ref().unwrap_or(self.root);
        let size = match folder.metadata(from_name) {
            Ok(meta) if meta.is_file() => meta.len(),
            _ => {
                self.tally.skipped += 1;
                return Ok(());
            }
        };
        self.tally.bytes = self.tally.bytes.saturating_add(size);
        if self.tally.bytes > self.limits.bytes {
            return Err(too_big());
        }
        // Opened first, since asking for it borrows the whole of this.
        self.folder(into)?;
        let to = match &self.last {
            Some((_, Some(dir))) => dir,
            _ => self.root,
        };
        match place::clone_or_copy_new(folder, from_name, to, name) {
            Ok(_) => {
                if let Some(mark) = &self.mark {
                    mark.put_on_file(&to.open_file(name)?)?;
                }
                self.tally.files += 1;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => self.tally.skipped += 1,
            Err(error) => return Err(error),
        }
        Ok(())
    }

    /// Makes the links, now that nothing more will be written.
    pub fn finish(&mut self) -> io::Result<()> {
        for (relative, points) in self.links.take().unwrap_or_default() {
            if self.watch.stopped() {
                return Err(gated::cancelled());
            }
            let (into, name) = split(&relative)?;
            // A folder in the way that is itself a link by now is never gone through.
            let made = self
                .folder(into)
                .and_then(|folder| folder.create_link(name, &points));
            if made.is_err() {
                self.tally.skipped += 1;
            }
        }
        Ok(())
    }
}

/// Where a link in a zip points, which the zip keeps as the link's own bytes.
fn points_at(entry: &mut impl Read) -> Option<PathBuf> {
    const LONGEST: u64 = 4096;
    let mut text = String::new();
    entry.take(LONGEST + 1).read_to_string(&mut text).ok()?;
    (text.len() as u64 <= LONGEST).then(|| PathBuf::from(text))
}

pub fn unreadable(error: zip::result::ZipError) -> io::Error {
    use zip::result::ZipError;
    match error {
        ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) => io::Error::new(
            io::ErrorKind::PermissionDenied,
            "it's locked with a password, which Misty can't open",
        ),
        other => io::Error::other(other),
    }
}

pub fn unpack_zip(file: File, into: &mut Unpacker<'_>) -> io::Result<()> {
    into.mark = Mark::of(&file)?;
    let mut zip = ZipArchive::new(file).map_err(io::Error::other)?;
    if zip.len() > into.limits.entries {
        return Err(too_many());
    }
    for index in 0..zip.len() {
        let relative = zip
            .name_for_index(index)
            .and_then(safe_relative)
            .ok_or_else(outside)?;
        if !into.wants(&relative)? {
            continue;
        }
        let mut entry = zip.by_index(index).map_err(unreadable)?;
        if relative.starts_with("__MACOSX") {
            into.pass_over()?;
            continue;
        }
        if entry.is_symlink() {
            match points_at(&mut entry) {
                Some(points) => into.link(&relative, &points)?,
                None => into.skip()?,
            }
            continue;
        }
        if entry.is_dir() {
            into.dir(&relative)?;
        } else {
            let executable = entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0);
            into.file(&relative, &mut entry, executable)?;
        }
    }
    into.finish()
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

pub enum Naming<'a> {
    Exact(&'a str),
    KeepBoth(&'a str),
}

struct Packer<'a> {
    writer: ZipWriter<File>,
    /// Where the archive itself is, which may be in a folder that goes in.
    own: PathBuf,
    who: walk::WalkFor,
    watch: Watch<'a>,
    limits: Limits,
    tally: Tally,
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
        if self.watch.stopped() {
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
            if self.watch.stopped() {
                return Err(gated::cancelled());
            }
            let read = match source.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            self.tally.bytes = self.tally.bytes.saturating_add(read as u64);
            if self.tally.bytes > self.limits.bytes {
                return Err(too_big());
            }
            self.writer.write_all(&buffer[..read])?;
            self.watch.tell(read as u64, name);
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

    fn add(&mut self, source: &Path) -> io::Result<()> {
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
        // A walk passes over what it can't read. The person's zip has everything or isn't made, so
        // what each folder holds is counted against what came by.
        let whole = who == walk::WalkFor::Files;
        let mut owed = if whole {
            gated::dir(source, Access::Read, who)?
                .read_dir()?
                .len()
        } else {
            0
        };
        walk::walk(source, Access::Read, who, &mut |step| {
            if whole {
                owed = owed.saturating_sub(1);
                if step.item.kind == ItemKind::Dir {
                    owed += step
                        .dir
                        .child(&step.item.name, Access::Read)?
                        .read_dir()?
                        .len();
                }
            }
            if step.item.name == ".DS_Store" || step.dir.path().join(&step.item.name) == self.own {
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
        })?;
        if owed > 0 {
            return Err(io::Error::other(
                "Some of what is in it can't be read, so it wasn't compressed.",
            ));
        }
        Ok(())
    }
}

pub fn pack(
    sources: &[PathBuf],
    dir: &CheckedDir,
    naming: Naming<'_>,
    who: walk::WalkFor,
    watch: Watch<'_>,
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
        own: dir.path().join(&name),
        who,
        watch,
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
        crate::files::fs::create_dir_all(&into).expect("folder");
        let root = CheckedDir::open(&into, Access::Write).expect("open");
        let mut unpacker = Unpacker::new(&root, limits);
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
        assert!(!crate::files::fs::exists(parent.join("evil.txt")));
        assert!(crate::files::fs::exists(into.join("ok.txt")));
        let _ = crate::files::fs::remove_dir_all(&parent);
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
        let _ = crate::files::fs::remove_dir_all(&parent);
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
            crate::files::fs::read(into.join("dir/a.txt")).expect("read"),
            b"hello"
        );
        let _ = crate::files::fs::remove_dir_all(&parent);
        let _ = crate::files::fs::remove_dir_all(&parent_ok);
    }
}
