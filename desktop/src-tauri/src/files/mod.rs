//! The files agents reach and the person's own picks: the agent file tools, the folders each agent
//! may use, the versions and the Trash that undo what agents changed, picked files, and previews.
//!
//! Every path a window names reaches the disk only through `::files::disk`, which this folder
//! alone may use (`gate_tests.rs` holds the rest of the code to that), as open, checked folder
//! handles rather than path strings, and every command first checks it came from a person's own
//! window. Agents reach the same code only through `agent_paths::admit` and the
//! agent gate.

mod archive;
mod date_added;
pub mod db;
mod entry;
mod files_gate;
mod gated;
mod listing;
pub mod pick;
pub mod protocol;
mod tags;
pub mod trash;
mod unfinished;
pub mod versions;
pub(crate) mod volume;

pub mod agent_access;
pub mod agent_ask;
pub mod agent_authorize;
pub mod agent_paths;
pub(crate) mod agent_reach;
pub mod agent_trash;

pub(crate) use unfinished::{clear_left_over, left_over};

#[cfg(test)]
mod gate_tests;

use std::path::{Path, PathBuf};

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
    ::files::disk::is_drive_root(real)
}

pub(crate) fn asked_path(path: &str) -> Result<PathBuf, String> {
    ::files::disk::normalize_asked(Path::new(path)).map_err(|error| error.to_string())
}

pub(crate) fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

pub(crate) fn failed(path: &Path, error: impl std::fmt::Display) -> String {
    format!("{}: {error}", display_name(path))
}
