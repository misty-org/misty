//! What a Mac keeps with an item besides its bytes: access rules and extended attributes, Finder
//! tags and resource forks among them. Other systems have nothing here that a copy carries.
#[cfg(target_os = "macos")]
mod imp {
    use std::{
        ffi::{c_int, c_uint, c_void, CStr, CString, OsStr},
        fs::File,
        io,
        os::{
            fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
            unix::ffi::OsStrExt,
        },
    };

    use super::super::checked::CheckedDir;

    extern "C" {
        fn acl_init(count: c_int) -> *mut c_void;
        fn acl_free(object: *mut c_void) -> c_int;
        fn acl_get_fd_np(fd: c_int, kind: c_uint) -> *mut c_void;
        fn acl_set_fd_np(fd: c_int, acl: *mut c_void, kind: c_uint) -> c_int;
        fn acl_get_entry(acl: *mut c_void, which: c_int, entry: *mut *mut c_void) -> c_int;
        fn acl_get_tag_type(entry: *mut c_void, tag: *mut c_int) -> c_int;
        fn acl_get_permset_mask_np(entry: *mut c_void, mask: *mut u64) -> c_int;
        fn acl_set_permset_mask_np(entry: *mut c_void, mask: u64) -> c_int;
        fn acl_delete_entry(acl: *mut c_void, entry: *mut c_void) -> c_int;
    }

    const EXTENDED: c_uint = 0x100;
    const DENY: c_int = 2;
    const DELETE: u64 = 1 << 4;
    const FIRST: c_int = 0;
    const NEXT: c_int = -1;

    struct Rules(*mut c_void);

    impl Drop for Rules {
        fn drop(&mut self) {
            // SAFETY: the pointer came from acl_init or acl_get_fd_np and is freed once.
            unsafe { acl_free(self.0) };
        }
    }

    /// Opens an item to ask or set what is kept with it, which needs no right to read it.
    fn handle(dir: &CheckedDir, name: &OsStr) -> Option<OwnedFd> {
        let name = CString::new(name.as_bytes()).ok()?;
        // SAFETY: the folder is open and the name is NUL-terminated.
        let fd = unsafe {
            libc::openat(
                dir.sys().raw(),
                name.as_ptr(),
                libc::O_EVTONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        // SAFETY: fd was just returned open by the kernel and nothing else owns it.
        (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd) })
    }

    fn clear(fd: RawFd) {
        // SAFETY: acl_init answers with a new list or null, and fd is open.
        unsafe {
            let empty = acl_init(1);
            if !empty.is_null() {
                let empty = Rules(empty);
                acl_set_fd_np(fd, empty.0, EXTENDED);
            }
        }
    }

    /// Takes every access rule off an open folder.
    pub(crate) fn clear_rules(dir: &CheckedDir) {
        clear(dir.sys().raw());
    }

    /// Takes every access rule off an item, so that Misty can remove a copy it made.
    pub(crate) fn clear_rules_at(dir: &CheckedDir, name: &OsStr) {
        if let Some(item) = handle(dir, name) {
            clear(item.as_raw_fd());
        }
    }

    /// The first entry that keeps the item from being moved or deleted, with all it refuses.
    fn keeps_it(rules: &Rules) -> Option<(*mut c_void, u64)> {
        let mut entry = std::ptr::null_mut();
        let mut which = FIRST;
        // SAFETY: rules holds a valid list, and entry is written by a call that answers 0.
        unsafe {
            while acl_get_entry(rules.0, which, &mut entry) == 0 {
                which = NEXT;
                let (mut tag, mut mask) = (0, 0u64);
                if acl_get_tag_type(entry, &mut tag) == 0
                    && acl_get_permset_mask_np(entry, &mut mask) == 0
                    && tag == DENY
                    && mask & DELETE != 0
                {
                    return Some((entry, mask));
                }
            }
        }
        None
    }

    /// Lets an item be moved and deleted. Its other access rules stay.
    pub(crate) fn let_go(dir: &CheckedDir, name: &OsStr) {
        let Some(item) = handle(dir, name) else {
            return;
        };
        // SAFETY: item is open; null means it has no rules.
        let rules = unsafe { acl_get_fd_np(item.as_raw_fd(), EXTENDED) };
        if rules.is_null() {
            return;
        }
        let rules = Rules(rules);
        let mut changed = false;
        while let Some((entry, mask)) = keeps_it(&rules) {
            let left = mask & !DELETE;
            // SAFETY: entry belongs to rules, which is still held.
            let done = unsafe {
                if left == 0 {
                    acl_delete_entry(rules.0, entry)
                } else {
                    acl_set_permset_mask_np(entry, left)
                }
            };
            if done != 0 {
                return;
            }
            changed = true;
        }
        if changed {
            // SAFETY: item is open and rules holds a valid list.
            unsafe { acl_set_fd_np(item.as_raw_fd(), rules.0, EXTENDED) };
        }
    }

    /// What macOS keeps for itself and writes as it likes, so a copy never has the same.
    const SYSTEMS_OWN: [&[u8]; 5] = [
        b"com.apple.provenance",
        b"com.apple.quarantine",
        b"com.apple.macl",
        b"com.apple.lastuseddate#PS",
        b"com.apple.rootless",
    ];
    const FORK: &[u8] = b"com.apple.ResourceFork";
    const CHUNK: usize = 1 << 20;

    fn names(fd: RawFd) -> io::Result<Vec<CString>> {
        // SAFETY: fd is open, and a null buffer asks only for the size.
        let size = unsafe { libc::flistxattr(fd, std::ptr::null_mut(), 0, 0) };
        if size < 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buffer = vec![0u8; size as usize];
        // SAFETY: the buffer has as many writable bytes as it says.
        let size = unsafe { libc::flistxattr(fd, buffer.as_mut_ptr().cast(), buffer.len(), 0) };
        if size < 0 {
            return Err(io::Error::last_os_error());
        }
        buffer.truncate(size as usize);
        Ok(buffer
            .split(|byte| *byte == 0)
            .filter(|name| !name.is_empty() && !SYSTEMS_OWN.contains(name))
            .filter_map(|name| CString::new(name).ok())
            .collect())
    }

    fn size(fd: RawFd, name: &CStr) -> Option<usize> {
        // SAFETY: fd is open, the name NUL-terminated, and a null buffer asks only for the size.
        let size = unsafe { libc::fgetxattr(fd, name.as_ptr(), std::ptr::null_mut(), 0, 0, 0) };
        usize::try_from(size).ok()
    }

    /// Reads from `at` on. Only a resource fork can be read in parts.
    fn read(fd: RawFd, name: &CStr, at: usize, buffer: &mut [u8]) -> io::Result<usize> {
        // SAFETY: fd is open, the name NUL-terminated, and the buffer as long as it says.
        let read = unsafe {
            libc::fgetxattr(
                fd,
                name.as_ptr(),
                buffer.as_mut_ptr().cast(),
                buffer.len(),
                at as u32,
                0,
            )
        };
        usize::try_from(read).map_err(|_| io::Error::last_os_error())
    }

    fn same(from: RawFd, to: RawFd, name: &CStr) -> io::Result<bool> {
        let Some(length) = size(from, name) else {
            return Err(io::Error::last_os_error());
        };
        if size(to, name) != Some(length) {
            return Ok(false);
        }
        let step = if name.to_bytes() == FORK {
            CHUNK
        } else {
            length
        };
        let mut at = 0;
        while at < length {
            let part = step.min(length - at);
            let (mut ours, mut theirs) = (vec![0u8; part], vec![0u8; part]);
            let had = read(from, name, at, &mut ours)?;
            if had == 0 || read(to, name, at, &mut theirs)? != had || ours != theirs {
                return Ok(false);
            }
            at += had;
        }
        Ok(true)
    }

    fn all_there(from: RawFd, to: RawFd) -> io::Result<bool> {
        let wanted = match names(from) {
            Err(error) if error.raw_os_error() == Some(libc::ENOTSUP) => return Ok(true),
            wanted => wanted?,
        };
        match names(to) {
            // This drive can't keep them at all, which a move there accepts.
            Err(error) if error.raw_os_error() == Some(libc::ENOTSUP) => return Ok(true),
            other => other?,
        };
        for name in wanted {
            if !same(from, to, &name)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether a copy has every extended attribute its original has, whole. A full drive can hold a
    /// file's bytes and cut off the rest without an error.
    pub(crate) fn file_kept(from: &File, to: &File) -> io::Result<bool> {
        all_there(from.as_raw_fd(), to.as_raw_fd())
    }

    pub(crate) fn dir_kept(from: &CheckedDir, to: &CheckedDir) -> io::Result<bool> {
        all_there(from.sys().raw(), to.sys().raw())
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use std::{ffi::OsStr, fs::File, io};

    use super::super::checked::CheckedDir;

    pub(crate) fn clear_rules(_dir: &CheckedDir) {}

    pub(crate) fn clear_rules_at(_dir: &CheckedDir, _name: &OsStr) {}

    pub(crate) fn let_go(_dir: &CheckedDir, _name: &OsStr) {}

    pub(crate) fn file_kept(_from: &File, _to: &File) -> io::Result<bool> {
        Ok(true)
    }

    pub(crate) fn dir_kept(_from: &CheckedDir, _to: &CheckedDir) -> io::Result<bool> {
        Ok(true)
    }
}

pub(crate) use imp::{clear_rules, clear_rules_at, dir_kept, file_kept, let_go};
