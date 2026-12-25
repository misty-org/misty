//! The access rules a Mac keeps with an item. Other systems have nothing here to take off.
#[cfg(target_os = "macos")]
mod imp {
    use std::{
        ffi::{c_int, c_uint, c_void, CString, OsStr},
        os::{
            fd::{AsRawFd, FromRawFd, OwnedFd},
            unix::ffi::OsStrExt,
        },
    };

    use super::super::checked::CheckedDir;

    extern "C" {
        fn acl_init(count: c_int) -> *mut c_void;
        fn acl_free(object: *mut c_void) -> c_int;
        fn acl_set_fd_np(fd: c_int, acl: *mut c_void, kind: c_uint) -> c_int;
    }

    const EXTENDED: c_uint = 0x100;

    /// Opens an item to set what is kept with it, which needs no right to read it.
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

    /// Takes every access rule off an item, so that Misty can remove a copy it made.
    pub(crate) fn clear_rules_at(dir: &CheckedDir, name: &OsStr) {
        let Some(item) = handle(dir, name) else {
            return;
        };
        // SAFETY: acl_init answers with a new list or null, item is open, and the list is freed
        // once.
        unsafe {
            let empty = acl_init(1);
            if !empty.is_null() {
                acl_set_fd_np(item.as_raw_fd(), empty, EXTENDED);
                acl_free(empty);
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use std::ffi::OsStr;

    use super::super::checked::CheckedDir;

    pub(crate) fn clear_rules_at(_dir: &CheckedDir, _name: &OsStr) {}
}

pub(crate) use imp::clear_rules_at;
