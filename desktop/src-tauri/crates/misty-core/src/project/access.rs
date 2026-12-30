use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::project::copy::{self, FileOpResult};
use crate::project::disk;
use crate::project::file_ops::{self, ProjectBytes};
use crate::project::files::{
    self, ProjectDirEntry, ProjectFileContent, ProjectIndexEntry, ProjectSearchHit,
    ProjectSearchOptions,
};
use crate::project::find::{self, FoundItem};
use crate::project::forge;
use crate::project::git_client::{self, GitRemoteInfo};
use crate::project::git_commit_actions::{self, Change, CommitState, Outcome};
use crate::project::git_conflicts::{self, Conflict, Resolution};
use crate::project::git_ops::{
    self, CommitQuery, CommitSelection, GitBranchesSnapshot, GitCommitSummary, GitStatusSnapshot,
};
use crate::project::git_worktree::{self, GitWorktreeItem};
use crate::project::html_preview;
use crate::project::item_changes::{self, Mutation, MutationResult, Owner};
use crate::project::path::resolve_workspace_path;
use crate::project::repo_scripts::{self, MistyJsonConfig, MistyJsonHookReport};
use crate::project::run_files::RunFiles;
use crate::project::run_log::{self, RunSteps};
use crate::project::scrub;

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
    GitStatus,
    GitCommits {
        #[serde(default = "default_limit")]
        limit: u32,
        #[serde(default)]
        offset: u32,
        anchor: Option<String>,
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
    GitRemotesList,
    /// Brings one branch of `origin` up to date here, without touching any file.
    GitFetchBranch {
        branch: String,
    },
    GitPushSafe {
        #[serde(default)]
        set_upstream: bool,
    },
    GitWorktreeList,
    GitWorktreeAdd {
        path: String,
        branch: String,
        #[serde(default)]
        create_branch: bool,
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
    GitStatus(GitStatusSnapshot),
    GitCommits(Vec<GitCommitSummary>),
    GitBranches(GitBranchesSnapshot),
    Diff {
        patch: String,
    },
    GitReview(crate::project::git_review::GitReview),
    GitMutation {
        outcome: String,
    },
    GitRemotes(Vec<GitRemoteInfo>),
    GitWorktrees(Vec<GitWorktreeItem>),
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
            ProjectRequest::IndexFiles => Ok(ProjectResponse::Index(files::index_files(root)?)),
            ProjectRequest::SearchText { query, options } => Ok(ProjectResponse::SearchHits(
                files::search_text(root, &query, options, files::Listing::Project)?,
            )),
            ProjectRequest::GitStatus => Ok(ProjectResponse::GitStatus(git_ops::git_status(root)?)),
            ProjectRequest::GitCommits {
                limit,
                offset,
                anchor,
            } => Ok(ProjectResponse::GitCommits(git_ops::git_commits(
                root,
                &CommitQuery {
                    limit,
                    offset,
                    anchor: anchor.as_deref(),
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
            ProjectRequest::GitReview { scope, base } => Ok(ProjectResponse::GitReview(
                crate::project::git_review::git_review(root, &scope, base.as_deref())?,
            )),
            ProjectRequest::GitCommitDiff { sha, parent_number } => Ok(ProjectResponse::Diff {
                patch: git_ops::git_commit_diff(root, &sha, parent_number)?,
            }),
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
            ProjectRequest::GitRemotesList => Ok(ProjectResponse::GitRemotes(
                git_client::git_remotes_list(root)?,
            )),
            ProjectRequest::GitFetchBranch { branch } => {
                git_client::git_fetch_branch(root, &branch)?;
                Ok(ProjectResponse::Ok)
            }
            ProjectRequest::GitPushSafe { set_upstream } => {
                git_client::git_push(root, set_upstream)?;
                Ok(ProjectResponse::GitMutation {
                    outcome: "pushed".into(),
                })
            }
            ProjectRequest::GitWorktreeList => Ok(ProjectResponse::GitWorktrees(
                git_worktree::git_worktree_list(root)?,
            )),
            ProjectRequest::GitWorktreeAdd {
                path,
                branch,
                create_branch,
            } => {
                git_worktree::git_worktree_add(root, &path, &branch, create_branch)?;
                Ok(ProjectResponse::Ok)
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
