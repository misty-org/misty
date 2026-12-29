use misty_core::files::autostart_entry::launch_entry_path;
#[cfg(not(windows))]
use misty_core::files::fs;
use std::{
    env,
    path::{Path, PathBuf},
};

#[cfg(target_os = "windows")]
use crate::app::windows::registry;

#[cfg(target_os = "windows")]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(target_os = "windows")]
const RUN_VALUE: &str = "Misty";

#[cfg(target_os = "windows")]
fn run_command(target: &Path) -> String {
    format!("\"{}\"", target.display())
}

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LaunchOnLoginSnapshot {
    pub supported: bool,
    pub enabled: bool,
    pub target: String,
    pub detail: String,
}

pub fn snapshot() -> LaunchOnLoginSnapshot {
    let target = current_target();
    let enabled = is_enabled(&target);
    LaunchOnLoginSnapshot {
        supported: true,
        enabled,
        target: target.display().to_string(),
        detail: launch_entry_path()
            .map(|path| path.display().to_string())
            .unwrap_or_default(),
    }
}

pub fn apply(enabled: bool) -> Result<LaunchOnLoginSnapshot, String> {
    let target = current_target();
    if enabled {
        enable(&target)?;
    } else {
        disable()?;
    }
    Ok(snapshot())
}

fn current_target() -> PathBuf {
    // An AppImage runs from a folder that is gone once it quits, so the file itself is what starts Misty.
    #[cfg(target_os = "linux")]
    if let Some(image) = env::var_os("APPIMAGE") {
        return PathBuf::from(image);
    }
    env::current_exe().unwrap_or_else(|_| PathBuf::from("misty"))
}

#[cfg(not(windows))]
fn is_enabled(target: &Path) -> bool {
    let Some(path) = launch_entry_path() else {
        return false;
    };
    let Ok(contents) = fs::read_to_string(path) else {
        return false;
    };
    contents.contains(&entry_for(target))
}

#[cfg(target_os = "windows")]
fn is_enabled(target: &Path) -> bool {
    registry::read_string(RUN_KEY, RUN_VALUE)
        .ok()
        .flatten()
        .is_some_and(|command| command.eq_ignore_ascii_case(&run_command(target)))
}

#[cfg(not(windows))]
fn enable(target: &Path) -> Result<(), String> {
    let path = launch_entry_path()
        .ok_or_else(|| "Could not find where programs that open at login are listed.".to_owned())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
    }
    fs::write(path, entry_for(target)).map_err(|error| format!("Could not save it: {error}"))
}

#[cfg(target_os = "windows")]
fn enable(target: &Path) -> Result<(), String> {
    registry::write_string(RUN_KEY, RUN_VALUE, &run_command(target))
        .map_err(|_| "Could not enable launch on login.".to_owned())
}

#[cfg(not(windows))]
fn disable() -> Result<(), String> {
    let Some(path) = launch_entry_path() else {
        return Ok(());
    };
    if fs::exists(&path) {
        fs::remove_file(&path)
            .map_err(|error| format!("Could not remove {}: {error}", path.display()))?;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn disable() -> Result<(), String> {
    registry::delete_value(RUN_KEY, RUN_VALUE)
        .map_err(|_| "Could not disable launch on login.".to_owned())
}

#[cfg(target_os = "macos")]
fn entry_for(target: &Path) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>com.mistysys.desktop</string>
  <key>ProgramArguments</key>
  <array>
    <string>{}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
</dict>
</plist>
"#,
        escape_xml(&target.display().to_string())
    )
}

#[cfg(target_os = "linux")]
fn entry_for(target: &Path) -> String {
    // The value is read twice: once as text, then as a command line.
    let mut quoted = String::new();
    for letter in target.display().to_string().chars() {
        match letter {
            '"' | '`' | '$' => quoted.push_str(r"\\"),
            '\\' => quoted.push_str(r"\\\"),
            '%' => quoted.push('%'),
            _ => {}
        }
        quoted.push(letter);
    }
    format!("[Desktop Entry]\nType=Application\nName=Misty\nExec=\"{quoted}\"\nTerminal=false\n")
}

#[cfg(target_os = "macos")]
fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_plist_escapes_target_path() {
        let plist = entry_for(Path::new(
            "/Applications/Misty & Test.app/Contents/MacOS/Misty",
        ));
        assert!(plist.contains("Misty &amp; Test.app"));
        assert!(plist.contains("<key>RunAtLoad</key>"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_linux_entry_quotes_the_target_path() {
        let entry = entry_for(Path::new("/home/me/My $Apps/Misty 100%.AppImage"));
        assert!(entry.contains(r#"Exec="/home/me/My \\$Apps/Misty 100%%.AppImage""#));
    }
}
