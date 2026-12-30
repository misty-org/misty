//! Shared project access layer for Misty desktop and `misty-agents`.
//!
//! Files, search and git operations all pass through this crate so local projects, other computers
//! running Misty, and SSH servers share one implementation and one set of path and git safety
//! rules.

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
pub mod git_client;
pub mod git_commit_actions;
pub mod git_conflicts;
pub mod git_dirs;
pub mod git_ignore;
pub mod git_ops;
mod git_pick;
pub mod git_remote;
pub mod git_review;
mod git_worktree;
pub mod html_preview;
pub mod item_changes;
pub mod path;
pub mod port_forward;
pub mod repo_scripts;
pub mod run_files;
pub mod run_log;
pub mod run_snapshots;
pub mod scrub;
pub mod search_path;
pub mod shared_workspace;
pub mod shell_config;
#[cfg(test)]
mod test_repo;

pub use access::{LocalProjectAccess, ProjectAccess, ProjectRequest, ProjectResponse};

pub use crate::forge_commands;
