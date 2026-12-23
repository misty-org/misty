use std::path::PathBuf;

#[cfg(target_os = "macos")]
pub fn launch_entry_path() -> Option<PathBuf> {
    dirs::home_dir().map(|home| {
        home.join("Library")
            .join("LaunchAgents")
            .join("com.mistysys.desktop.plist")
    })
}

#[cfg(target_os = "windows")]
pub fn launch_entry_path() -> Option<PathBuf> {
    None
}
