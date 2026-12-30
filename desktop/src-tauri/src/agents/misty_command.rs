//! Puts the `misty` command on this computer, and takes it off again. It is a link to the program Misty itself runs in
//! the background, so it is signed as Misty is and an update of the app updates it too.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "makes and removes one file of Misty's own in the person's folder for commands, which no grant covers"
)]

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::project::person_window;

#[cfg(windows)]
const NAME: &str = "misty.cmd";
#[cfg(not(windows))]
const NAME: &str = "misty";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MistyCommand {
    pub installed: bool,
    pub path: String,
    /// Something else is there under this name, and it stays.
    pub taken: bool,
    /// Whether the folder is in the PATH the app was started with. A terminal's own can hold more.
    pub on_path: bool,
    /// Another `misty` that a terminal finds first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
}

fn folder() -> Result<PathBuf, String> {
    #[cfg(windows)]
    let found = dirs::data_local_dir().map(|data| data.join("Misty").join("bin"));
    #[cfg(not(windows))]
    let found = dirs::home_dir().map(|home| home.join(".local").join("bin"));
    found.ok_or_else(|| "Misty couldn't find your home folder.".into())
}

#[cfg(windows)]
fn script(program: &Path) -> String {
    format!(
        "@echo off\r\nrem Made by Misty\r\n\"{}\" host chats %*\r\n",
        program.display()
    )
}

/// Whether the file is one Misty made. Anything else under this name belongs to someone else.
#[cfg(windows)]
fn is_ours(path: &Path) -> bool {
    std::fs::read_to_string(path).is_ok_and(|text| {
        text.contains("rem Made by Misty") && text.contains("misty-agents.exe\" host chats")
    })
}

#[cfg(not(windows))]
fn is_ours(path: &Path) -> bool {
    std::fs::read_link(path).is_ok_and(|target| {
        target
            .file_name()
            .is_some_and(|name| name == "misty-agents")
    })
}

/// The program the command starts. It has to be in a place that stays.
fn program() -> Result<PathBuf, String> {
    let program = crate::app::workers::program()?;
    let path = program.to_string_lossy().into_owned();
    if path.contains("/AppTranslocation/") {
        return Err("Move Misty to your Applications folder and open it from there first.".into());
    }
    if path.contains("/.mount_") {
        return Err(
            "This copy of Misty moves each time it starts. Install Misty from its package first."
                .into(),
        );
    }
    #[cfg(windows)]
    if path.contains(['%', '"', '&', '^']) {
        return Err("The command can't be added from the folder Misty is in.".into());
    }
    Ok(program)
}

fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn look() -> Result<MistyCommand, String> {
    let folder = folder()?;
    let path = folder.join(NAME);
    let there = std::fs::symlink_metadata(&path).is_ok();
    let ours = there && is_ours(&path);
    let search = (crate::config::host::host().search_path)();
    let on_path = std::env::split_paths(&search).any(|place| place == folder);
    let first = which::which_in("misty", Some(&search), &folder).ok();
    let other = first
        .filter(|first| real(first) != real(&path))
        .map(|first| first.to_string_lossy().into_owned());
    Ok(MistyCommand {
        // A link to a copy of Misty that was moved or deleted does nothing any more.
        installed: ours && path.exists(),
        path: path.to_string_lossy().into_owned(),
        taken: there && !ours,
        on_path,
        other,
    })
}

fn install() -> Result<MistyCommand, String> {
    let program = program()?;
    let folder = folder()?;
    let path = folder.join(NAME);
    let failed = |error: std::io::Error| format!("The command couldn't be added: {error}");
    if std::fs::symlink_metadata(&path).is_ok() {
        if !is_ours(&path) {
            return Err(format!(
                "{} is something else and stays as it is.",
                path.display()
            ));
        }
        std::fs::remove_file(&path).map_err(failed)?;
    }
    std::fs::create_dir_all(&folder).map_err(failed)?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(&program, &path).map_err(failed)?;
    #[cfg(windows)]
    {
        use std::io::Write as _;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut file| file.write_all(script(&program).as_bytes()))
            .map_err(failed)?;
    }
    look()
}

fn remove() -> Result<MistyCommand, String> {
    let path = folder()?.join(NAME);
    if std::fs::symlink_metadata(&path).is_ok() {
        if !is_ours(&path) {
            return Err(format!(
                "{} is something else and stays as it is.",
                path.display()
            ));
        }
        std::fs::remove_file(&path)
            .map_err(|error| format!("The command couldn't be removed: {error}"))?;
    }
    look()
}

#[tauri::command]
pub async fn misty_command_get(webview: tauri::Webview) -> Result<MistyCommand, String> {
    person_window(&webview)?;
    crate::files::blocking(look).await
}

#[tauri::command]
pub async fn misty_command_set(
    webview: tauri::Webview,
    installed: bool,
) -> Result<MistyCommand, String> {
    person_window(&webview)?;
    crate::files::blocking(move || if installed { install() } else { remove() }).await
}
