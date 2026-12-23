//! A folder as one tar stream: each folder before what is in it, with dates, permissions, and links
//! as links. Anything that can't be sent ends it, because a folder that arrives without some of
//! its files must not look whole.
use std::{
    ffi::OsStr,
    io::{self, Read, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use ::files::{
    disk::{CheckedDir, DirItem, ItemKind},
    secrets::closed_to_agents,
    Access,
};
use tar::{Builder, EntryType, Header};

use crate::files::listing::io_text;

pub(super) const MOST_DEEP: usize = 512;
pub(super) const CREATED: &str = "LIBARCHIVE.creationtime";
pub(super) const MODIFIED: &str = "mtime";
const LONGEST_LINK: usize = 100;

pub(super) struct Shape {
    pub(super) mode: u32,
    pub(super) modified: Option<SystemTime>,
    pub(super) created: Option<SystemTime>,
}

impl Shape {
    fn of_item(item: &DirItem) -> Self {
        Self {
            mode: item.mode,
            modified: item.modified,
            created: item.created,
        }
    }

    pub(super) fn of_meta(meta: &std::fs::Metadata) -> Self {
        #[cfg(unix)]
        let mode = std::os::unix::fs::MetadataExt::mode(meta);
        #[cfg(not(unix))]
        let mode = 0;
        Self {
            mode,
            modified: meta.modified().ok(),
            created: meta.created().ok(),
        }
    }

    fn mode_for(&self, kind: EntryType) -> u32 {
        if cfg!(unix) {
            self.mode & 0o777
        } else if kind == EntryType::Directory {
            0o755
        } else {
            0o644
        }
    }
}

/// Seconds with their fraction, before 1970 with a minus.
pub(super) fn time_text(time: SystemTime) -> String {
    match time.duration_since(UNIX_EPOCH) {
        Ok(since) => format!("{}.{:09}", since.as_secs(), since.subsec_nanos()),
        Err(before) => {
            let before = before.duration();
            format!("-{}.{:09}", before.as_secs(), before.subsec_nanos())
        }
    }
}

pub(super) struct Packer<'a, W: Write> {
    out: Builder<W>,
    for_agent: bool,
    /// Hears how many bytes of which file went by, and says whether to go on.
    moved: &'a dyn Fn(u64, &str) -> bool,
}

struct Counted<'a, R> {
    from: R,
    name: &'a str,
    moved: &'a dyn Fn(u64, &str) -> bool,
}

impl<R: Read> Read for Counted<'_, R> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let read = self.from.read(into)?;
        if !(self.moved)(read as u64, self.name) {
            return Err(io::Error::other("Stopped."));
        }
        Ok(read)
    }
}

fn at(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(
        error.kind(),
        format!("{} couldn't be sent. {}", path.display(), io_text(&error)),
    )
}

impl<'a, W: Write> Packer<'a, W> {
    pub(super) fn new(out: W, for_agent: bool, moved: &'a dyn Fn(u64, &str) -> bool) -> Self {
        Self {
            out: Builder::new(out),
            for_agent,
            moved,
        }
    }

    /// Writes the folder `name` in `parent` under its own name, and gives back what was written to.
    pub(super) fn folder(mut self, parent: &CheckedDir, name: &OsStr) -> io::Result<W> {
        let shape = Shape::of_meta(&parent.metadata(name)?);
        let relative = Path::new(name);
        self.entry(EntryType::Directory, relative, &shape, None, 0, io::empty())?;
        let dir = parent.child(name, Access::Read)?;
        self.inside(&dir, relative, 0)?;
        self.out.into_inner()
    }

    fn entry(
        &mut self,
        kind: EntryType,
        relative: &Path,
        shape: &Shape,
        link: Option<&Path>,
        size: u64,
        data: impl Read,
    ) -> io::Result<()> {
        let mut header = Header::new_gnu();
        header.set_entry_type(kind);
        header.set_mode(shape.mode_for(kind));
        header.set_uid(0);
        header.set_gid(0);
        header.set_size(size);
        let since = |time: SystemTime| time.duration_since(UNIX_EPOCH).ok();
        header.set_mtime(
            shape
                .modified
                .and_then(since)
                .map_or(0, |time| time.as_secs()),
        );
        let mut more: Vec<(&str, Vec<u8>)> = Vec::new();
        if let Some(modified) = shape.modified {
            more.push((MODIFIED, time_text(modified).into_bytes()));
        }
        if let Some(created) = shape.created {
            more.push((CREATED, time_text(created).into_bytes()));
        }
        if let Some(link) = link {
            let target = link.as_os_str().as_encoded_bytes();
            header.set_link_name_literal(&target[..target.len().min(LONGEST_LINK)])?;
            more.push(("linkpath", target.to_vec()));
        }
        self.out
            .append_pax_extensions(more.iter().map(|(key, value)| (*key, value.as_slice())))?;
        self.out.append_data(&mut header, relative, data)
    }

    fn inside(&mut self, dir: &CheckedDir, above: &Path, depth: usize) -> io::Result<()> {
        if depth > MOST_DEEP {
            return Err(io::Error::other("That folder is nested too deeply."));
        }
        let mut items = dir.read_dir().map_err(|error| at(above, error))?;
        items.sort_by(|a, b| a.name.cmp(&b.name));
        for item in items {
            let relative = above.join(&item.name);
            self.item(dir, &item, &relative, depth)
                .map_err(|error| match error.get_ref() {
                    // It already says which one.
                    Some(_) => error,
                    None => at(&relative, error),
                })?;
        }
        Ok(())
    }

    fn item(
        &mut self,
        dir: &CheckedDir,
        item: &DirItem,
        relative: &Path,
        depth: usize,
    ) -> io::Result<()> {
        if self.for_agent && closed_to_agents(relative) {
            return Err(io::Error::other(
                "That folder holds something agents can't have.",
            ));
        }
        let name = item.name.to_string_lossy();
        if !(self.moved)(0, &name) {
            return Err(io::Error::other("Stopped."));
        }
        let shape = Shape::of_item(item);
        match item.kind {
            ItemKind::Dir => {
                let inner = dir
                    .child(&item.name, Access::Read)
                    .map_err(|error| at(relative, error))?;
                self.entry(EntryType::Directory, relative, &shape, None, 0, io::empty())?;
                self.inside(&inner, relative, depth + 1)
            }
            ItemKind::Link => {
                let points = dir
                    .read_link(&item.name)
                    .map_err(|error| at(relative, error))?;
                self.entry(
                    EntryType::Symlink,
                    relative,
                    &shape,
                    Some(&points),
                    0,
                    io::empty(),
                )
            }
            ItemKind::File => {
                let file = dir
                    .open_file(&item.name)
                    .map_err(|error| at(relative, error))?;
                let meta = file.metadata()?;
                let size = meta.len();
                let mut data = Counted {
                    from: file.take(size),
                    name: &name,
                    moved: self.moved,
                };
                // The entry has said how long it is, so one that got shorter can't be sent.
                let mut whole = Whole {
                    from: &mut data,
                    left: size,
                };
                self.entry(
                    EntryType::Regular,
                    relative,
                    &Shape::of_meta(&meta),
                    None,
                    size,
                    &mut whole,
                )
            }
            ItemKind::Other => Err(io::Error::other(format!(
                "{} couldn't be sent. Only files, folders and links can be.",
                relative.display()
            ))),
        }
    }
}

/// Reads exactly `left` bytes, or fails.
pub(super) struct Whole<R> {
    pub(super) from: R,
    pub(super) left: u64,
}

pub(super) const CHANGED: &str = "It changed while it was being sent. Try again.";

impl<R: Read> Read for Whole<R> {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 || into.is_empty() {
            return Ok(0);
        }
        let most = into
            .len()
            .min(usize::try_from(self.left).unwrap_or(usize::MAX));
        let read = self.from.read(&mut into[..most])?;
        if read == 0 {
            return Err(io::Error::other(CHANGED));
        }
        self.left -= read as u64;
        Ok(read)
    }
}
