pub mod group_sync;
pub mod branches;
pub mod keys;
pub mod live;
pub mod memory;
pub mod record;
pub mod recovery;
pub mod repo_commands;
pub mod review;
pub mod rooms;
pub mod seal;
pub mod service;
pub mod snapshots;
pub mod sync;
pub mod transport;
pub mod trust;
pub mod turns;
pub mod vault;

pub(crate) fn project_clones_root() -> Result<std::path::PathBuf, String> {
    crate::server_api::data_dir()
        .map(|dir| dir.join("project-worktrees"))
        .ok_or_else(|| "Misty's data folder isn't known yet.".to_string())
}

#[cfg(test)]
mod group_sync_tests;
#[cfg(test)]
mod keys_tests;
#[cfg(test)]
mod sync_tests;
