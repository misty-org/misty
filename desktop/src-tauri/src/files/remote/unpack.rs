//! Puts a folder that arrives as a tar stream on the disk, under a hidden name. The stream is not
//! trusted: every entry has to be inside a folder the stream itself has just made here, under the
//! exact name it made it with, so nothing in it can name a place outside, go through a link, or
//! change something that was there before.
use std::{
    ffi::{OsStr, OsString},
    fs::FileTimes,
    io::{self, Read, Write},
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use ::files::{
    disk::{Attributes, CheckedDir},
    secrets::closed_to_agents,
    Access,
};
use tar::{Archive, Entry, EntryType};

use super::pack::{Shape, CREATED, MODIFIED, MOST_DEEP};
use crate::files::agent_authorize::protected;

const OUTSIDE: &str = "What came has a name that leads out of its folder, so it wasn't kept.";
const ODD: &str =
    "What came holds something that isn't a file, a folder or a link, so it wasn't kept.";
const DISORDER: &str = "What came isn't a folder Misty can read.";
const SAME_NAME: &str = "This disk can't tell its name from another one in the same folder.";
const CLOSED: &str = "Agents can't put that in a folder.";
const BUFFER: usize = 256 * 1024;

fn refused(why: &str) -> io::Error {
    io::Error::other(why.to_owned())
}

#[cfg(unix)]
fn name_of(bytes: &[u8]) -> io::Result<OsString> {
    use std::os::unix::ffi::OsStrExt;
    Ok(OsStr::from_bytes(bytes).to_owned())
}

#[cfg(windows)]
fn name_of(bytes: &[u8]) -> io::Result<OsString> {
    let name = std::str::from_utf8(bytes).map_err(|_| refused(DISORDER))?;
    let stem = name.split('.').next().unwrap_or("").trim().to_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    let odd = name
        .chars()
        .any(|c| c.is_control() || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*'));
    if device || odd || name.ends_with(['.', ' ']) {
        return Err(refused(&format!("{name}: Windows can't use that name.")));
    }
    Ok(name.into())
}

/// The names in an entry's path, each a plain one.
fn names(path: &[u8]) -> io::Result<Vec<OsString>> {
    let path = path.strip_suffix(b"/").unwrap_or(path);
    let names: Vec<&[u8]> = path.split(|byte| *byte == b'/').collect();
    if names.len() > MOST_DEEP + 1 {
        return Err(refused("That folder is nested too deeply."));
    }
    names
        .into_iter()
        .map(|name| {
            if matches!(name, b"" | b"." | b"..") || name.contains(&0) {
                return Err(refused(OUTSIDE));
            }
            name_of(name)
        })
        .collect()
}

pub(super) fn time_of(text: &str) -> Option<SystemTime> {
    let (before, text) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, part) = text.split_once('.').unwrap_or((text, ""));
    if !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let nanos: u32 = format!("{:0<9}", &part[..part.len().min(9)]).parse().ok()?;
    let since = Duration::new(whole.parse().ok()?, nanos);
    if before {
        UNIX_EPOCH.checked_sub(since)
    } else {
        UNIX_EPOCH.checked_add(since)
    }
}

fn shape_of<R: Read>(entry: &mut Entry<'_, R>) -> io::Result<Shape> {
    let mode = entry.header().mode()?;
    let seconds = entry.header().mtime()?;
    let mut shape = Shape {
        mode: mode & 0o777,
        modified: UNIX_EPOCH.checked_add(Duration::from_secs(seconds)),
        created: None,
    };
    if let Some(more) = entry.pax_extensions()? {
        for one in more {
            let one = one?;
            let time = || one.value().ok().and_then(time_of);
            match one.key() {
                Ok(MODIFIED) => shape.modified = time().or(shape.modified),
                Ok(CREATED) => shape.created = time(),
                _ => {}
            }
        }
    }
    Ok(shape)
}

pub(super) fn times(shape: &Shape) -> FileTimes {
    let mut times = FileTimes::new();
    if let Some(modified) = shape.modified {
        times = times.set_modified(modified);
    }
    #[cfg(target_os = "macos")]
    if let Some(created) = shape.created {
        times = std::os::darwin::fs::FileTimesExt::set_created(times, created);
    }
    #[cfg(windows)]
    if let Some(created) = shape.created {
        times = std::os::windows::fs::FileTimesExt::set_created(times, created);
    }
    times
}

struct Level {
    name: OsString,
    dir: CheckedDir,
    shape: Shape,
}

pub(super) struct Unpacker<'a> {
    pub(super) target: &'a CheckedDir,
    pub(super) held: &'a OsStr,
    pub(super) for_agent: bool,
    /// Hears how many bytes of which file were written, and says whether to go on.
    pub(super) moved: &'a dyn Fn(u64, &str) -> io::Result<()>,
}

impl Unpacker<'_> {
    /// Unpacks all of it, and gives back the rest of what was read from.
    pub(super) fn run<R: Read>(&self, from: R) -> io::Result<R> {
        let mut archive = Archive::new(from);
        let mut open: Vec<Level> = Vec::new();
        let mut begun = false;
        for entry in archive.entries()? {
            let mut entry = entry?;
            let kind = entry.header().entry_type();
            let mut path = names(&entry.path_bytes())?;
            let name = path.pop().ok_or_else(|| refused(DISORDER))?;
            if !begun {
                if !path.is_empty() || kind != EntryType::Directory {
                    return Err(refused(DISORDER));
                }
                begun = true;
                self.target.create_dir(self.held)?;
                // No one else looks into it while it isn't whole.
                self.set(self.target, self.held, 0o700, None);
                open.push(Level {
                    name,
                    dir: self.target.child(self.held, Access::Write)?,
                    shape: shape_of(&mut entry)?,
                });
                continue;
            }
            let same = path
                .iter()
                .zip(&open)
                .all(|(asked, made)| *asked == made.name);
            if path.is_empty() || path.len() > open.len() || !same {
                return Err(refused(DISORDER));
            }
            while open.len() > path.len() {
                self.close(&mut open);
            }
            path.push(name);
            let relative: PathBuf = path.iter().skip(1).collect();
            if self.for_agent && (closed_to_agents(&relative) || protected(&relative).is_some()) {
                return Err(refused(CLOSED));
            }
            let (Some(name), Some(level)) = (path.pop(), open.last()) else {
                return Err(refused(DISORDER));
            };
            if let Some(inner) = self.make(&level.dir, name, kind, &mut entry)? {
                open.push(inner);
            }
        }
        if !begun {
            return Err(refused(DISORDER));
        }
        while !open.is_empty() {
            self.close(&mut open);
        }
        Ok(archive.into_inner())
    }

    fn make<R: Read>(
        &self,
        dir: &CheckedDir,
        name: OsString,
        kind: EntryType,
        entry: &mut Entry<'_, R>,
    ) -> io::Result<Option<Level>> {
        let shown = name.to_string_lossy().into_owned();
        let clash = |error: io::Error| match error.kind() {
            io::ErrorKind::AlreadyExists => refused(&format!("{shown}: {SAME_NAME}")),
            _ => error,
        };
        (self.moved)(0, &shown)?;
        match kind {
            EntryType::Directory => {
                dir.create_dir(&name).map_err(clash)?;
                let shape = shape_of(entry)?;
                Ok(Some(Level {
                    dir: dir.child(&name, Access::Write)?,
                    name,
                    shape,
                }))
            }
            EntryType::Symlink => {
                let points = entry
                    .link_name()?
                    .filter(|points| !points.as_os_str().is_empty())
                    .ok_or_else(|| refused(DISORDER))?
                    .into_owned();
                dir.create_link(&name, &points).map_err(clash)?;
                Ok(None)
            }
            EntryType::Regular => {
                let shape = shape_of(entry)?;
                let size = entry.size();
                let mut file = dir.create_file(&name).map_err(clash)?;
                let mut buffer =
                    vec![0u8; BUFFER.min(usize::try_from(size).unwrap_or(BUFFER)).max(1)];
                let mut written = 0u64;
                loop {
                    let read = entry.read(&mut buffer)?;
                    if read == 0 {
                        break;
                    }
                    file.write_all(&buffer[..read])?;
                    written += read as u64;
                    (self.moved)(read as u64, &shown)?;
                }
                if written != size {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = file.set_permissions(std::fs::Permissions::from_mode(shape.mode));
                }
                let _ = file.set_times(times(&shape));
                Ok(None)
            }
            _ => Err(refused(ODD)),
        }
    }

    /// Gives a folder its permissions and date, now that nothing more goes into it.
    fn close(&self, open: &mut Vec<Level>) {
        let Some(done) = open.pop() else { return };
        let (parent, name) = match open.last() {
            Some(above) => (&above.dir, done.name.as_os_str()),
            None => (self.target, self.held),
        };
        self.set(parent, name, done.shape.mode, done.shape.modified);
    }

    /// Some disks keep no permissions, which is no reason to give up the files.
    fn set(&self, parent: &CheckedDir, name: &OsStr, mode: u32, modified: Option<SystemTime>) {
        let _ = parent.set_attributes(
            name,
            &Attributes {
                mode: Some(mode),
                modified,
                hidden: None,
            },
        );
    }
}
