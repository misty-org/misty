//! What makes a copy safe to rely on. `flush_tree` puts it on the drive, `check_copy` compares it
//! with its original, `remove_checked` takes away only what was compared, `discard_tree` clears an
//! unfinished copy, and a `Stamp` tells later whether an item is still the one Misty left.
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    hash::{Hash, Hasher},
    io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use super::checked::{is_held, CheckedDir, Gate, ItemKind};
use super::place::{cancelled, same_start};
use super::walk::{another_drive, walk, WalkFlow, WalkFor};
use super::{extras, sys};
use crate::files::Access;

const NO_MATCH: &str = "The copy didn't match the original, so the original was kept.";
const EXTRAS_LOST: &str =
    "Not everything kept with it, such as tags, fitted on the other drive, so the original was kept.";
const CHANGED: &str = "It changed while it was being moved, so the original was kept.";
const JUNK: &str = ".DS_Store";

/// Writes a whole copy out to its drive, so losing power right after can't take it.
pub fn flush_tree(path: &Path, who: WalkFor, goes_on: &mut dyn FnMut() -> bool) -> io::Result<()> {
    let (parent, name) = CheckedDir::open_parent(path, Access::Read, who.gate())?;
    match parent.stat_at(&name)?.kind {
        ItemKind::File => sys::sync_file(&parent.open_file(&name)?)?,
        ItemKind::Dir => flush_dir(&parent.child(&name, Access::Read)?, goes_on)?,
        ItemKind::Link | ItemKind::Other => {}
    }
    parent.sys().sync()?;
    sys::sync_drive(parent.sys())
}

/// Writes out a folder's own list of names, after an item in it was given its final one.
pub fn flush_folder(dir: &CheckedDir) -> io::Result<()> {
    dir.sys().sync()?;
    sys::sync_drive(dir.sys())
}

fn flush_dir(dir: &CheckedDir, goes_on: &mut dyn FnMut() -> bool) -> io::Result<()> {
    for item in dir.read_dir()? {
        if !goes_on() {
            return Err(cancelled());
        }
        match item.kind {
            ItemKind::File => sys::sync_file(&dir.open_file(&item.name)?)?,
            ItemKind::Dir => flush_dir(&dir.child(&item.name, Access::Read)?, goes_on)?,
            ItemKind::Link | ItemKind::Other => {}
        }
    }
    dir.sys().sync()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Seen {
    dir: bool,
    dev: u64,
    ino: u64,
    len: u64,
    modified: Option<SystemTime>,
}

impl Seen {
    fn of(stat: &sys::Stat) -> Self {
        let dir = stat.kind == ItemKind::Dir;
        Self {
            dir,
            dev: stat.dev,
            ino: stat.ino,
            len: if dir { 0 } else { stat.len },
            modified: if dir { None } else { stat.modified },
        }
    }
}

/// Everything in an original that its copy was found to hold too.
#[derive(Debug, Default)]
pub struct Checked {
    seen: HashMap<PathBuf, Seen>,
}

/// Compares a copy with its original item by item: every name, kind, link and byte, and in the
/// person's own Files the extended attributes too, which a copy there keeps. Anything missing or
/// different is an error, and so is anything that changed while it was read.
pub fn check_copy(
    original: &Path,
    copy: &Path,
    who: WalkFor,
    goes_on: &mut dyn FnMut() -> bool,
) -> io::Result<Checked> {
    let (from, from_name) = CheckedDir::open_parent(original, Access::Read, who.gate())?;
    let (to, to_name) = CheckedDir::open_parent(copy, Access::Read, who.gate())?;
    let mut checked = Checked::default();
    check_item(
        (&from, &from_name),
        (&to, &to_name),
        PathBuf::new(),
        &mut checked,
        goes_on,
    )?;
    Ok(checked)
}

fn check_item(
    (from, from_name): (&CheckedDir, &OsStr),
    (to, to_name): (&CheckedDir, &OsStr),
    relative: PathBuf,
    checked: &mut Checked,
    goes_on: &mut dyn FnMut() -> bool,
) -> io::Result<()> {
    if !goes_on() {
        return Err(cancelled());
    }
    let no_match = || io::Error::other(NO_MATCH);
    let before = from.stat_at(from_name)?;
    let there = match to.stat_at(to_name) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(no_match()),
        other => other?,
    };
    if before.kind != there.kind {
        return Err(no_match());
    }
    match before.kind {
        ItemKind::File => {
            let (mut original, mut copy) = (from.open_file(from_name)?, to.open_file(to_name)?);
            let same = before.len == there.len && same_start(&mut original, &mut copy, goes_on)?;
            if !same {
                return Err(no_match());
            }
            if from.gate() == Gate::Files && !extras::file_kept(&original, &copy)? {
                return Err(io::Error::other(EXTRAS_LOST));
            }
        }
        ItemKind::Link => {
            if from.read_link(from_name)? != to.read_link(to_name)? {
                return Err(no_match());
            }
        }
        ItemKind::Dir => {
            let (inner, made) = (
                from.child(from_name, Access::Read)?,
                to.child(to_name, Access::Read)?,
            );
            for item in inner.read_dir()? {
                check_item(
                    (&inner, &item.name),
                    (&made, &item.name),
                    relative.join(&item.name),
                    checked,
                    goes_on,
                )?;
            }
            if from.gate() == Gate::Files && !extras::dir_kept(&inner, &made)? {
                return Err(io::Error::other(EXTRAS_LOST));
            }
        }
        ItemKind::Other => return Err(no_match()),
    }
    let after = from.stat_at(from_name)?;
    if Seen::of(&after) != Seen::of(&before) {
        return Err(io::Error::other(CHANGED));
    }
    checked.seen.insert(relative, Seen::of(&before));
    Ok(())
}

/// What `remove_checked` did with an original.
#[derive(Debug, Default)]
pub struct Removed {
    pub removed: u64,
    /// What is still there, and why.
    pub left: Vec<(PathBuf, String)>,
}

/// Removes an original, but only what `check_copy` found in its copy and only while it is still
/// what it was then. Anything added or changed since stays where it is, and all of it does when
/// another drive is mounted inside.
pub fn remove_checked(original: &Path, who: WalkFor, checked: &Checked) -> io::Result<Removed> {
    let (parent, name) = CheckedDir::open_parent(original, Access::Write, who.gate())?;
    parent.admit_child(&name, Access::Write)?;
    let mut done = Removed::default();
    let drive = checked.seen.get(Path::new("")).map(|seen| seen.dev);
    if let Some((inside, _)) = checked
        .seen
        .iter()
        .filter(|(_, seen)| Some(seen.dev) != drive)
        .min_by_key(|(inside, _)| inside.components().count())
    {
        let why = another_drive(inside.file_name().unwrap_or_default());
        done.left.push((parent.path().join(&name), why.to_string()));
        return Ok(done);
    }
    remove_item(&parent, &name, &PathBuf::new(), checked, &mut done);
    Ok(done)
}

fn remove_item(
    parent: &CheckedDir,
    name: &OsStr,
    relative: &Path,
    checked: &Checked,
    done: &mut Removed,
) {
    let path = parent.path().join(name);
    let stat = match parent.stat_at(name) {
        Ok(stat) => stat,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return,
        Err(error) => return done.left.push((path, error.to_string())),
    };
    if checked.seen.get(relative) != Some(&Seen::of(&stat)) {
        return done.left.push((path, CHANGED.to_owned()));
    }
    if stat.kind != ItemKind::Dir {
        return match parent.remove_file(name) {
            Ok(()) => done.removed += 1,
            Err(error) => done.left.push((path, error.to_string())),
        };
    }
    let left = done.left.len();
    let inside = parent
        .child(name, Access::Write)
        .and_then(|dir| dir.read_dir().map(|items| (dir, items)));
    match inside {
        Ok((dir, items)) => {
            for item in items {
                remove_item(&dir, &item.name, &relative.join(&item.name), checked, done);
            }
        }
        Err(error) => return done.left.push((path, error.to_string())),
    }
    if done.left.len() > left {
        return;
    }
    match parent.remove_dir(name) {
        Ok(()) => done.removed += 1,
        Err(error) => done.left.push((path, error.to_string())),
    }
}

/// Clears a copy Misty started and won't finish, read-only folders included. Only ever for a name
/// Misty made up itself, or an item inside one. Such a name is cleared even when Files has been
/// turned off since. Answers whether the folder it was in could be looked in: it can't while its
/// drive is away.
pub fn discard_tree(path: &Path, who: WalkFor) -> io::Result<bool> {
    let gate = match path.file_name() {
        Some(name) if who == WalkFor::Files && is_held(name) => Gate::Held,
        _ => who.gate(),
    };
    let (parent, name) = match CheckedDir::open_parent(path, Access::Write, gate) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        other => other?,
    };
    discard_named(&parent, &name).map(|()| true)
}

pub(crate) fn discard_named(parent: &CheckedDir, name: &OsStr) -> io::Result<()> {
    parent.admit_child(name, Access::Write)?;
    let stat = match parent.stat_at(name) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        other => other?,
    };
    // The copy has the original's access rules, and those may keep it from being deleted.
    if stat.kind != ItemKind::Link {
        extras::clear_rules_at(parent, name);
    }
    if stat.kind != ItemKind::Dir {
        return parent.remove_file(name);
    }
    let dir = parent.child(name, Access::Write)?;
    dir.sys().set_mode(0o700)?;
    for item in dir.read_dir()? {
        discard_named(&dir, &item.name)?;
    }
    parent.remove_dir(name)
}

/// What an item was when Misty last touched it. A file that was edited, or a name that now belongs
/// to something else, no longer matches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    seen: Seen,
    /// Every name, length and date inside a folder; none when only the folder itself counts.
    inside: Option<u64>,
}

/// `inside` also notes a folder's contents, for a folder Misty may later put in the Trash.
pub fn stamp(path: &Path, who: WalkFor, inside: bool) -> io::Result<Stamp> {
    let (parent, name) = CheckedDir::open_parent(path, Access::Read, who.gate())?;
    let stat = parent.stat_at(&name)?;
    let seen = Seen::of(&stat);
    Ok(Stamp {
        seen,
        inside: (inside && seen.dir)
            .then(|| contents_of(path, who))
            .transpose()?,
    })
}

type Inside = (PathBuf, u8, u64, Option<SystemTime>, OsString);

fn contents_of(path: &Path, who: WalkFor) -> io::Result<u64> {
    let mut found: Vec<Inside> = Vec::new();
    walk(path, Access::Read, who, &mut |step| {
        if step.item.name != JUNK {
            let dir = step.item.kind == ItemKind::Dir;
            let points = match step.item.kind {
                ItemKind::Link => step.dir.read_link(&step.item.name)?.into_os_string(),
                _ => OsString::new(),
            };
            found.push((
                step.relative.to_path_buf(),
                step.item.kind as u8,
                if dir { 0 } else { step.item.len },
                step.item.modified.filter(|_| !dir),
                points,
            ));
        }
        Ok(WalkFlow::Continue)
    })?;
    found.sort();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    found.hash(&mut hasher);
    Ok(hasher.finish())
}

/// A name for one item that stays the same when it is moved or renamed on its drive, and that a
/// later item at the same place doesn't have. None where the system has nothing like it.
pub fn identity(path: &Path, who: WalkFor) -> io::Result<Option<String>> {
    let (parent, name) = CheckedDir::open_parent(path, Access::Read, who.gate())?;
    identity_at(&parent, &name)
}

/// Where the folder that was at `was` is now, when it was renamed or moved on its drive. Only macOS
/// can ask a drive for an item by its number. Those two questions go to the system itself, as the
/// gate knows no such path. What comes back is checked at the gate, by `identity`.
#[allow(
    clippy::disallowed_methods,
    reason = "asks for an item by its number, and only for where it is"
)]
pub fn moved_from(was: &Path, wanted: &str, who: WalkFor) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::MetadataExt;
        let number = wanted.split(':').next()?.parse::<u64>().ok()?;
        let drive = was
            .ancestors()
            .find_map(|dir| std::fs::metadata(dir).ok())?
            .dev();
        let file = std::fs::File::open(format!("/.vol/{drive}/{number}")).ok()?;
        let now = super::sys::file_path(&file).ok()??;
        (now != was && identity(&now, who).ok()?.as_deref() == Some(wanted)).then_some(now)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (was, wanted, who);
        None
    }
}

/// `identity` for an item of a folder that is open already.
pub fn identity_at(parent: &CheckedDir, name: &std::ffi::OsStr) -> io::Result<Option<String>> {
    let stat = parent.stat_at(name)?;
    if stat.ino == 0 {
        return Ok(None);
    }
    let made = stat
        .created
        .and_then(|created| created.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos());
    Ok(Some(format!("{}:{made}", stat.ino)))
}

#[cfg(all(test, unix))]
#[path = "settle_tests.rs"]
mod settle_tests;
