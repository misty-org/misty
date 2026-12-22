//! T3 AgentSessionImporter and AgentSessionScanner at 3230a8a3, MIT © 2026 T3 Tools Inc.
//! Read-only, local review. The IPC never accepts an arbitrary transcript path.






use std::path::{Path, PathBuf};
use tauri::Manager;
mod reader;
pub(crate) mod cursor;
#[cfg(test)]
mod tests;
mod transcript;

pub(super) const CHANGED: &str =
    "The session, account or project changed. Refresh the session list.";

