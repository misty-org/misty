//! Explorer preflight shared by Duplicate and Move. Orca's file-stat-signature
//! (298e0587, MIT, Lovecast Inc.) protects one entry. A folder needs its own
//! bounded snapshot since edits to an existing child don't touch its parent.
use super::{
    failure, part, revision, store, workspace_spelling, Access, CheckedDir, Metadata, OsStr, Path,
    PathBuf, CHANGED, INVALID, PROTECTED,
};
use ::files::disk::CheckedFile;
use std::{ffi::OsString, io};

const PRIVATE: &str = "This item may contain secrets. It cannot be copied or moved here.";
const LARGE: &str = "This folder is too large to check safely.";

pub(super) fn sensitive(relative: &Path) -> bool {
    relative
        .iter()
        .any(|name| ::files::secrets::closed_to_agents(Path::new(name)))
}

pub(super) fn within(path: &Path, base: &Path) -> bool {
    // Most Mac checkouts are on case-insensitive APFS volumes.
    store::within(path, base)
        || (cfg!(target_os = "macos")
            && Path::new(&path.to_string_lossy().to_lowercase())
                .starts_with(base.to_string_lossy().to_lowercase()))
}

// A new pathname must not reconstitute a linked folder that disappeared
// outside Misty. Existing parent projects, including the root, remain valid.
pub(super) fn target(path: &Path, links: &[PathBuf]) -> Result<(), String> {
    if links.iter().any(|link| within(link, path)) {
        return Err(PROTECTED.into());
    }
    Ok(())
}

pub(super) fn check_no_git(
    dir: &CheckedDir,
    depth: usize,
    left: &mut usize,
) -> Result<(), String> {
    if depth > 64 || *left == 0 {
        return Err(LARGE.into());
    }
    let items = dir.read_dir().map_err(failure)?;
    if items.len() > *left {
        return Err(LARGE.into());
    }
    for item in items {
        *left -= 1;
        if item.name.eq_ignore_ascii_case(OsStr::new(".git")) {
            return Err(PROTECTED.into());
        }
        let Ok(meta) = dir.metadata(&item.name) else {
            continue;
        };
        if meta.is_dir() && !meta.file_type().is_symlink() {
            if let Ok(sub) = dir.child(&item.name, Access::Read) {
                check_no_git(&sub, depth + 1, left)?;
            }
        }
    }
    Ok(())
}

pub(super) fn directory(
    root: &Path,
    relative: &str,
    links: &[PathBuf],
) -> Result<CheckedDir, String> {
    let mut dir = CheckedDir::open(root, Access::Write).map_err(failure)?;
    if workspace_spelling(dir.path()) != workspace_spelling(root) {
        return Err(INVALID.into());
    }
    if relative.is_empty() {
        return Ok(dir);
    }
    for segment in relative.split('/') {
        let name = part(segment)?;
        if sensitive(Path::new(name)) {
            return Err(PRIVATE.into());
        }
        let path = dir.path().join(name);
        if links
            .iter()
            .any(|link| within(link, root) && !within(root, link) && within(&path, link))
        {
            return Err(PROTECTED.into());
        }
        let meta = dir.metadata(name).map_err(failure)?;
        if !meta.is_dir() {
            return Err(INVALID.into());
        }
        identity(&path, &meta)?;
        dir = dir.child(name, Access::Write).map_err(failure)?;
        match dir.metadata(OsStr::new(".git")) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            _ => return Err(PROTECTED.into()),
        }
    }
    Ok(dir)
}

pub(super) type Identity = (u64, u64);

/// An already-open handle must never be re-identified by reopening its name.
/// This also applies on Windows where stable std metadata lacks the file ID.
pub(super) fn file_identity(file: &CheckedFile) -> Result<Identity, String> {
    let meta = file.metadata().map_err(failure)?;
    if !meta.is_file() || ::files::disk::placeholder(&meta) {
        return Err(INVALID.into());
    }
    #[cfg(unix)]
    {
        unix_identity(&meta)
    }
    #[cfg(windows)]
    {
        handle_identity(file, true)
    }
}

#[cfg(unix)]
fn unix_identity(meta: &Metadata) -> Result<Identity, String> {
    use std::os::unix::fs::MetadataExt;
    if meta.is_file() && meta.nlink() != 1 {
        return Err(INVALID.into());
    }
    Ok((meta.dev(), meta.ino()))
}

#[cfg(windows)]
fn handle_identity(file: &CheckedFile, regular: bool) -> Result<Identity, String> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY,
        FILE_ATTRIBUTE_REPARSE_POINT,
    };
    let mut info = std::mem::MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
    // SAFETY: the handle is open and info points to writable storage.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) } == 0 {
        return Err(CHANGED.into());
    }
    // SAFETY: GetFileInformationByHandle initialized the struct on success.
    let info = unsafe { info.assume_init() };
    if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0) != regular
        || (regular && info.nNumberOfLinks != 1)
    {
        return Err(INVALID.into());
    }
    let id = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    if id == 0 {
        return Err(INVALID.into());
    }
    Ok((u64::from(info.dwVolumeSerialNumber), id))
}

pub(super) fn identity(path: &Path, meta: &Metadata) -> Result<Identity, String> {
    if !(meta.is_dir() || meta.is_file()) || ::files::disk::placeholder(meta) {
        return Err(INVALID.into());
    }
    #[cfg(unix)]
    {
        let _ = path;
        unix_identity(meta)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        };
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(INVALID.into());
        }
        ::files::disk::check_disk_link(path, Access::Read).map_err(failure)?;
        // The file gate's OpenOptions lacks FILE_FLAG_OPEN_REPARSE_POINT.
        // Open *metadata only*, including for directories, after policy check.
        #[allow(clippy::disallowed_types)]
        let file = std::fs::OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .map_err(failure)?;
        handle_identity(&file, meta.is_file())
    }
}

pub(super) struct Snapshot {
    pub name: OsString,
    pub key: Identity,
    pub token: String,
    pub children: Option<Vec<Snapshot>>,
}

impl Snapshot {
    pub fn entry(parent: &CheckedDir, name: &OsStr, meta: &Metadata) -> Result<Self, String> {
        let path = parent.path().join(name);
        Ok(Self {
            name: name.into(),
            key: identity(&path, meta)?,
            token: revision(&path, meta).ok_or(INVALID)?,
            children: meta.is_dir().then(Vec::new),
        })
    }

    pub fn check(&self, parent: &CheckedDir, meta: &Metadata) -> Result<(), String> {
        let path = parent.path().join(&self.name);
        if identity(&path, meta)? != self.key || revision(&path, meta).as_ref() != Some(&self.token)
        {
            return Err(CHANGED.into());
        }
        Ok(())
    }

    pub fn validate(&self, parent: &CheckedDir) -> Result<(), String> {
        if let Some(children) = &self.children {
            let dir = parent.child(&self.name, Access::Write).map_err(failure)?;
            if dir.read_dir().map_err(failure)?.len() != children.len() {
                return Err(CHANGED.into());
            }
            for child in children {
                child.validate(&dir)?;
            }
        }
        self.check(parent, &parent.metadata(&self.name).map_err(failure)?)
    }
}

fn scan(
    parent: &CheckedDir,
    name: &OsStr,
    depth: usize,
    left: &mut usize,
) -> Result<Snapshot, String> {
    if depth > 64 || *left == 0 {
        return Err(LARGE.into());
    }
    *left -= 1;
    let name = part(name.to_str().ok_or(INVALID)?)?;
    if sensitive(Path::new(name)) {
        return Err(PRIVATE.into());
    }
    let meta = parent.metadata(name).map_err(failure)?;
    let mut snap = Snapshot::entry(parent, name, &meta)?;
    if let Some(children) = &mut snap.children {
        let dir = parent.child(name, Access::Write).map_err(failure)?;
        let items = dir.read_dir().map_err(failure)?;
        if items.len() > *left {
            return Err(LARGE.into());
        }
        for item in items {
            if item.name.eq_ignore_ascii_case(OsStr::new(".git")) {
                return Err(PROTECTED.into());
            }
            children.push(scan(&dir, &item.name, depth + 1, left)?);
        }
        snap.check(parent, &parent.metadata(name).map_err(failure)?)?;
    }
    Ok(snap)
}

pub(super) fn snapshot(
    root: &Path,
    parent: &CheckedDir,
    name: &OsStr,
    expected: &str,
    relative: &str,
    links: &[PathBuf],
) -> Result<Snapshot, String> {
    let (folder, leaf) = relative.rsplit_once('/').unwrap_or(("", relative));
    if OsStr::new(leaf) != name || directory(root, folder, links)?.path() != parent.path() {
        return Err(INVALID.into());
    }
    target(&parent.path().join(name), links)?;
    let mut budget = 50_000;
    let snap = scan(parent, name, 0, &mut budget)?;
    if snap.token != expected {
        return Err(CHANGED.into());
    }
    Ok(snap)
}
