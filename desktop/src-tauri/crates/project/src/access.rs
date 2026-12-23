use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::files::{
    self, ProjectDirEntry, ProjectFileContent, ProjectIndexEntry, ProjectSearchHit,
    ProjectSearchOptions,
};
use crate::git::{self, GitAvailability};
use crate::git_client::{
    self, GitCommitDetail, GitFileDiffDetail, GitMutationResult, GitRemoteInfo, GitStashEntry,
    GitTagInfo,
};
use crate::git_ops::{self, GitBranchesSnapshot, GitCommitSummary, GitStatusSnapshot};
use crate::git_recovery::{self, GitActionPreview, GitPreviewRequest, GitRecoveryPoint};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum ProjectRequest {
    ListDir {
        #[serde(default)]
        relative: String,
    },
    ReadFile {
        relative: String,
    },
    WriteFile {
        relative: String,
        expected: Option<String>,
        content: String,
    },
    CreateFile {
        relative: String,
        #[serde(default)]
        content: String,
    },
    CreateFolder {
        relative: String,
    },
    RenameEntry {
        from: String,
        to: String,
    },
    DeleteEntry {
        relative: String,
    },
    IndexFiles,
    SearchText {
        query: String,
        #[serde(default)]
        options: ProjectSearchOptions,
    },
    GitAvailability,
    GitStatus,
    GitCommits {
        #[serde(default = "default_limit")]
        limit: u32,
        #[serde(default)]
        offset: u32,
        #[serde(default)]
        all: bool,
        anchor: Option<String>,
    },
    GitBranches,
    GitStage {
        paths: Vec<String>,
    },
    GitUnstage {
        paths: Vec<String>,
    },
    GitWorkingDiff {
        #[serde(default = "default_scope")]
        scope: String,
    },
    GitCommitDiff {
        sha: String,
        parent_number: Option<u32>,
    },
    GitCommitDetails {
        sha: String,
        parent_number: Option<u32>,
    },
    GitFileDiff {
        path: String,
        #[serde(default)]
        staged: bool,
    },
    GitSwitchBranch {
        name: String,
        #[serde(default)]
        create: bool,
    },
    GitBranchCreate {
        name: String,
        start_point: Option<String>,
        #[serde(default)]
        checkout: bool,
    },
    GitBranchRename {
        old_name: String,
        new_name: String,
    },
    GitBranchDelete {
        name: String,
        #[serde(default)]
        force: bool,
    },
    GitCommitAmend {
        message: Option<String>,
        #[serde(default)]
        stage_all: bool,
    },
    GitFetch {
        remote: Option<String>,
        #[serde(default)]
        prune: bool,
    },
    GitMerge {
        source: String,
        #[serde(default)]
        no_ff: bool,
        #[serde(default)]
        squash: bool,
    },
    GitMergeAbort,
    GitStashList,
    GitStashSave {
        message: Option<String>,
        #[serde(default)]
        include_untracked: bool,
    },
    GitStashApply {
        index: u32,
        #[serde(default)]
        pop: bool,
    },
    GitStashDrop {
        index: u32,
    },
    GitTagsList,
    GitTagCreate {
        name: String,
        target: Option<String>,
        message: Option<String>,
    },
    GitTagDelete {
        name: String,
    },
    GitRemotesList,
    GitRemoteAdd {
        name: String,
        url: String,
    },
    GitRemoteRename {
        old_name: String,
        new_name: String,
    },
    GitRemoteRemove {
        name: String,
    },
    GitPushSafe {
        remote: Option<String>,
        branch: Option<String>,
        #[serde(default)]
        force_with_lease: bool,
        #[serde(default)]
        set_upstream: bool,
    },
    GitPreviewAction {
        preview: GitPreviewRequest,
    },
    GitRecoveryList,
    GitRecoveryUndo {
        id: String,
    },
}

fn default_limit() -> u32 {
    100
}

fn default_scope() -> String {
    "all".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "camelCase")]
pub enum ProjectResponse {
    DirEntries(Vec<ProjectDirEntry>),
    FileContent(ProjectFileContent),
    Revision { revision: String },
    Ok,
    Index(Vec<ProjectIndexEntry>),
    SearchHits(Vec<ProjectSearchHit>),
    GitAvailability(GitAvailability),
    GitStatus(GitStatusSnapshot),
    GitCommits(Vec<GitCommitSummary>),
    GitBranches(GitBranchesSnapshot),
    Diff { patch: String },
    GitCommitDetail(GitCommitDetail),
    GitFileDiff(GitFileDiffDetail),
    GitMutation(GitMutationResult),
    GitStashes(Vec<GitStashEntry>),
    GitTags(Vec<GitTagInfo>),
    GitRemotes(Vec<GitRemoteInfo>),
    GitPreview(GitActionPreview),
    GitRecoveryPoints(Vec<GitRecoveryPoint>),
    GitRecoveryRestored(GitRecoveryPoint),
}

/// Unified transport-independent interface for executing project operations.
pub trait ProjectAccess {
    fn execute(&self, request: ProjectRequest) -> Result<ProjectResponse, String>;
}

/// Direct local-filesystem & local-git implementation shared by Misty desktop and `misty-agents`.
#[derive(Debug, Clone)]
pub struct LocalProjectAccess {
    root: PathBuf,
}

impl LocalProjectAccess {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

impl ProjectAccess for LocalProjectAccess {
    fn execute(&self, request: ProjectRequest) -> Result<ProjectResponse, String> {
        let root = &self.root;
        match request {
            ProjectRequest::ListDir { relative } => {
                Ok(ProjectResponse::DirEntries(files::list_dir(root, &relative)?))
            }
            ProjectRequest::ReadFile { relative } => Ok(ProjectResponse::FileContent(
                files::read_file(root, &relative)?,
            )),
            ProjectRequest::WriteFile {
                relative,
                expected,
                content,
            } => {
                let revision =
                    files::write_file(root, &relative, expected.as_deref(), &content)?;
                Ok(ProjectResponse::Revision { revision })
            }
            ProjectRequest::CreateFile { relative, content } => {
                files::create_file(root, &relative, &content)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::CreateFolder { relative } => {
                files::create_folder(root, &relative)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::RenameEntry { from, to } => {
                files::rename_entry(root, &from, &to)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::DeleteEntry { relative } => {
                files::delete_entry(root, &relative)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::IndexFiles => Ok(ProjectResponse::Index(files::index_files(root)?)),
            ProjectRequest::SearchText { query, options } => Ok(ProjectResponse::SearchHits(
                files::search_text(root, &query, options)?,
            )),
            ProjectRequest::GitAvailability => {
                Ok(ProjectResponse::GitAvailability(git::check_git_availability()))
            }
            ProjectRequest::GitStatus => Ok(ProjectResponse::GitStatus(git_ops::git_status(root)?)),
            ProjectRequest::GitCommits {
                limit,
                offset,
                all,
                anchor,
            } => Ok(ProjectResponse::GitCommits(git_ops::git_commits(
                root,
                limit,
                offset,
                all,
                anchor.as_deref(),
            )?)),
            ProjectRequest::GitBranches => {
                Ok(ProjectResponse::GitBranches(git_ops::git_branches(root)?))
            }
            ProjectRequest::GitStage { paths } => {
                git_ops::git_stage(root, &paths)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::GitUnstage { paths } => {
                git_ops::git_unstage(root, &paths)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::GitWorkingDiff { scope } => Ok(ProjectResponse::Diff {
                patch: git_ops::git_working_diff(root, &scope)?,
            }),
            ProjectRequest::GitCommitDiff { sha, parent_number } => Ok(ProjectResponse::Diff {
                patch: git_ops::git_commit_diff(root, &sha, parent_number)?,
            }),
            ProjectRequest::GitCommitDetails { sha, parent_number } => Ok(
                ProjectResponse::GitCommitDetail(git_client::git_commit_details(
                    root,
                    &sha,
                    parent_number,
                )?),
            ),
            ProjectRequest::GitFileDiff { path, staged } => Ok(ProjectResponse::GitFileDiff(
                git_client::git_file_diff(root, &path, staged)?,
            )),
            ProjectRequest::GitSwitchBranch { name, create } => {
                git_ops::git_switch_branch(root, &name, create)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::GitBranchCreate {
                name,
                start_point,
                checkout,
            } => {
                git_client::git_branch_create(root, &name, start_point.as_deref(), checkout)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::GitBranchRename { old_name, new_name } => Ok(
                ProjectResponse::GitMutation(git_client::git_branch_rename(
                    root,
                    &old_name,
                    &new_name,
                )?),
            ),
            ProjectRequest::GitBranchDelete { name, force } => Ok(ProjectResponse::GitMutation(
                git_client::git_branch_delete(root, &name, force)?,
            )),
            ProjectRequest::GitCommitAmend { message, stage_all } => Ok(
                ProjectResponse::GitMutation(git_client::git_commit_amend(
                    root,
                    message.as_deref(),
                    stage_all,
                )?),
            ),
            ProjectRequest::GitFetch { remote, prune } => {
                git_client::git_fetch(root, remote.as_deref(), prune)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::GitMerge {
                source,
                no_ff,
                squash,
            } => Ok(ProjectResponse::GitMutation(git_client::git_merge(
                root, &source, no_ff, squash,
            )?)),
            ProjectRequest::GitMergeAbort => {
                git_client::git_merge_abort(root)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::GitStashList => {
                Ok(ProjectResponse::GitStashes(git_client::git_stash_list(root)?))
            }
            ProjectRequest::GitStashSave {
                message,
                include_untracked,
            } => Ok(ProjectResponse::GitMutation(git_client::git_stash_save(
                root,
                message.as_deref(),
                include_untracked,
            )?)),
            ProjectRequest::GitStashApply { index, pop } => Ok(ProjectResponse::GitMutation(
                git_client::git_stash_apply(root, index, pop)?,
            )),
            ProjectRequest::GitStashDrop { index } => Ok(ProjectResponse::GitMutation(
                git_client::git_stash_drop(root, index)?,
            )),
            ProjectRequest::GitTagsList => {
                Ok(ProjectResponse::GitTags(git_client::git_tags_list(root)?))
            }
            ProjectRequest::GitTagCreate {
                name,
                target,
                message,
            } => {
                git_client::git_tag_create(root, &name, target.as_deref(), message.as_deref())?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::GitTagDelete { name } => Ok(ProjectResponse::GitMutation(
                git_client::git_tag_delete(root, &name)?,
            )),
            ProjectRequest::GitRemotesList => Ok(ProjectResponse::GitRemotes(
                git_client::git_remotes_list(root)?,
            )),
            ProjectRequest::GitRemoteAdd { name, url } => {
                git_client::git_remote_add(root, &name, &url)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::GitRemoteRename { old_name, new_name } => {
                git_client::git_remote_rename(root, &old_name, &new_name)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::GitRemoteRemove { name } => {
                git_client::git_remote_remove(root, &name)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::GitPushSafe {
                remote,
                branch,
                force_with_lease,
                set_upstream,
            } => Ok(ProjectResponse::GitMutation(git_client::git_push_safe(
                root,
                remote.as_deref(),
                branch.as_deref(),
                force_with_lease,
                set_upstream,
            )?)),
            ProjectRequest::GitPreviewAction { preview } => Ok(ProjectResponse::GitPreview(
                git_recovery::preview_history_action(root, &preview)?,
            )),
            ProjectRequest::GitRecoveryList => Ok(ProjectResponse::GitRecoveryPoints(
                git_recovery::list_recovery_points(root)?,
            )),
            ProjectRequest::GitRecoveryUndo { id } => Ok(ProjectResponse::GitRecoveryRestored(
                git_recovery::undo_recovery_point(root, &id)?,
            )),
        }
    }
}
