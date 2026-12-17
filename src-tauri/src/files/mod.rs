//! The files agents reach and the person's own picks: the agent file tools, lent folders'
//! versions and the Trash for agents' changes, picked files, and `misty-disk` for previews.
//!
//! Much of it is adapted from Kura (MIT, Copyright (c) 2026 Kura contributors; see `NOTICE`).
//! Every path a window names reaches the disk only through `::files::disk`, which this folder
//! alone may use (`gate_tests.rs` holds the rest of the code to that), as open, checked folder
//! handles (`gated.rs`) rather than path strings, and every command first checks it came from a
//! person's own window. Agents reach the same code only through `agent_paths::admit` and the agent
//! gate.

pub mod entry;
pub(crate) mod gated;
pub mod listing;
pub mod new_text;
pub mod pick;
pub mod progress;
pub mod protocol;
pub mod transfer;
pub mod trash;
pub mod versions;
pub(crate) mod volume;

pub mod archive;
pub mod db;
pub mod tags;

pub mod agent_authorize;
pub mod agent_delete;
pub mod agent_paths;
pub mod agent_trash;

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

pub(crate) fn asked_path(path: &str) -> Result<PathBuf, String> {
    ::files::disk::normalize_asked(Path::new(path)).map_err(|error| error.to_string())
}

pub(crate) fn asked_paths(paths: &[String]) -> Result<Vec<PathBuf>, String> {
    paths.iter().map(|path| asked_path(path)).collect()
}

pub(crate) fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

pub(crate) fn failed(path: &Path, error: impl std::fmt::Display) -> String {
    format!("{}: {error}", display_name(path))
}
