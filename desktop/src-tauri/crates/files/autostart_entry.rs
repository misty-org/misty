use std::path::PathBuf;

#[cfg(target_os = "macos")]
pub fn launch_entry_path() -> Option<PathBuf> {
    dirs::home_dir().map(|home| {
        home.join("Library")
            .join("LaunchAgents")
            .join("com.mistysys.desktop.plist")
    })
}

#[cfg(target_os = "linux")]
pub fn launch_entry_path() -> Option<PathBuf> {
    dirs::config_dir().map(|config| {
        config
            .join("autostart")
            .join("com.mistysys.desktop.desktop")
    })
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn launch_entry_path() -> Option<PathBuf> {
    None
}
