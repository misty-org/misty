/// What this computer calls itself, for when `HOSTNAME` isn't set, as in a systemd service.
#[cfg(target_os = "linux")]
pub(crate) fn host_name() -> Option<String> {
    let mut buffer = [0_u8; 256];
    // SAFETY: gethostname writes at most the length given. The last byte stays zero.
    let failed = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len() - 1) };
    let name = std::ffi::CStr::from_bytes_until_nul(&buffer).ok()?;
    let name = name.to_str().ok()?.trim();
    (failed == 0 && !name.is_empty()).then(|| name.to_owned())
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn host_name() -> Option<String> {
    None
}
