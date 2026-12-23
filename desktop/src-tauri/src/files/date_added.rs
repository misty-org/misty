//! When an item came to the folder it is in, as Finder's Date Added shows it. Only macOS keeps
//! that, and not on every drive.
use std::path::Path;

/// Milliseconds since 1970, or `None` when nobody kept it.
#[cfg(target_os = "macos")]
pub(crate) fn added_ms(path: &Path) -> Option<i64> {
    use std::os::unix::ffi::OsStrExt;
    // The length, the set of attributes that follow, then the time.
    const SECONDS: usize = 4 + 5 * 4;
    const NANOS: usize = SECONDS + 8;
    const WHOLE: usize = NANOS + 8;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: attrlist is plain data, and all zeroes is a valid empty request.
    let mut request: libc::attrlist = unsafe { std::mem::zeroed() };
    request.bitmapcount = libc::ATTR_BIT_MAP_COUNT;
    request.commonattr = libc::ATTR_CMN_RETURNED_ATTRS | libc::ATTR_CMN_ADDEDTIME;
    let mut buffer = [0u8; WHOLE];
    // SAFETY: path is NUL-terminated, request a filled attrlist, and buffer is writable for its
    // whole length, which is what getattrlist is told.
    let result = unsafe {
        libc::getattrlist(
            path.as_ptr(),
            (&mut request as *mut libc::attrlist).cast(),
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            libc::FSOPT_NOFOLLOW,
        )
    };
    if result != 0 {
        return None;
    }
    let word = |at: usize| buffer[at..at + 4].try_into().ok().map(u32::from_ne_bytes);
    let long = |at: usize| buffer[at..at + 8].try_into().ok().map(i64::from_ne_bytes);
    if (word(0)? as usize) < WHOLE || word(4)? & libc::ATTR_CMN_ADDEDTIME == 0 {
        return None;
    }
    let seconds = long(SECONDS)?;
    (seconds > 0).then_some(seconds * 1000 + long(NANOS)? / 1_000_000)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn added_ms(_path: &Path) -> Option<i64> {
    None
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::disallowed_methods)]
    fn a_new_file_was_added_now_and_a_missing_one_never() {
        let folder = tempfile::Builder::new()
            .prefix("misty-added-")
            .tempdir()
            .unwrap();
        let path = folder.path().join("a.txt");
        std::fs::write(&path, "a").unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let added = added_ms(&path).unwrap();
        assert!((now - added).abs() < 60_000, "{added} against {now}");
        assert_eq!(added_ms(&folder.path().join("gone.txt")), None);
    }
}
