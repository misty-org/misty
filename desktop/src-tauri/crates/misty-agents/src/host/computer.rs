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

/// The name in System Settings, which is also what the app calls this computer.
#[cfg(target_os = "macos")]
pub(crate) fn host_name() -> Option<String> {
    static NAME: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        let output = std::process::Command::new("/usr/sbin/scutil")
            .args(["--get", "ComputerName"])
            .output()
            .ok()?;
        let name = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        (output.status.success() && !name.is_empty()).then_some(name)
    })
    .clone()
}

#[cfg(windows)]
pub(crate) fn host_name() -> Option<String> {
    None
}
