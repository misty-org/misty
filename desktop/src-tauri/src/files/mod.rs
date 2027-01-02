//! Files, Misty's own file manager: folders kept live, Get Info, tags, starred and recent items,
//! search, copying and moving, undo, thumbnails and previews, and handing files to other apps. It opens the
//! whole computer once the person allows it (`grant.rs`), through `files_gate.rs`.
//!
//! Also the files agents reach and the person's own picks: the agent file tools, lent folders'
//! versions and the Trash for agents' changes, and picked files. Those keep to the narrower gates
//! in `misty_core::files::disk::gated`, whatever the person allowed Files.
//!
//! Every path a window names reaches the disk only through `misty_core::files::disk`, which this folder
//! alone may use (`gate_tests.rs` holds the rest of the code to that), as open, checked folder
//! handles rather than path strings, and every command first checks it came from a person's own
//! window. Agents reach the same code only through `agent_paths::admit` and the
//! agent gate.

pub mod agent_changes;
pub mod clipboard;
mod date_added;
pub mod drag_out;
#[cfg(target_os = "macos")]
pub(crate) mod drive_events;
#[cfg(any(target_os = "macos", test))]
mod ds_store;
pub mod entry;
pub(crate) mod files_gate;
#[cfg(target_os = "macos")]
mod finder_trash;
mod fs_events;
pub mod grant;
pub mod info;
pub mod listing;
pub mod open;
mod paste_new;
pub mod pick;
pub mod places;
pub mod progress;
pub mod protocol;
#[cfg(target_os = "macos")]
mod quick_look_thumbnail;
pub mod share;
#[cfg(windows)]
pub(crate) mod shell_thumbnail;
mod system_clipboard;
#[cfg(target_os = "macos")]
mod system_thumbnail;
pub mod terminal;
pub mod thumbnail_cache;
pub mod transfer;
pub mod trash;
pub mod versions;
#[cfg(target_os = "macos")]
pub(crate) mod video_frames;
pub mod watch;

pub mod archive_look;
pub mod arrange;
pub mod compress;
pub mod db;
pub mod jobs;
pub mod ops;
pub mod power;
pub mod registered_ops;
pub mod runtime;
pub mod search;
pub mod starred;
pub(crate) mod swap;
pub mod tags;
pub mod text_file;
pub mod undo;
pub(crate) mod unfinished;

pub mod agent_access;
pub mod agent_ask;
pub mod agent_authorize;
pub mod agent_paths;
pub(crate) mod agent_reach;
pub mod agent_trash;

pub(crate) use misty_core::files::{archive, disk::gated, volume};

#[cfg(test)]
mod gate_tests;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

pub(crate) fn remember_app(app: &tauri::AppHandle) {
    let _ = APP.set(app.clone());
}

pub(crate) fn app() -> Result<&'static tauri::AppHandle, String> {
    APP.get()
        .ok_or_else(|| "Files hasn't started yet.".to_owned())
}

pub(crate) use crate::project::person_window;

pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

/// Whether a folder is a whole drive, for the parts of Misty that don't reach the disk themselves.
pub(crate) fn is_whole_drive(real: &Path) -> bool {
    misty_core::files::disk::is_drive_root(real)
}

pub(crate) fn asked_path(path: &str) -> Result<PathBuf, String> {
    misty_core::files::disk::normalize_asked(Path::new(path)).map_err(|error| error.to_string())
}

pub(crate) fn asked_paths(paths: &[String]) -> Result<Vec<PathBuf>, String> {
    paths.iter().map(|path| asked_path(path)).collect()
}

pub(crate) use misty_core::files::agent_files::display_name;

pub(crate) fn failed(path: &Path, error: impl std::fmt::Display) -> String {
    format!("{}: {error}", display_name(path))
}

pub(crate) mod artifacts;
pub(crate) mod project;
pub(crate) mod repository;
pub(crate) mod sources_app;
