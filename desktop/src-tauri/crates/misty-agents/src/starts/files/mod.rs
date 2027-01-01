//! The folders an agent may open, by what the person answered.

pub mod agent_access;
pub mod agent_authorize;
pub mod agent_reach;

pub use misty_core::files::agent_files::display_name;

use std::path::{Path, PathBuf};

pub fn failed(path: &Path, error: impl std::fmt::Display) -> String {
    format!("{}: {error}", display_name(path))
}

pub fn plain_path(path: &Path) -> PathBuf {
    if !cfg!(windows) {
        return path.to_path_buf();
    }
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}").into(),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).into(),
    }
}
