//! `discard_tree` clears a copy Misty won't finish, and `identity` tells later whether an item is
//! still the same one.
use std::{
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use super::checked::{is_held, CheckedDir, Gate, ItemKind};
use super::extras;
use super::walk::WalkFor;
use crate::Access;

/// Clears a copy Misty started and won't finish, read-only folders included. Only ever for a name
/// Misty made up itself, or an item inside one. Such a name is cleared even when its folder isn't
/// open to Misty any more. Answers whether the folder it was in could be looked in: it can't while its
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
pub fn identity_at(parent: &CheckedDir, name: &OsStr) -> io::Result<Option<String>> {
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
