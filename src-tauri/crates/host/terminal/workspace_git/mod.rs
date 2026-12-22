// Copied from Herdr (https://github.com/herdrdev/herdr, src/workspace/git/mod.rs, commit fc0f99a5),
// licensed under the Apache License, Version 2.0. Changed by Misty: its module paths, which sit under the host's terminal module, and the worktree discovery the host's Git requests read is visible to it. See NOTICE.

mod config;
#[cfg(test)]
mod config_tests;
mod discovery;
mod status;
#[cfg(test)]
pub(super) mod test_support;

pub(crate) use self::discovery::automatic_workspace_label;

pub use self::{
    discovery::{
        derive_label_from_cwd, fallback_label_from_cwd, git_branch, git_space_metadata,
        git_worktree_info, GitSpaceMetadata, GitWorktreeInfo,
    },
    status::{
        git_status_cache_key, git_status_cache_key_for_space,
        git_status_snapshot_for_cwd_with_demand, GitStatusCacheEntry, GitStatusRefreshDemand,
    },
};
