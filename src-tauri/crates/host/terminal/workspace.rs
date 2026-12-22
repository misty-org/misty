// Parts copied from Herdr (https://github.com/herdrdev/herdr, src/workspace.rs, commit fc0f99a5): the Git status
// snapshot type, licensed under the Apache License, Version 2.0. Changed by Misty: only this type and the path to
// the Git modules are kept; Herdr's workspaces are its TUI's. See NOTICE.

pub(crate) use crate::terminal::workspace_git as git;
pub(crate) use crate::terminal::workspace_git::GitSpaceMetadata;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceGitStatusSnapshot {
    pub auto_label: String,
    pub branch: Option<String>,
    pub ahead_behind: Option<(usize, usize)>,
    pub space: Option<GitSpaceMetadata>,
}
