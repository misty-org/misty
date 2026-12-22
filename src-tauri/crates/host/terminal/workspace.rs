pub(crate) use crate::terminal::workspace_git as git;
pub(crate) use crate::terminal::workspace_git::GitSpaceMetadata;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceGitStatusSnapshot {
    pub auto_label: String,
    pub branch: Option<String>,
    pub ahead_behind: Option<(usize, usize)>,
    pub space: Option<GitSpaceMetadata>,
}
