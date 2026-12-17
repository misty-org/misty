// Adapted from Kura (MIT, Copyright (c) 2026 Kura contributors). See NOTICE.
//! Available and total bytes for a volume containing a host-selected path.
use std::{io, path::Path};

#[cfg(unix)]
pub(crate) fn capacity(path: &Path) -> io::Result<(u64, u64)> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let name = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| io::Error::other("The path holds a NUL byte."))?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `name` is NUL-terminated and outlives the call; `stat` is written on success.
    if unsafe { libc::statvfs(name.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: statvfs returned 0, so it filled `stat`.
    let stat = unsafe { stat.assume_init() };
    #[allow(clippy::useless_conversion)]
    let block = u64::from(stat.f_frsize);
    #[allow(clippy::useless_conversion)]
    let free = u64::from(stat.f_bavail);
    #[allow(clippy::useless_conversion)]
    let blocks = u64::from(stat.f_blocks);
    Ok((free.saturating_mul(block), blocks.saturating_mul(block)))
}

#[cfg(windows)]
pub(crate) fn capacity(path: &Path) -> io::Result<(u64, u64)> {
    let text = path.display().to_string().to_lowercase();
    let text = text.trim_start_matches(r"\\?\");
    let disks = sysinfo::Disks::new_with_refreshed_list();
    disks
        .list()
        .iter()
        .filter(|disk| text.starts_with(&disk.mount_point().display().to_string().to_lowercase()))
        .max_by_key(|disk| disk.mount_point().as_os_str().len())
        .map(|disk| (disk.available_space(), disk.total_space()))
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
}
