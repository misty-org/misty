//! Every disk call for a project's files. An app that keeps its own list of allowed places
//! installs a gate, and each call asks it first.

use std::fs::{self, File, Metadata, Permissions, ReadDir};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// What a call is about to do with a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    Read,
    Write,
    /// The entry itself, not what a link points at.
    ReadEntry,
    WriteEntry,
}

type Gate = fn(&Path, Use) -> io::Result<()>;

static GATE: OnceLock<Gate> = OnceLock::new();

/// Asks `gate` before every call from now on. The first one stays.
pub fn set_gate(gate: Gate) {
    let _ = GATE.set(gate);
}

fn ask(path: &Path, what: Use) -> io::Result<()> {
    GATE.get().map_or(Ok(()), |gate| gate(path, what))
}

/// While it lives, checked folders below a project open too.
pub(crate) struct Opened(Option<PathBuf>);

/// Opens a project its caller has already checked to the file gate, unless the app has a gate of
/// its own to ask. Hold `SAVES`, so no other change ends it early.
pub(crate) fn open_checked(root: &Path) -> Opened {
    if GATE.get().is_some() {
        return Opened(None);
    }
    crate::files::allow_linked_folder(root);
    Opened(Some(root.to_owned()))
}

impl Drop for Opened {
    fn drop(&mut self) {
        if let Some(root) = &self.0 {
            crate::files::revoke_linked_folder(root);
        }
    }
}

/// Whether a folder may be read, for work that reads it another way.
pub(crate) fn check_read(path: &Path) -> io::Result<()> {
    ask(path, Use::Read)
}

pub(crate) fn metadata(path: impl AsRef<Path>) -> io::Result<Metadata> {
    ask(path.as_ref(), Use::Read)?;
    fs::metadata(path)
}

pub(crate) fn symlink_metadata(path: impl AsRef<Path>) -> io::Result<Metadata> {
    ask(path.as_ref(), Use::ReadEntry)?;
    fs::symlink_metadata(path)
}

pub(crate) fn exists(path: impl AsRef<Path>) -> bool {
    metadata(path).is_ok()
}

pub(crate) fn canonicalize(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    ask(path.as_ref(), Use::Read)?;
    fs::canonicalize(path)
}

pub(crate) fn read(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    ask(path.as_ref(), Use::Read)?;
    fs::read(path)
}

pub(crate) fn read_to_string(path: impl AsRef<Path>) -> io::Result<String> {
    ask(path.as_ref(), Use::Read)?;
    fs::read_to_string(path)
}

pub(crate) fn read_dir(path: impl AsRef<Path>) -> io::Result<ReadDir> {
    ask(path.as_ref(), Use::Read)?;
    fs::read_dir(path)
}

pub(crate) fn open(path: impl AsRef<Path>) -> io::Result<File> {
    ask(path.as_ref(), Use::Read)?;
    File::open(path)
}

/// Makes a file only this person can read. Fails when something is there already.
pub(crate) fn create_private(path: impl AsRef<Path>) -> io::Result<File> {
    ask(path.as_ref(), Use::Write)?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

pub(crate) fn write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    ask(path.as_ref(), Use::Write)?;
    fs::write(path, bytes)
}

pub(crate) fn create_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
    ask(path.as_ref(), Use::Write)?;
    fs::create_dir_all(path)
}

pub(crate) fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    ask(from.as_ref(), Use::WriteEntry)?;
    ask(to.as_ref(), Use::WriteEntry)?;
    fs::rename(from, to)
}

pub(crate) fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
    ask(path.as_ref(), Use::WriteEntry)?;
    fs::remove_file(path)
}

pub(crate) fn remove_dir_all(path: impl AsRef<Path>) -> io::Result<()> {
    ask(path.as_ref(), Use::WriteEntry)?;
    fs::remove_dir_all(path)
}

pub(crate) fn set_permissions(path: impl AsRef<Path>, to: Permissions) -> io::Result<()> {
    ask(path.as_ref(), Use::Write)?;
    fs::set_permissions(path, to)
}
