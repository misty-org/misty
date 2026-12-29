use std::{
    ffi::{OsStr, OsString},
    fs::{File, Metadata},
    io,
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

use super::{agent_rule, closed, closed_places, files_allowed, owned_by_person, same_place, sys};
use crate::files::{paths::normalize_asked, real_path, secrets, Access, POLICY};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ItemKind {
    File,
    Dir,
    Link,
    Other,
}

#[derive(Clone, Debug)]
pub struct DirItem {
    pub name: OsString,
    pub kind: ItemKind,
    pub len: u64,
    pub modified: Option<SystemTime>,
    pub created: Option<SystemTime>,
    pub mode: u32,
    pub ino: u64,
    pub dev: u64,
    pub flags: u32,
}

impl DirItem {
    fn from_stat(name: OsString, stat: sys::Stat) -> Self {
        Self {
            name,
            kind: stat.kind,
            len: stat.len,
            modified: stat.modified,
            created: stat.created,
            mode: stat.mode,
            ino: stat.ino,
            dev: stat.dev,
            flags: stat.flags,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Gate {
    Person,
    /// The person's Files windows: the whole computer once they allow it, else what `Person` opens.
    Files,
    Agent,
    App,
    /// Taking back what Misty itself put in the Trash: the person's own system Trash folders, and
    /// what `Person` opens.
    Trash,
    /// Clearing what Misty left half made: names only it makes up (`is_held`), wherever they are,
    /// and what `Files` opens. Files may be off again by the time there is something to clear.
    Held,
}

/// Whether a name is one Misty gives an item it is still making.
pub fn is_held(name: &OsStr) -> bool {
    name.to_str()
        .and_then(|name| name.strip_prefix(".misty-")?.strip_suffix(".part"))
        .is_some_and(|made| {
            made.len() >= 32 && made.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
        })
}

/// Whether a place is in a Trash folder of the person's own, on this computer's drive or another.
fn in_own_trash(real: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        if dirs::home_dir().is_some_and(|home| super::under(real, &home.join(".Trash"))) {
            return true;
        }
        // SAFETY: getuid has no preconditions and can't fail.
        let me = unsafe { libc::getuid() }.to_string();
        let mut parts = real.components().skip(1).map(|part| part.as_os_str());
        parts.next().is_some_and(|part| part == "Volumes")
            && parts.next().is_some()
            && parts.next().is_some_and(|part| part == ".Trashes")
            && parts.next().is_some_and(|part| part == me.as_str())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = real;
        false
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Verdict {
    Open,
    Closed(&'static str),
}

const NOT_ALLOWED: &str = "Misty doesn't have access to this location.";
const AGENT_SECRET: &str = "Agents can't open secrets or keys.";
const MOVED: &str = "That folder moved while Misty was opening it.";
const LINKED: &str = "Links aren't followed here.";
#[cfg(unix)]
const NOT_YOURS: &str = "That folder belongs to another user of this device.";

pub(crate) fn policy_allows(real: &Path, access: Access) -> bool {
    POLICY
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .allows(real, access)
}

impl Gate {
    pub(crate) fn verdict(self, real: &Path, access: Access) -> Verdict {
        match self {
            Gate::App => {
                if policy_allows(real, access) {
                    Verdict::Open
                } else {
                    Verdict::Closed(NOT_ALLOWED)
                }
            }
            Gate::Person => {
                if let Some(why) = closed_places().why(real, access) {
                    return Verdict::Closed(why);
                }
                if policy_allows(real, access) {
                    Verdict::Open
                } else {
                    Verdict::Closed(NOT_ALLOWED)
                }
            }
            Gate::Files => {
                if let Some(why) = closed_places().why(real, access) {
                    return Verdict::Closed(why);
                }
                if files_allowed() || policy_allows(real, access) {
                    Verdict::Open
                } else {
                    Verdict::Closed(NOT_ALLOWED)
                }
            }
            Gate::Trash => {
                if let Some(why) = closed_places().why(real, access) {
                    return Verdict::Closed(why);
                }
                if in_own_trash(real) || policy_allows(real, access) {
                    Verdict::Open
                } else {
                    Verdict::Closed(NOT_ALLOWED)
                }
            }
            Gate::Held => {
                let held = real.components().any(|part| is_held(part.as_os_str()));
                match (held, closed_places().why(real, access)) {
                    (_, Some(why)) => Verdict::Closed(why),
                    (true, None) => Verdict::Open,
                    (false, None) => Gate::Files.verdict(real, access),
                }
            }
            Gate::Agent => {
                if let Some(why) = closed_places().why(real, access) {
                    return Verdict::Closed(why);
                }
                if secrets::closed_to_agents(real) {
                    return Verdict::Closed(AGENT_SECRET);
                }
                match agent_rule::shut(real, access) {
                    Some(why) => Verdict::Closed(why),
                    None => Verdict::Open,
                }
            }
        }
    }

    pub(crate) fn skips_secret(self, name: &OsStr) -> bool {
        match self {
            Gate::Person => name.to_str().is_some_and(|name| {
                secrets::is_secret_file(name) || secrets::is_secret_folder(name)
            }),
            Gate::Agent => name
                .to_str()
                .is_some_and(|name| secrets::closed_to_agents(Path::new(name))),
            Gate::Files | Gate::App | Gate::Trash | Gate::Held => false,
        }
    }

    pub(crate) fn admit(self, shown: &Path, real: &Path, access: Access) -> io::Result<()> {
        match self.verdict(real, access) {
            Verdict::Open => Ok(()),
            Verdict::Closed(why) => Err(closed(shown, why)),
        }
    }
}

fn opened(shown: &Path, error: io::Error) -> io::Error {
    if sys::link_error(&error) {
        closed(shown, LINKED)
    } else {
        error
    }
}

fn valid_name(name: &OsStr) -> io::Result<()> {
    let mut parts = Path::new(name).components();
    let single = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(part)), None) if part == name
    );
    if single {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "That name can't be used.",
        ))
    }
}

pub type CheckedFile = std::fs::File;

#[derive(Debug)]
pub struct CheckedDir {
    dir: sys::Dir,
    real: PathBuf,
    gate: Gate,
}

impl CheckedDir {
    pub fn open(path: &Path, access: Access) -> io::Result<CheckedDir> {
        Self::open_with(path, access, Gate::Person)
    }

    pub fn open_for_files(path: &Path, access: Access) -> io::Result<CheckedDir> {
        Self::open_with(path, access, Gate::Files)
    }

    pub fn open_in_trash(path: &Path, access: Access) -> io::Result<CheckedDir> {
        Self::open_with(path, access, Gate::Trash)
    }

    pub fn open_for_agent(path: &Path, access: Access) -> io::Result<CheckedDir> {
        Self::open_with(path, access, Gate::Agent)
    }

    /// The folder an item is in, for that item alone: the folder itself may be closed to the agent.
    pub fn open_parent_for_agent(
        path: &Path,
        access: Access,
    ) -> io::Result<(CheckedDir, OsString)> {
        Self::open_parent(path, access, Gate::Agent)
    }

    pub(crate) fn open_with(path: &Path, access: Access, gate: Gate) -> io::Result<CheckedDir> {
        let asked = normalize_asked(path)?;
        let real = real_path::resolve(&asked)?;
        gate.admit(&asked, &real, access)?;
        if gate == Gate::Agent && access == Access::Write {
            owned_by_person(&real)?;
        }
        let dir = sys::Dir::open_real(&real).map_err(|error| opened(&asked, error))?;
        let handle = CheckedDir { dir, real, gate };
        handle.verify(&asked, Some(access))?;
        Ok(handle)
    }

    pub(crate) fn open_parent(
        path: &Path,
        access: Access,
        gate: Gate,
    ) -> io::Result<(CheckedDir, OsString)> {
        let asked = normalize_asked(path)?;
        let (Some(parent), Some(name)) = (asked.parent(), asked.file_name()) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "A whole drive can't be used here.",
            ));
        };
        let real = real_path::resolve(parent)?;
        let dir = sys::Dir::open_real(&real).map_err(|error| opened(&asked, error))?;
        let handle = CheckedDir { dir, real, gate };
        handle.verify(&asked, None)?;
        let child = handle.admit_child(name, access)?;
        if gate == Gate::Agent && access == Access::Write {
            owned_by_person(&child)?;
        }
        Ok((handle, name.to_owned()))
    }

    fn verify(&self, shown: &Path, access: Option<Access>) -> io::Result<()> {
        let Some(seen) = self.dir.path()? else {
            return Ok(());
        };
        if seen == self.real {
            return Ok(());
        }
        if !same_place(&seen, &self.real) {
            return Err(closed(shown, MOVED));
        }
        match access {
            Some(access) => self.gate.admit(shown, &seen, access),
            None => Ok(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.real
    }

    pub(crate) fn gate(&self) -> Gate {
        self.gate
    }

    pub(crate) fn sys(&self) -> &sys::Dir {
        &self.dir
    }

    pub(crate) fn admit_child(&self, name: &OsStr, access: Access) -> io::Result<PathBuf> {
        valid_name(name)?;
        let real = self.real.join(name);
        self.gate.admit(&real, &real, access)?;
        Ok(real)
    }

    pub(crate) fn stat_at(&self, name: &OsStr) -> io::Result<sys::Stat> {
        valid_name(name)?;
        self.dir.stat_at(name)
    }

    pub fn child(&self, name: &OsStr, access: Access) -> io::Result<CheckedDir> {
        let real = self.admit_child(name, access)?;
        let dir = self.dir.open_dir(name).map_err(|error| {
            let link = self
                .dir
                .stat_at(name)
                .is_ok_and(|stat| stat.kind == ItemKind::Link);
            if link {
                closed(&real, LINKED)
            } else {
                opened(&real, error)
            }
        })?;
        #[cfg(unix)]
        if self.gate == Gate::Agent && access == Access::Write {
            // SAFETY: getuid has no preconditions and can't fail.
            let me = unsafe { libc::getuid() };
            if dir.stat()?.uid != me {
                return Err(closed(&real, NOT_YOURS));
            }
        }
        let child = CheckedDir {
            dir,
            real,
            gate: self.gate,
        };
        child.verify(&child.real, Some(access))?;
        Ok(child)
    }

    pub fn set_attributes(&self, name: &OsStr, change: &Attributes) -> io::Result<()> {
        let real = self.admit_child(name, Access::Write)?;
        let meta = std::fs::symlink_metadata(&real)?;
        if meta.file_type().is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "An alias's own attributes can't be changed here.",
            ));
        }
        // By name in the open folder, since an item no one may read can't be opened to ask this of.
        if let Some(mode) = change.mode {
            self.dir.set_mode_at(name, mode & 0o7777)?;
        }
        if let Some(modified) = change.modified {
            self.dir.set_modified_at(name, modified)?;
        }
        if let Some(hidden) = change.hidden {
            set_hidden(&real, &meta, hidden)?;
        }
        Ok(())
    }

    pub fn open_file(&self, name: &OsStr) -> io::Result<File> {
        let real = self.admit_child(name, Access::Read)?;
        let file = self
            .dir
            .open_file(name)
            .map_err(|error| opened(&real, error))?;
        if !file.metadata()?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "That isn't a file.",
            ));
        }
        if let Some(seen) = sys::file_path(&file)? {
            if seen != real {
                self.gate.admit(&real, &seen, Access::Read)?;
            }
        }
        Ok(file)
    }

    pub fn create_file(&self, name: &OsStr) -> io::Result<File> {
        let real = self.admit_child(name, Access::Write)?;
        self.dir
            .create_file(name, 0o666)
            .map_err(|error| opened(&real, error))
    }

    pub fn open_write(&self, name: &OsStr) -> io::Result<File> {
        let real = self.admit_child(name, Access::Write)?;
        let file = self
            .dir
            .open_write(name)
            .map_err(|error| opened(&real, error))?;
        if !file.metadata()?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "That isn't a file.",
            ));
        }
        if let Some(seen) = sys::file_path(&file)? {
            if seen != real {
                self.gate.admit(&real, &seen, Access::Write)?;
            }
        }
        Ok(file)
    }

    pub fn create_dir(&self, name: &OsStr) -> io::Result<()> {
        self.admit_child(name, Access::Write)?;
        self.dir.mkdir(name, 0o777)
    }

    pub fn metadata(&self, name: &OsStr) -> io::Result<Metadata> {
        let real = self.admit_child(name, Access::Read)?;
        let stat = self.dir.stat_at(name)?;
        let meta = std::fs::symlink_metadata(&real)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.ino() != stat.ino || meta.dev() != stat.dev {
                return Err(closed(&real, MOVED));
            }
        }
        #[cfg(not(unix))]
        let _ = stat;
        Ok(meta)
    }

    pub fn read_dir(&self) -> io::Result<Vec<DirItem>> {
        let mut items = Vec::new();
        for name in self.dir.names()? {
            match self.dir.stat_at(&name) {
                Ok(stat) => items.push(DirItem::from_stat(name, stat)),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        Ok(items)
    }

    /// Makes a link that points at `points`, which is only text: whoever makes one decides where it
    /// may lead.
    pub fn create_link(&self, name: &OsStr, points: &Path) -> io::Result<()> {
        self.admit_child(name, Access::Write)?;
        self.dir.symlink(points, name, &self.real.join(points))
    }

    pub fn read_link(&self, name: &OsStr) -> io::Result<PathBuf> {
        self.admit_child(name, Access::Read)?;
        self.dir.read_link(name)
    }

    pub fn remove_file(&self, name: &OsStr) -> io::Result<()> {
        let real = self.admit_child(name, Access::Write)?;
        if self.dir.stat_at(name)?.kind == ItemKind::Dir {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "That's a folder.",
            ));
        }
        self.dir.unlink(name).map_err(|error| opened(&real, error))
    }

    pub fn remove_dir(&self, name: &OsStr) -> io::Result<()> {
        let real = self.admit_child(name, Access::Write)?;
        if self.gate != Gate::App {
            if let Some(why) = closed_places().inside(&real) {
                return Err(closed(&real, why));
            }
        }
        self.dir.rmdir(name)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Attributes {
    pub mode: Option<u32>,
    pub modified: Option<SystemTime>,
    pub hidden: Option<bool>,
}

#[cfg(target_os = "macos")]
fn set_hidden(path: &std::path::Path, meta: &std::fs::Metadata, hidden: bool) -> io::Result<()> {
    use std::os::{macos::fs::MetadataExt, unix::ffi::OsStrExt};
    let flags = meta.st_flags();
    let next = if hidden {
        flags | libc::UF_HIDDEN
    } else {
        flags & !libc::UF_HIDDEN
    };
    if next == flags {
        return Ok(());
    }
    let text = std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "The path holds a NUL byte."))?;
    // SAFETY: text is NUL-terminated and outlives the call.
    if unsafe { libc::chflags(text.as_ptr(), next) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(windows)]
fn set_hidden(path: &std::path::Path, meta: &std::fs::Metadata, hidden: bool) -> io::Result<()> {
    use std::os::windows::{ffi::OsStrExt, fs::MetadataExt};
    use windows_sys::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN};
    let attributes = meta.file_attributes();
    let next = if hidden {
        attributes | FILE_ATTRIBUTE_HIDDEN
    } else {
        attributes & !FILE_ATTRIBUTE_HIDDEN
    };
    if next == attributes {
        return Ok(());
    }
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: wide is NUL-terminated and outlives the call.
    if unsafe { SetFileAttributesW(wide.as_ptr(), next) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn set_hidden(_path: &std::path::Path, _meta: &std::fs::Metadata, _hidden: bool) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Here a file is hidden by a name that starts with a dot.",
    ))
}
