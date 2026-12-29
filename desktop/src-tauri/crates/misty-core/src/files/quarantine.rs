use std::{io, path::Path};

use crate::files::disk::{CheckedDir, CheckedFile};

/// The mark macOS keeps on a file that came from somewhere else, as it is on one archive, to be put
/// on everything that comes out of it. Other systems have none here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark(Vec<u8>);

#[cfg(target_os = "macos")]
impl Mark {
    /// None when the file has no mark, or is on a drive that can't keep one.
    pub fn of(file: &CheckedFile) -> io::Result<Option<Self>> {
        use std::os::fd::AsRawFd;
        let fd = file.as_raw_fd();
        // SAFETY: fd is open, the name NUL-terminated, and a null buffer asks only for the size.
        let size = unsafe { libc::fgetxattr(fd, NAME.as_ptr(), std::ptr::null_mut(), 0, 0, 0) };
        let mut value = match usize::try_from(size) {
            Ok(size) => vec![0u8; size],
            Err(_) => {
                let error = io::Error::last_os_error();
                return match error.raw_os_error() {
                    Some(libc::ENOATTR | libc::ENOTSUP) => Ok(None),
                    _ => Err(error),
                };
            }
        };
        // SAFETY: fd is open, the name NUL-terminated, and the buffer as long as it says.
        let read = unsafe {
            libc::fgetxattr(
                fd,
                NAME.as_ptr(),
                value.as_mut_ptr().cast(),
                value.len(),
                0,
                0,
            )
        };
        let read = usize::try_from(read).map_err(|_| io::Error::last_os_error())?;
        value.truncate(read);
        Ok(Some(Self(value)))
    }

    /// A drive that can't keep marks takes the item without one.
    fn put(&self, fd: std::os::fd::RawFd) -> io::Result<()> {
        // SAFETY: fd is open, the name NUL-terminated, and the value's pointer and length belong
        // together.
        let done = unsafe {
            libc::fsetxattr(
                fd,
                NAME.as_ptr(),
                self.0.as_ptr().cast(),
                self.0.len(),
                0,
                0,
            )
        };
        if done == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(libc::ENOTSUP) => Ok(()),
            _ => Err(error),
        }
    }

    pub fn put_on_file(&self, file: &CheckedFile) -> io::Result<()> {
        use std::os::fd::AsRawFd;
        self.put(file.as_raw_fd())
    }

    pub fn put_on_folder(&self, dir: &CheckedDir) -> io::Result<()> {
        self.put(dir.sys().raw())
    }

    /// Marks every file and folder in a folder, for one another program filled. Links are passed
    /// over, and never followed.
    pub fn put_inside(
        &self,
        dir: &CheckedDir,
        goes_on: &mut dyn FnMut() -> bool,
    ) -> io::Result<()> {
        use crate::files::disk::ItemKind;
        for item in dir.read_dir()? {
            if !goes_on() {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "Stopped."));
            }
            match item.kind {
                ItemKind::File => self.put_at(dir, &item.name, item.mode)?,
                ItemKind::Dir => {
                    self.put_at(dir, &item.name, item.mode)?;
                    self.put_inside(&dir.child(&item.name, super::Access::Write)?, goes_on)?;
                }
                ItemKind::Link | ItemKind::Other => {}
            }
        }
        Ok(())
    }

    /// An item the archive made read-only can be written to just while it gets its mark.
    fn put_at(&self, dir: &CheckedDir, name: &std::ffi::OsStr, mode: u32) -> io::Result<()> {
        const OWNER_WRITES: u32 = 0o200;
        let shut = mode & OWNER_WRITES == 0;
        if shut {
            dir.sys()
                .set_mode_at(name, (mode & 0o7777) | OWNER_WRITES)?;
        }
        let marked = open_to_mark(dir, name).and_then(|item| {
            use std::os::fd::AsRawFd;
            self.put(item.as_raw_fd())
        });
        if shut {
            dir.sys().set_mode_at(name, mode & 0o7777)?;
        }
        marked
    }
}

/// Opens an item to set what is kept with it, which needs no right to read it.
#[cfg(target_os = "macos")]
fn open_to_mark(dir: &CheckedDir, name: &std::ffi::OsStr) -> io::Result<std::os::fd::OwnedFd> {
    use std::os::{fd::FromRawFd, unix::ffi::OsStrExt};
    let name = std::ffi::CString::new(name.as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "That name can't be used."))?;
    // SAFETY: the folder is open and the name is NUL-terminated.
    let fd = unsafe {
        libc::openat(
            dir.sys().raw(),
            name.as_ptr(),
            libc::O_EVTONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fd was just returned open by the kernel and nothing else owns it.
    Ok(unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) })
}

#[cfg(not(target_os = "macos"))]
impl Mark {
    pub fn of(_file: &CheckedFile) -> io::Result<Option<Self>> {
        Ok(None)
    }

    pub fn put_on_file(&self, _file: &CheckedFile) -> io::Result<()> {
        Ok(())
    }

    pub fn put_on_folder(&self, _dir: &CheckedDir) -> io::Result<()> {
        Ok(())
    }

    pub fn put_inside(
        &self,
        _dir: &CheckedDir,
        _goes_on: &mut dyn FnMut() -> bool,
    ) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(target_os = "macos")]
const NAME: &std::ffi::CStr = c"com.apple.quarantine";

#[cfg(target_os = "macos")]
pub fn mark_from_internet(path: &Path) {
    if super::check(path, super::Access::Write).is_ok() {
        mark(path);
    }
}

/// Marks a file an agent wrote, unless it has a mark already.
#[cfg(target_os = "macos")]
pub fn mark_from_agent(file: &CheckedFile) -> io::Result<()> {
    if Mark::of(file)?.is_some() {
        return Ok(());
    }
    let value = quarantine_value(chrono::Utc::now().timestamp(), &uuid::Uuid::new_v4());
    Mark(value.into_bytes()).put_on_file(file)
}

#[cfg(target_os = "macos")]
fn mark(path: &Path) {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};

    let Ok(file) = CString::new(path.as_os_str().as_bytes()) else {
        return;
    };
    // SAFETY: both are NUL-terminated, and a null buffer only asks for the value's size.
    let existing =
        unsafe { libc::getxattr(file.as_ptr(), NAME.as_ptr(), std::ptr::null_mut(), 0, 0, 0) };
    if existing >= 0 {
        return;
    }
    let value = quarantine_value(chrono::Utc::now().timestamp(), &uuid::Uuid::new_v4());
    // SAFETY: both names are NUL-terminated, and the value's pointer and length belong together.
    unsafe {
        libc::setxattr(
            file.as_ptr(),
            NAME.as_ptr(),
            value.as_ptr().cast(),
            value.len(),
            0,
            0,
        );
    }
}

#[cfg(not(target_os = "macos"))]
pub fn mark_from_internet(_path: &Path) {}

#[cfg(not(target_os = "macos"))]
pub fn mark_from_agent(_file: &CheckedFile) -> io::Result<()> {
    Ok(())
}

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn quarantine_value(time: i64, id: &uuid::Uuid) -> String {
    format!(
        "0081;{time:08x};Misty;{}",
        id.hyphenated().to_string().to_uppercase()
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn writes_the_format_the_system_reads() {
        let value = quarantine_value(0x6000_0000, &uuid::Uuid::nil());
        assert_eq!(
            value,
            "0081;60000000;Misty;00000000-0000-0000-0000-000000000000"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn marks_a_file_once_and_keeps_the_mark() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("file.dmg");
        super::super::fs::write(&path, b"x").unwrap();
        mark_from_internet(&path);
        let first = read_mark(&path).expect("marked");
        assert!(first.starts_with("0081;"));
        mark_from_internet(&path);
        assert_eq!(read_mark(&path).as_deref(), Some(first.as_str()));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_mark_goes_on_everything_in_a_folder_but_its_links() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let directory = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(directory.path()).unwrap();
        let archive = root.join("a.7z");
        std::fs::write(&archive, b"x").unwrap();
        let open = || std::fs::File::open(&archive).unwrap();
        assert_eq!(Mark::of(&open()).unwrap(), None);
        mark_from_internet(&archive);
        let mark = Mark::of(&open()).unwrap().expect("marked");

        let (out, outside) = (root.join("out"), root.join("mine.txt"));
        std::fs::create_dir_all(out.join("in")).unwrap();
        std::fs::write(&outside, b"mine").unwrap();
        for name in ["run.command", "in/read-only.txt"] {
            std::fs::write(out.join(name), b"x").unwrap();
        }
        symlink(&outside, out.join("link")).unwrap();
        let shut = out.join("in/read-only.txt");
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o444)).unwrap();

        let dir = CheckedDir::open(&out, super::super::Access::Write).unwrap();
        mark.put_inside(&dir, &mut || true).unwrap();

        let wanted = read_mark(&archive);
        for name in ["run.command", "in", "in/read-only.txt"] {
            assert_eq!(read_mark(&out.join(name)), wanted, "{name}");
        }
        assert_eq!(read_mark(&outside), None);
        let mode = shut.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o444);
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn read_mark(path: &Path) -> Option<String> {
        let output = std::process::Command::new("/usr/bin/xattr")
            .args(["-p", "com.apple.quarantine"])
            .arg(path)
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    }
}
