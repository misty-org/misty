//! Shared project access layer for Misty desktop and `misty-agents`.
//!
//! Files, search, git operations, and (in later slices) language servers all pass through this
//! crate so local projects, other computers running Misty, and SSH servers share one
//! implementation and one set of path and git safety rules.

pub mod access;
pub mod copy;
pub mod disk;
pub mod file_ops;
pub mod files;
pub mod find;
pub mod folder_watch;
pub mod forge;
pub mod git;
pub mod git_address;
pub mod git_advanced;
pub mod git_client;
pub mod git_commit_actions;
pub mod git_conflicts;
pub mod git_dirs;
pub mod git_ignore;
pub mod git_ops;
pub mod git_pick;
pub mod git_preview;
pub mod git_rebase;
pub mod git_recovery;
pub mod git_remote;
pub mod git_review;
pub mod git_snapshot;
pub mod html_preview;
pub mod item_changes;
pub mod lsp;
pub mod lsp_framing;
mod lsp_programs;
mod lsp_session;
mod lsp_watch;
pub mod path;
pub mod repo_scripts;
pub mod run_files;
pub mod run_log;
pub mod run_snapshots;
pub mod scrub;
#[cfg(test)]
mod test_repo;

pub use access::{LocalProjectAccess, ProjectAccess, ProjectRequest, ProjectResponse};
pub use lsp::{LspEvent, LspInstallResult, LspLanguage, LspManager, LspServerStatus, LspState};
