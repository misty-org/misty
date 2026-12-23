use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::copy::{self, FileOpResult};
use crate::disk;
use crate::file_ops::{self, ProjectBytes};
use crate::files::{
    self, ProjectDirEntry, ProjectFileContent, ProjectIndexEntry, ProjectSearchHit,
    ProjectSearchOptions,
};
use crate::find::{self, FoundItem};
use crate::forge;
use crate::git::{self, GitAvailability};
use crate::git_advanced::{
    self, GitBisectStatus, GitBlameLine, GitLfsStatus, GitLostCommit, GitSubmoduleItem,
    GitWorktreeItem,
};
use crate::git_client::{
    self, GitCommitDetail, GitFileDiffDetail, GitMutationResult, GitRemoteInfo, GitStashEntry,
    GitTagInfo, MergeOptions, PushOptions,
};
use crate::git_commit_actions::{self, Change, CommitState, Outcome};
use crate::git_conflicts::{self, Conflict, Resolution};
use crate::git_ops::{
    self, CommitQuery, CommitSelection, GitBranchesSnapshot, GitCommitSummary, GitStatusSnapshot,
};
use crate::git_pick;
use crate::git_preview::{self, GitActionPreview, GitPreviewRequest};
use crate::git_rebase::{self, GitRebaseStatus, GitRebaseStep};
use crate::git_recovery::{self, GitRecoveryPoint};
use crate::html_preview;
use crate::item_changes::{self, Mutation, MutationResult, Owner};
use crate::path::resolve_workspace_path;
use crate::repo_scripts::{self, MistyJsonConfig, MistyJsonHookReport};
use crate::run_files::RunFiles;
use crate::run_log::{self, RunSteps};
use crate::scrub;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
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
        /// The revision the text was read at, in place of the whole old text.
        #[serde(default)]
        expected_revision: Option<String>,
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
        #[serde(default)]
        expected: Option<String>,
    },
    DeleteEntry {
        relative: String,
    },
    TrashEntry {
        relative: String,
        #[serde(default)]
        expected: Option<String>,
    },
    ReadBytes {
        relative: String,
        #[serde(default)]
        offset: u64,
        #[serde(default)]
        length: Option<u64>,
    },
    /// Answers when the file differs from a revision, or after some seconds.
    WaitForChange {
        relative: String,
        revision: String,
    },
    /// Answers when an agent on this computer does something to this folder, or after some seconds.
    WaitForRuns {
        /// Where the last answer ended. Without it, the answer says where to start.
        #[serde(default)]
        after: Option<String>,
    },
    /// What files were before one of this computer's runs.
    RunFiles {
        run_id: String,
        #[serde(default)]
        paths: Vec<String>,
        /// Also asks for everything the run left different.
        #[serde(default)]
        ended: bool,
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
        #[serde(default)]
        search: Option<String>,
    },
    GitBranches,
    GitStage {
        paths: Vec<String>,
    },
    GitUnstage {
        paths: Vec<String>,
    },
    GitCommit {
        message: String,
        #[serde(default)]
        selection: Option<CommitSelection>,
        #[serde(default)]
        signed: bool,
    },
    GitPull,
    GitDiscard {
        path: String,
        #[serde(default)]
        untracked: bool,
    },
    GitWorkingDiff {
        #[serde(default = "default_scope")]
        scope: String,
    },
    /// Everything a review shows, with new files in it.
    GitReview {
        #[serde(default = "default_scope")]
        scope: String,
        #[serde(default)]
        base: Option<String>,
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
        /// The branch that receives the merge. The open one when missing.
        #[serde(default)]
        into: Option<String>,
        #[serde(default)]
        no_ff: bool,
        #[serde(default)]
        squash: bool,
    },
    GitCherryPick {
        sha: String,
    },
    GitRevert {
        sha: String,
    },
    /// Finishes the merge, rebase, cherry-pick or revert in progress.
    GitContinue,
    /// Stops the action in progress and goes back to where it started.
    GitStop,
    GitStashList,
    GitStashSave {
        message: Option<String>,
        #[serde(default)]
        include_untracked: bool,
    },
    GitStashApply {
        index: u32,
        /// The stash the person picked, in case the list moved.
        #[serde(default)]
        oid: Option<String>,
        #[serde(default)]
        pop: bool,
    },
    GitStashDrop {
        index: u32,
        #[serde(default)]
        oid: Option<String>,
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
    GitTagPush {
        name: String,
        #[serde(default)]
        remote: Option<String>,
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
        /// The remote's commit from the preview. A force push needs it.
        #[serde(default)]
        expected_remote_sha: Option<String>,
        #[serde(default)]
        set_upstream: bool,
    },
    GitPreviewAction {
        preview: GitPreviewRequest,
    },
    GitRecoveryList,
    GitRecoveryUndo {
        id: String,
        /// The preview's token, needed when the branch has newer commits.
        #[serde(default)]
        token: Option<String>,
    },
    GitRebasePlan {
        onto: String,
        #[serde(default)]
        branch: Option<String>,
    },
    GitRebaseStatus,
    GitRebaseStart {
        onto: String,
        #[serde(default)]
        branch: Option<String>,
        #[serde(default)]
        steps: Vec<GitRebaseStep>,
    },
    GitRebaseContinue,
    GitRebaseSkip,
    GitRebaseAbort,
    GitReset {
        target: String,
        mode: String,
    },
    GitFileBlame {
        relative: String,
    },
    GitFileHistory {
        relative: String,
        #[serde(default = "default_limit")]
        limit: u32,
    },
    GitBisectStatus,
    GitBisectStart {
        bad: String,
        good: String,
    },
    GitBisectMark {
        verdict: String,
    },
    GitBisectReset,
    GitWorktreeList,
    GitWorktreeAdd {
        path: String,
        branch: String,
        #[serde(default)]
        create_branch: bool,
    },
    GitWorktreeRemove {
        path: String,
        #[serde(default)]
        force: bool,
    },
    GitSubmodulesList,
    GitSubmodulesUpdate {
        #[serde(default = "default_true")]
        init: bool,
    },
    GitLfsStatus,
    GitLfsPull,
    GitLfsTrack {
        pattern: String,
    },
    GitLostCommits {
        #[serde(default = "default_limit")]
        limit: u32,
    },
    GitRecoverCommit {
        sha: String,
        branch_name: String,
    },
    /// An unmerged file as it is now.
    GitConflict {
        path: String,
    },
    GitResolveConflict {
        path: String,
        /// The revision the person saw.
        expected: String,
        resolution: Resolution,
    },
    GitCommitState,
    GitCommitAction {
        expected: CommitState,
        change: Change,
    },
    /// Changes items and answers with what undoes it.
    ChangeItems {
        change: Mutation,
    },
    /// Items for the `@` of a message.
    FindFiles {
        query: String,
    },
    /// An HTML file with what it uses inside it.
    HtmlPreview {
        relative: String,
    },
    /// Copies an item, named by its full path here, into a folder of the project.
    CopyItem {
        from: String,
        #[serde(default)]
        to: String,
    },
    RepoScripts,
    /// Allows the scripts of the version the person saw.
    TrustRepoScripts {
        file: String,
        sha256: String,
    },
    RunRepoScript {
        script: String,
    },
    /// Copies, links and runs what the repository wants in a new worktree.
    SetUpWorktree {
        path: String,
    },
    /// One of the commands in `forge/commands.rs`, with the sign-in this computer has.
    Forge {
        command: String,
        args: Value,
    },
}

fn default_true() -> bool {
    true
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
    Revision {
        revision: String,
    },
    Bytes(ProjectBytes),
    Changed {
        changed: bool,
    },
    RunSteps(RunSteps),
    RunFiles(Option<RunFiles>),
    Ok,
    Index(Vec<ProjectIndexEntry>),
    SearchHits(Vec<ProjectSearchHit>),
    GitAvailability(GitAvailability),
    GitStatus(GitStatusSnapshot),
    GitCommits(Vec<GitCommitSummary>),
    GitBranches(GitBranchesSnapshot),
    Diff {
        patch: String,
    },
    GitReview(crate::git_review::GitReview),
    GitCommitDetail(GitCommitDetail),
    GitFileDiff(GitFileDiffDetail),
    GitMutation(GitMutationResult),
    GitStashes(Vec<GitStashEntry>),
    GitTags(Vec<GitTagInfo>),
    GitRemotes(Vec<GitRemoteInfo>),
    GitPreview(GitActionPreview),
    GitRecoveryPoints(Vec<GitRecoveryPoint>),
    GitRebasePlan(Vec<GitRebaseStep>),
    GitRebaseStatus(GitRebaseStatus),
    GitBlame(Vec<GitBlameLine>),
    GitBisect(GitBisectStatus),
    GitWorktrees(Vec<GitWorktreeItem>),
    GitSubmodules(Vec<GitSubmoduleItem>),
    GitLfs(GitLfsStatus),
    GitLostCommits(Vec<GitLostCommit>),
    /// Nothing once the file is resolved.
    GitConflict(Option<Conflict>),
    GitCommitState(CommitState),
    GitCommitOutcome(Outcome),
    ItemsChanged(MutationResult),
    Forge(Value),
    Found(Vec<FoundItem>),
    Copied(FileOpResult),
    RepoScripts(Option<MistyJsonConfig>),
    WorktreeSetUp(MistyJsonHookReport),
    Text {
        text: String,
    },
}

/// Unified transport-independent interface for executing project operations.
pub trait ProjectAccess {
    fn execute(&self, request: ProjectRequest) -> Result<ProjectResponse, String>;
}

/// Whose changes a request makes. All of them come from the owner's own devices.
const ELSEWHERE: Owner<'static> = Owner {
    window: "elsewhere",
    account: "owner",
};

/// Direct local-filesystem & local-git implementation shared by Misty desktop and `misty-agents`.
#[derive(Debug, Clone)]
pub struct LocalProjectAccess {
    root: PathBuf,
    linked: Vec<PathBuf>,
}

impl LocalProjectAccess {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            linked: Vec::new(),
        }
    }

    /// The folders on this computer that are projects of their own, which a change to another
    /// project must not take along.
    pub fn with_linked(mut self, linked: Vec<PathBuf>) -> Self {
        self.linked = linked;
        self
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}

impl ProjectAccess for LocalProjectAccess {
    fn execute(&self, request: ProjectRequest) -> Result<ProjectResponse, String> {
        self.run(request).map_err(|err| scrub::words(&err))
    }
}

impl LocalProjectAccess {
    fn run(&self, request: ProjectRequest) -> Result<ProjectResponse, String> {
        let root = &self.root;
        match request {
            ProjectRequest::ListDir { relative } => Ok(ProjectResponse::DirEntries(
                files::list_dir(root, &relative)?,
            )),
            ProjectRequest::ReadFile { relative } => Ok(ProjectResponse::FileContent(
                files::read_file(root, &relative)?,
            )),
            ProjectRequest::WriteFile {
                relative,
                expected,
                expected_revision,
                content,
            } => {
                let revision = match (&expected, expected_revision) {
                    (None, Some(revision)) => {
                        file_ops::write_file_at(root, &relative, &revision, &content)?
                    }
                    _ => files::write_file(root, &relative, expected.as_deref(), &content)?,
                };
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
            ProjectRequest::RenameEntry { from, to, expected } => {
                file_ops::rename_entry(root, &from, &to, expected.as_deref())?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::TrashEntry { relative, expected } => {
                file_ops::trash_entry(root, &relative, expected.as_deref())?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::ReadBytes {
                relative,
                offset,
                length,
            } => Ok(ProjectResponse::Bytes(file_ops::read_bytes(
                root, &relative, offset, length,
            )?)),
            ProjectRequest::WaitForChange { relative, revision } => Ok(ProjectResponse::Changed {
                changed: file_ops::wait_for_change(root, &relative, &revision)?,
            }),
            ProjectRequest::WaitForRuns { after } => Ok(ProjectResponse::RunSteps(
                run_log::served()?.wait(root, after.as_deref()),
            )),
            ProjectRequest::RunFiles {
                run_id,
                paths,
                ended,
            } => Ok(ProjectResponse::RunFiles(
                run_log::served()?.files(root, &run_id, &paths, ended)?,
            )),
            ProjectRequest::DeleteEntry { relative } => {
                files::delete_entry(root, &relative)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::IndexFiles => Ok(ProjectResponse::Index(files::index_files(root)?)),
            ProjectRequest::SearchText { query, options } => Ok(ProjectResponse::SearchHits(
                files::search_text(root, &query, options, files::Listing::Editor)?,
            )),
            ProjectRequest::GitAvailability => Ok(ProjectResponse::GitAvailability(
                git::check_git_availability(),
            )),
            ProjectRequest::GitStatus => Ok(ProjectResponse::GitStatus(git_ops::git_status(root)?)),
            ProjectRequest::GitCommits {
                limit,
                offset,
                all,
                anchor,
                search,
            } => Ok(ProjectResponse::GitCommits(git_ops::git_commits(
                root,
                &CommitQuery {
                    limit,
                    offset,
                    all,
                    anchor: anchor.as_deref(),
                    search: search.as_deref(),
                },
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
            ProjectRequest::GitCommit {
                message,
                selection,
                signed,
            } => Ok(ProjectResponse::Text {
                text: git_ops::git_commit(root, &message, selection, signed)?,
            }),
            ProjectRequest::GitPull => Ok(ProjectResponse::Text {
                text: git_ops::git_pull(root)?,
            }),
            ProjectRequest::GitDiscard { path, untracked } => Ok(ProjectResponse::Text {
                text: git_ops::git_discard(root, &path, untracked)?,
            }),
            ProjectRequest::GitWorkingDiff { scope } => Ok(ProjectResponse::Diff {
                patch: git_ops::git_working_diff(root, &scope)?,
            }),
            ProjectRequest::GitReview { scope, base } => Ok(ProjectResponse::GitReview(
                crate::git_review::git_review(root, &scope, base.as_deref())?,
            )),
            ProjectRequest::GitCommitDiff { sha, parent_number } => Ok(ProjectResponse::Diff {
                patch: git_ops::git_commit_diff(root, &sha, parent_number)?,
            }),
            ProjectRequest::GitCommitDetails { sha, parent_number } => {
                Ok(ProjectResponse::GitCommitDetail(
                    git_client::git_commit_details(root, &sha, parent_number)?,
                ))
            }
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
            ProjectRequest::GitBranchRename { old_name, new_name } => {
                Ok(ProjectResponse::GitMutation(git_client::git_branch_rename(
                    root, &old_name, &new_name,
                )?))
            }
            ProjectRequest::GitBranchDelete { name, force } => Ok(ProjectResponse::GitMutation(
                git_client::git_branch_delete(root, &name, force)?,
            )),
            ProjectRequest::GitCommitAmend { message, stage_all } => {
                Ok(ProjectResponse::GitMutation(git_client::git_commit_amend(
                    root,
                    message.as_deref(),
                    stage_all,
                )?))
            }
            ProjectRequest::GitFetch { remote, prune } => {
                git_client::git_fetch(root, remote.as_deref(), prune)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::GitMerge {
                source,
                into,
                no_ff,
                squash,
            } => Ok(ProjectResponse::GitMutation(git_client::git_merge(
                root,
                &source,
                MergeOptions {
                    into: into.as_deref(),
                    no_ff,
                    squash,
                },
            )?)),
            ProjectRequest::GitCherryPick { sha } => Ok(ProjectResponse::GitMutation(
                git_pick::git_cherry_pick(root, &sha)?,
            )),
            ProjectRequest::GitRevert { sha } => Ok(ProjectResponse::GitMutation(
                git_pick::git_revert(root, &sha)?,
            )),
            ProjectRequest::GitContinue => {
                Ok(ProjectResponse::GitMutation(git_pick::git_continue(root)?))
            }
            ProjectRequest::GitStop => Ok(ProjectResponse::GitMutation(git_pick::git_stop(
                root, None,
            )?)),
            ProjectRequest::GitStashList => Ok(ProjectResponse::GitStashes(
                git_client::git_stash_list(root)?,
            )),
            ProjectRequest::GitStashSave {
                message,
                include_untracked,
            } => Ok(ProjectResponse::GitMutation(git_client::git_stash_save(
                root,
                message.as_deref(),
                include_untracked,
            )?)),
            ProjectRequest::GitStashApply { index, oid, pop } => Ok(ProjectResponse::GitMutation(
                git_client::git_stash_apply(root, index, oid.as_deref(), pop)?,
            )),
            ProjectRequest::GitStashDrop { index, oid } => Ok(ProjectResponse::GitMutation(
                git_client::git_stash_drop(root, index, oid.as_deref())?,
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
            ProjectRequest::GitTagPush { name, remote } => Ok(ProjectResponse::GitMutation(
                git_client::git_tag_push(root, &name, remote.as_deref())?,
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
            ProjectRequest::GitRemoteRemove { name } => Ok(ProjectResponse::GitMutation(
                git_client::git_remote_remove(root, &name)?,
            )),
            ProjectRequest::GitPushSafe {
                remote,
                branch,
                force_with_lease,
                expected_remote_sha,
                set_upstream,
            } => Ok(ProjectResponse::GitMutation(git_client::git_push(
                root,
                PushOptions {
                    remote: remote.as_deref(),
                    branch: branch.as_deref(),
                    force: force_with_lease,
                    expected: expected_remote_sha.as_deref(),
                    set_upstream,
                },
            )?)),
            ProjectRequest::GitPreviewAction { preview } => Ok(ProjectResponse::GitPreview(
                git_preview::preview_history_action(root, &preview)?,
            )),
            ProjectRequest::GitRecoveryList => Ok(ProjectResponse::GitRecoveryPoints(
                git_recovery::list_recovery_points(root)?,
            )),
            ProjectRequest::GitRecoveryUndo { id, token } => Ok(ProjectResponse::GitMutation(
                git_recovery::undo_recovery_point(root, &id, token.as_deref())?,
            )),
            ProjectRequest::GitRebasePlan { onto, branch } => Ok(ProjectResponse::GitRebasePlan(
                git_rebase::git_rebase_plan(root, &onto, branch.as_deref())?,
            )),
            ProjectRequest::GitRebaseStatus => Ok(ProjectResponse::GitRebaseStatus(
                git_rebase::git_rebase_status(root)?,
            )),
            ProjectRequest::GitRebaseStart {
                onto,
                branch,
                steps,
            } => Ok(ProjectResponse::GitMutation(git_rebase::git_rebase_start(
                root,
                &onto,
                branch.as_deref(),
                steps,
            )?)),
            ProjectRequest::GitRebaseContinue => Ok(ProjectResponse::GitMutation(
                git_rebase::git_rebase_continue(root)?,
            )),
            ProjectRequest::GitRebaseSkip => Ok(ProjectResponse::GitMutation(
                git_rebase::git_rebase_skip(root)?,
            )),
            ProjectRequest::GitRebaseAbort => Ok(ProjectResponse::GitMutation(
                git_rebase::git_rebase_abort(root)?,
            )),
            ProjectRequest::GitReset { target, mode } => Ok(ProjectResponse::GitMutation(
                git_rebase::git_reset(root, &target, &mode)?,
            )),
            ProjectRequest::GitFileBlame { relative } => Ok(ProjectResponse::GitBlame(
                git_advanced::git_file_blame(root, &relative)?,
            )),
            ProjectRequest::GitFileHistory { relative, limit } => Ok(ProjectResponse::GitCommits(
                git_advanced::git_file_history(root, &relative, limit)?,
            )),
            ProjectRequest::GitBisectStatus => Ok(ProjectResponse::GitBisect(
                git_advanced::git_bisect_status(root)?,
            )),
            ProjectRequest::GitBisectStart { bad, good } => Ok(ProjectResponse::GitBisect(
                git_advanced::git_bisect_start(root, &bad, &good)?,
            )),
            ProjectRequest::GitBisectMark { verdict } => Ok(ProjectResponse::GitBisect(
                git_advanced::git_bisect_mark(root, &verdict)?,
            )),
            ProjectRequest::GitBisectReset => Ok(ProjectResponse::GitBisect(
                git_advanced::git_bisect_reset(root)?,
            )),
            ProjectRequest::GitWorktreeList => Ok(ProjectResponse::GitWorktrees(
                git_advanced::git_worktree_list(root)?,
            )),
            ProjectRequest::GitWorktreeAdd {
                path,
                branch,
                create_branch,
            } => {
                git_advanced::git_worktree_add(root, &path, &branch, create_branch)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::GitWorktreeRemove { path, force } => Ok(ProjectResponse::GitMutation(
                git_advanced::git_worktree_remove(root, &path, force)?,
            )),
            ProjectRequest::GitSubmodulesList => Ok(ProjectResponse::GitSubmodules(
                git_advanced::git_submodules_list(root)?,
            )),
            ProjectRequest::GitSubmodulesUpdate { init } => Ok(ProjectResponse::Text {
                text: git_advanced::git_submodules_update(root, init)?,
            }),
            ProjectRequest::GitLfsStatus => {
                Ok(ProjectResponse::GitLfs(git_advanced::git_lfs_status(root)?))
            }
            ProjectRequest::GitLfsPull => Ok(ProjectResponse::Text {
                text: git_advanced::git_lfs_pull(root)?,
            }),
            ProjectRequest::GitLfsTrack { pattern } => Ok(ProjectResponse::Text {
                text: git_advanced::git_lfs_track(root, &pattern)?,
            }),
            ProjectRequest::GitLostCommits { limit } => Ok(ProjectResponse::GitLostCommits(
                git_advanced::git_lost_commits(root, limit)?,
            )),
            ProjectRequest::GitRecoverCommit { sha, branch_name } => {
                Ok(ProjectResponse::GitMutation(
                    git_advanced::git_recover_commit(root, &sha, &branch_name)?,
                ))
            }
            ProjectRequest::GitConflict { path } => Ok(ProjectResponse::GitConflict(Some(
                git_conflicts::inspect(root, &path)?,
            ))),
            ProjectRequest::GitResolveConflict {
                path,
                expected,
                resolution,
            } => Ok(ProjectResponse::GitConflict(git_conflicts::resolve(
                root,
                &path,
                &expected,
                resolution,
                || Ok(()),
            )?)),
            ProjectRequest::GitCommitState => Ok(ProjectResponse::GitCommitState(
                git_commit_actions::commit_state(root, |_| Ok(()))?,
            )),
            ProjectRequest::GitCommitAction { expected, change } => {
                Ok(ProjectResponse::GitCommitOutcome(
                    git_commit_actions::execute(root, expected, change, |_| Ok(()))?,
                ))
            }
            ProjectRequest::FindFiles { query } => Ok(ProjectResponse::Found(find::find_files(
                &disk::canonicalize(root).map_err(|_| "Workspace folder not found.")?,
                &query,
            ))),
            ProjectRequest::HtmlPreview { relative } => Ok(ProjectResponse::Text {
                text: html_preview::open(&resolve_workspace_path(root, &relative)?)?,
            }),
            ProjectRequest::CopyItem { from, to } => {
                let _saves = files::SAVES.lock().map_err(|_| item_changes::CHANGED)?;
                let _opened = disk::open_checked(root);
                Ok(ProjectResponse::Copied(copy::paste_from(
                    root,
                    &self.linked,
                    &from,
                    &to,
                )?))
            }
            ProjectRequest::RepoScripts => {
                Ok(ProjectResponse::RepoScripts(repo_scripts::read(root)?))
            }
            ProjectRequest::TrustRepoScripts { file, sha256 } => {
                repo_scripts::trust_as_shown(root, &file, &sha256)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::RunRepoScript { script } => {
                // It runs until it is stopped, and nothing here could stop it.
                if script == "dev" {
                    return Err("Run the dev script in a terminal on this computer.".into());
                }
                Ok(ProjectResponse::Text {
                    text: repo_scripts::run(root, &script)?,
                })
            }
            ProjectRequest::SetUpWorktree { path } => Ok(ProjectResponse::WorktreeSetUp(
                repo_scripts::set_up_worktree(root, &path)?,
            )),
            ProjectRequest::Forge { command, args } => {
                Ok(ProjectResponse::Forge(forge::call(root, &command, args)?))
            }
            ProjectRequest::ChangeItems { change } => {
                let _saves = files::SAVES.lock().map_err(|_| item_changes::CHANGED)?;
                let _opened = disk::open_checked(root);
                Ok(ProjectResponse::ItemsChanged(item_changes::apply(
                    ELSEWHERE,
                    root,
                    &change,
                    &self.linked,
                    &|| true,
                )?))
            }
        }
    }
}

#[cfg(test)]
#[path = "access_changes_tests.rs"]
mod changes_tests;
#[cfg(test)]
#[path = "access_tests.rs"]
mod tests;
