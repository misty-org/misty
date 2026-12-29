//! Clean local git clone and locked command runner for Bot code work (Milestone 6).
//!
//! - Prepares a standalone credential-stripped local clone of an authorized project
//!   (NOT a git worktree sharing `.git`).
//! - Strips remote URL credentials, disables `credential.helper`, neutralizes local
//!   git hooks (`core.hooksPath=/dev/null`), and checks out only the owner's chosen base branch.
//! - Detects edits to lockfiles or build/setup scripts and requires explicit diff approval.
//! - Runs commands & tests inside Misty's locked command sandbox (`crates/files/sandbox`
//!   Seatbelt on macOS, restricted environment everywhere) with network denied by default
//!   and secret env vars stripped.
//! - Detects Docker / Xcode / GUI tool failures and reports `"can't run here"` instead
//!   of loosening the lock.
//! - Records Misty-recorded proof facts (`exit_code`, `passed`, git diff stats).
//! - Reads what changed in a clone, and pushes it, through [`crate::host::job_copy`], never through the clone's own `.git`.
//! - Hard-refuses pushing to `main`/`master`/default branches and merging PRs; enforces
//!   draft PRs only for Bots.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::host::bot_jobs::{BotJobChange, BotJobChangeFile, RecordedFact};
use crate::host::bot_machine::{BotComputer, JobCommand};
use crate::host::job_copy::{command_home, pushed_to, JobCopy};

const DEFAULT_CMD_TIMEOUT: Duration = Duration::from_secs(300);
const MAX_OUTPUT_BYTES: usize = 64 * 1024;
const MAX_PATCH_BYTES: usize = 512 * 1024;
const MAX_REPORTED_FILES: usize = 200;
const CHANGE_META_FILE: &str = "change_meta.json";

/// Files whose modification requires explicit owner diff approval before setup/commands run.
const SENSITIVE_SETUP_FILES: &[&str] = &[
    "package.json",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
    "Cargo.toml",
    "Cargo.lock",
    "build.rs",
    "Makefile",
    "makefile",
    "GNUmakefile",
    "pyproject.toml",
    "poetry.lock",
    "uv.lock",
    "requirements.txt",
    "go.mod",
    "go.sum",
    "Gemfile",
    "Gemfile.lock",
    "justfile",
    "Taskfile.yml",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeWorkError {
    ProtectedBranch(String),
    DraftPrRequired,
    MergeDisallowed,
    SetupApprovalRequired {
        changed_files: Vec<String>,
    },
    CannotRunHere(String),
    /// The Bot's own computer couldn't run it, or nobody knows how far it came.
    OwnComputer {
        why: String,
        may_have_run: bool,
    },
    InvalidArgs(String),
    GitFailed(String),
    Io(String),
}

impl CodeWorkError {
    /// Nobody can say whether the command ran.
    pub(crate) fn may_have_run(&self) -> bool {
        matches!(
            self,
            Self::OwnComputer {
                may_have_run: true,
                ..
            }
        )
    }
}

impl std::fmt::Display for CodeWorkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ProtectedBranch(branch) => write!(
                f,
                "Bots can never push to protected branch '{branch}'. Use a feature branch instead."
            ),
            Self::DraftPrRequired => {
                write!(f, "Bots may only open draft pull requests (draft: true).")
            }
            Self::MergeDisallowed => {
                write!(f, "Merging pull requests is permanently disallowed for Bots.")
            }
            Self::SetupApprovalRequired { changed_files } => write!(
                f,
                "Lockfile or setup script changed ({}); owner diff approval is required before running setup.",
                changed_files.join(", ")
            ),
            Self::CannotRunHere(why) => write!(f, "can't run here: {why}"),
            Self::OwnComputer { why, .. } => write!(f, "{why}"),
            Self::InvalidArgs(why) => write!(f, "Invalid command arguments: {why}"),
            Self::GitFailed(why) => write!(f, "Git error: {why}"),
            Self::Io(why) => write!(f, "I/O error: {why}"),
        }
    }
}

impl std::error::Error for CodeWorkError {}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanClone {
    pub clone_dir: PathBuf,
    pub branch: String,
    pub base_branch: String,
    pub base_commit: String,
    pub setup_file_hashes: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobChangeMeta {
    pub project_id: String,
    pub project: String,
    pub source_repo: PathBuf,
    pub branch: String,
    pub base_branch: String,
    pub base_commit: String,
    #[serde(default)]
    pub pushed: bool,
    #[serde(default)]
    pub pr_url: String,
}

#[derive(Debug, Clone)]
pub struct LockedCommandRequest {
    /// The one folder the command may change.
    pub clone_dir: PathBuf,
    /// The folder in it that the command starts in, when it isn't that folder itself.
    pub work_dir: Option<PathBuf>,
    pub argv: Vec<String>,
    pub is_test: bool,
    pub network_hosts: Vec<String>,
    pub timeout: Option<Duration>,
    /// When false, running a command after lockfile/setup-script edits returns `SetupApprovalRequired`.
    pub setup_diff_approved: bool,
    pub baseline_setup_hashes: BTreeMap<String, String>,
    /// The Bot's own computer, when its signed card says that it has one. The command then runs there or not at all.
    pub(crate) computer: Option<BotComputer>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandOutcome {
    pub exit_code: i32,
    pub passed: bool,
    pub stdout: String,
    pub stderr: String,
    pub diff_stat: String,
    pub proof_fact: RecordedFact,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchPushOutcome {
    pub branch: String,
    pub remote: String,
    /// The commit that is there now.
    pub commit: String,
    pub stdout: String,
    pub stderr: String,
    pub proof_fact: RecordedFact,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DraftPrOutcome {
    pub forge: String,
    pub branch: String,
    pub draft: bool,
    pub url: Option<String>,
    pub stdout: String,
    pub stderr: String,
    pub proof_fact: RecordedFact,
}

fn now_iso() -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    crate::host::cron::iso(ms)
}

pub(crate) fn git_cmd() -> Command {
    let mut cmd = crate::host::terminal::noninteractive_process::command("git");
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    cmd.stdin(Stdio::null());
    cmd
}

/// Strips embedded username/password credentials from an HTTPS/HTTP git remote URL.
pub fn strip_url_credentials(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Ok(mut parsed) = url::Url::parse(trimmed) {
        if !parsed.username().is_empty() || parsed.password().is_some() {
            let _ = parsed.set_username("");
            let _ = parsed.set_password(None);
            return parsed.to_string();
        }
    }
    trimmed.to_owned()
}

/// Builds a unique per-job branch name (`misty/bot/<slug>-<short_id>`) so two concurrent
/// Bot jobs on different conversations never collide and `main` is never touched.
pub fn bot_job_branch_name(base_branch: &str, job_id: &str) -> String {
    let slug: String = base_branch
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .chars()
        .take(20)
        .collect();
    let slug = if slug.is_empty() {
        "work"
    } else {
        slug.as_str()
    };
    let short_id: String = job_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .rev()
        .take(8)
        .collect::<String>()
        .chars()
        .rev()
        .collect::<String>()
        .to_ascii_lowercase();
    let suffix = if short_id.is_empty() {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("{secs:x}")
    } else {
        short_id
    };
    format!("misty/bot/{slug}-{suffix}")
}

/// Prepares a standalone credential-stripped local clone of `source_repo` into `dest_dir`
/// on a dedicated per-job branch forked from `base_branch` (NEVER a worktree sharing `.git`).
#[cfg(test)]
pub(crate) fn prepare_clean_clone(
    source_repo: &Path,
    dest_dir: &Path,
    base_branch: &str,
) -> Result<CleanClone, CodeWorkError> {
    prepare_clean_clone_for_job(source_repo, dest_dir, base_branch, "job")
}

/// Prepares a standalone credential-stripped local clone of `source_repo` into `dest_dir`
/// and checks out a dedicated per-job branch (`misty/bot/<slug>-<short_id>`).
pub(crate) fn prepare_clean_clone_for_job(
    source_repo: &Path,
    dest_dir: &Path,
    base_branch: &str,
    job_id: &str,
) -> Result<CleanClone, CodeWorkError> {
    let base_branch = base_branch.trim();
    if base_branch.is_empty()
        || base_branch.starts_with('-')
        || base_branch.chars().any(char::is_whitespace)
    {
        return Err(CodeWorkError::InvalidArgs(
            "Invalid base branch name.".into(),
        ));
    }
    JobCopy::remove(dest_dir).map_err(|e| CodeWorkError::Io(e.to_string()))?;
    if let Some(parent) = dest_dir.parent() {
        std::fs::create_dir_all(parent).map_err(|e| CodeWorkError::Io(e.to_string()))?;
    }

    // `--no-local` forces full object copy without hardlinking `.git/objects` to source repo.
    // Files kept in Git LFS stay the short notes they are in Git, or each would look changed.
    let clone_out = git_cmd()
        .env("GIT_LFS_SKIP_SMUDGE", "1")
        .args([
            "clone",
            "--no-local",
            "--single-branch",
            "--branch",
            base_branch,
            "--config",
            "core.hooksPath=/dev/null",
            "--config",
            "credential.helper=",
        ])
        .arg(source_repo)
        .arg(dest_dir)
        .output()
        .map_err(|e| CodeWorkError::GitFailed(e.to_string()))?;
    if !clone_out.status.success() {
        return Err(CodeWorkError::GitFailed(
            String::from_utf8_lossy(&clone_out.stderr).trim().to_owned(),
        ));
    }

    // Verify the clone has its own `.git` directory (NOT a worktree `.git` pointer file).
    let dot_git = dest_dir.join(".git");
    if !dot_git.is_dir() {
        return Err(CodeWorkError::GitFailed(
            "Clean clone must own a standalone .git directory.".into(),
        ));
    }

    // Strip any credentials from origin URL and lock git config inside the clone.
    let origin_raw = git_cmd()
        .arg("-C")
        .arg(dest_dir)
        .args(["config", "--get", "remote.origin.url"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default();
    if !origin_raw.is_empty() {
        let clean_url = strip_url_credentials(&origin_raw);
        let _ = git_cmd()
            .arg("-C")
            .arg(dest_dir)
            .args(["remote", "set-url", "origin", &clean_url])
            .output();
    }
    let _ = git_cmd()
        .arg("-C")
        .arg(dest_dir)
        .args(["config", "--local", "credential.helper", ""])
        .output();
    let _ = git_cmd()
        .arg("-C")
        .arg(dest_dir)
        .args(["config", "--local", "core.hooksPath", "/dev/null"])
        .output();

    // Fork a dedicated per-job branch so concurrent Bot conversations never collide
    // and the base/main branch is never touched directly.
    let branch = bot_job_branch_name(base_branch, job_id);
    let checkout_out = git_cmd()
        .arg("-C")
        .arg(dest_dir)
        .args(["checkout", "-b", &branch])
        .output()
        .map_err(|e| CodeWorkError::GitFailed(e.to_string()))?;
    if !checkout_out.status.success() {
        return Err(CodeWorkError::GitFailed(
            String::from_utf8_lossy(&checkout_out.stderr)
                .trim()
                .to_owned(),
        ));
    }

    let rev = git_cmd()
        .arg("-C")
        .arg(dest_dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .map_err(|e| CodeWorkError::GitFailed(e.to_string()))?;
    let base_commit = String::from_utf8_lossy(&rev.stdout).trim().to_owned();
    let setup_file_hashes = hash_setup_files(dest_dir);
    JobCopy::of(dest_dir).keep()?;

    Ok(CleanClone {
        clone_dir: std::fs::canonicalize(dest_dir).unwrap_or_else(|_| dest_dir.to_path_buf()),
        branch,
        base_branch: base_branch.to_owned(),
        base_commit,
        setup_file_hashes,
    })
}

pub(crate) fn save_change_meta(
    scratch_dir: &Path,
    meta: &JobChangeMeta,
) -> Result<(), CodeWorkError> {
    let bytes = serde_json::to_vec_pretty(meta).map_err(|e| CodeWorkError::Io(e.to_string()))?;
    std::fs::write(scratch_dir.join(CHANGE_META_FILE), bytes)
        .map_err(|e| CodeWorkError::Io(e.to_string()))
}

pub(crate) fn load_change_meta(scratch_dir: &Path) -> Result<JobChangeMeta, CodeWorkError> {
    let raw = std::fs::read(scratch_dir.join(CHANGE_META_FILE))
        .map_err(|e| CodeWorkError::Io(e.to_string()))?;
    serde_json::from_slice(&raw).map_err(|e| CodeWorkError::Io(e.to_string()))
}

fn parse_name_status_z(bytes: &[u8]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let parts: Vec<&[u8]> = bytes.split(|&b| b == 0).collect();
    let mut i = 0;
    while i < parts.len() {
        let code = String::from_utf8_lossy(parts[i]);
        if code.is_empty() {
            i += 1;
            continue;
        }
        let first = code.chars().next().unwrap_or('M');
        if matches!(first, 'R' | 'C') {
            if i + 2 < parts.len() {
                let new_path = String::from_utf8_lossy(parts[i + 2]).into_owned();
                if !new_path.is_empty() {
                    let status = if first == 'R' { "renamed" } else { "added" };
                    out.insert(new_path, status.to_owned());
                }
            }
            i += 3;
        } else {
            if i + 1 < parts.len() {
                let path = String::from_utf8_lossy(parts[i + 1]).into_owned();
                if !path.is_empty() {
                    let status = match first {
                        'A' => "added",
                        'D' => "deleted",
                        _ => "changed",
                    };
                    out.insert(path, status.to_owned());
                }
            }
            i += 2;
        }
    }
    out
}

fn parse_numstat_z(bytes: &[u8]) -> BTreeMap<String, (u64, u64)> {
    let mut out = BTreeMap::new();
    let parts: Vec<&[u8]> = bytes.split(|&b| b == 0).collect();
    let mut i = 0;
    while i < parts.len() {
        let entry = String::from_utf8_lossy(parts[i]);
        if entry.is_empty() {
            i += 1;
            continue;
        }
        let mut fields = entry.splitn(3, '\t');
        let add = fields
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let del = fields
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let path_part = fields.next().unwrap_or("");
        if path_part.is_empty() {
            // Rename format in `git diff --numstat -z`: `<add>\t<del>\t\0<old>\0<new>\0`.
            if i + 2 < parts.len() {
                let new_path = String::from_utf8_lossy(parts[i + 2]).into_owned();
                if !new_path.is_empty() {
                    out.insert(new_path, (add, del));
                }
            }
            i += 3;
        } else {
            out.insert(path_part.to_owned(), (add, del));
            i += 1;
        }
    }
    out
}

/// Everything that changed in a Bot job's clean clone since `base_commit`, committed there or not:
/// `(BotJobChange, patch, patch_cut)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn inspect_job_change(
    repo_dir: &Path,
    project_id: &str,
    project: &str,
    branch: &str,
    base_branch: &str,
    base_commit: &str,
    pushed: bool,
    pr_url: &str,
) -> Result<(BotJobChange, String, bool), CodeWorkError> {
    let copy = JobCopy::of(repo_dir);
    if !copy.is_there() {
        return Err(CodeWorkError::GitFailed(
            "Bot project clean copy is missing.".into(),
        ));
    }
    let base = if base_commit.is_empty() {
        copy.started_at()?
    } else {
        base_commit.to_owned()
    };
    let changes = copy.changes(&base, MAX_PATCH_BYTES)?;
    let counts = parse_numstat_z(&changes.counts);
    let all: Vec<BotJobChangeFile> = parse_name_status_z(&changes.names)
        .into_iter()
        .map(|(path, status)| {
            let (additions, deletions) = counts.get(&path).copied().unwrap_or((0, 0));
            BotJobChangeFile {
                path,
                status,
                additions,
                deletions,
            }
        })
        .collect();
    let sum = |of: fn(&BotJobChangeFile) -> u64| all.iter().map(of).fold(0, u64::saturating_add);
    Ok((
        BotJobChange {
            project_id: project_id.to_owned(),
            project: project.to_owned(),
            branch: branch.to_owned(),
            base_branch: base_branch.to_owned(),
            commit: copy.commit_of(&base),
            tree: changes.tree,
            files_total: all.len(),
            additions: sum(|file| file.additions),
            deletions: sum(|file| file.deletions),
            files: all.into_iter().take(MAX_REPORTED_FILES).collect(),
            pushed,
            pr_url: pr_url.to_owned(),
        },
        changes.patch,
        changes.cut,
    ))
}

/// Commits everything that changed in a Bot's clean copy (checking it for secrets first) and pushes it as `branch` to
/// where the owner's project is pushed. Never to a protected branch, and never forced.
pub(crate) fn push_job_change(
    repo_dir: &Path,
    meta: &JobChangeMeta,
    branch: &str,
    title: Option<&str>,
    protected: &[String],
) -> Result<BranchPushOutcome, CodeWorkError> {
    push_seen_change(repo_dir, meta, branch, title, None, protected)
}

fn push_seen_change(
    repo_dir: &Path,
    meta: &JobChangeMeta,
    branch: &str,
    title: Option<&str>,
    seen: Option<&str>,
    protected: &[String],
) -> Result<BranchPushOutcome, CodeWorkError> {
    validate_branch_push(branch, protected)?;
    validate_branch_push(branch, std::slice::from_ref(&meta.base_branch))?;
    never_the_main_branch(&meta.source_repo, branch)?;
    let branch = branch.trim();
    let copy = JobCopy::of(repo_dir);
    if !copy.is_there() {
        return Err(CodeWorkError::GitFailed(
            "Bot project clean copy is missing.".into(),
        ));
    }
    let commit = copy.commit(&meta.base_commit, title, seen)?;
    let out = copy.push(&meta.source_repo, &commit, branch)?;
    Ok(pushed_outcome(branch, commit, &out))
}

fn pushed_outcome(branch: &str, commit: String, out: &std::process::Output) -> BranchPushOutcome {
    let stderr = truncate_utf8(&out.stderr, MAX_OUTPUT_BYTES);
    BranchPushOutcome {
        branch: branch.to_owned(),
        remote: "origin".to_owned(),
        commit,
        stdout: truncate_utf8(&out.stdout, MAX_OUTPUT_BYTES),
        proof_fact: RecordedFact {
            id: String::new(),
            at: now_iso(),
            kind: "command".into(),
            summary: format!("git push origin HEAD:refs/heads/{branch}"),
            exit_code: Some(0),
            passed: Some(true),
            url: None,
            details: (!stderr.trim().is_empty()).then(|| stderr.trim().to_owned()),
            data: None,
        },
        stderr,
    }
}

/// Pushes a Bot's change to the job's own branch and, when asked, opens a DRAFT pull request for it (NEVER merges).
/// `seen` is the tree its owner looked at, and nothing else is pushed. `is_out` runs once the branch is pushed, for
/// opening the pull request can still fail.
pub(crate) fn commit_and_push_job_change(
    repo_dir: &Path,
    meta: &JobChangeMeta,
    seen: Option<&str>,
    pull_request: Option<(&str, &str)>,
    is_out: impl FnOnce(),
) -> Result<(String, String), CodeWorkError> {
    let default_branches = [meta.base_branch.clone()];
    let title = pull_request.map(|(title, _)| title);
    let pushed = push_seen_change(repo_dir, meta, &meta.branch, title, seen, &default_branches)?;
    is_out();
    let commit_sha = pushed.commit;

    let mut pr_url = meta.pr_url.clone();
    if let Some((title, body)) = pull_request {
        let pr = create_draft_pr(
            &meta.source_repo,
            &meta.branch,
            Some(&meta.base_branch),
            title,
            body,
            &default_branches,
        )?;
        if let Some(url) = pr.url {
            pr_url = url;
        }
    }

    Ok((commit_sha, pr_url))
}

/// Computes SHA-256 digests of lockfiles & setup scripts in `clone_dir`.
pub fn hash_setup_files(clone_dir: &Path) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for name in SENSITIVE_SETUP_FILES {
        let path = clone_dir.join(name);
        // A command may have put a link or a pipe there, and reading a pipe never ends.
        if !std::fs::symlink_metadata(&path).is_ok_and(|there| there.is_file()) {
            if std::fs::symlink_metadata(&path).is_ok() {
                map.insert((*name).to_owned(), "not a file".to_owned());
            }
            continue;
        }
        if let Ok(bytes) = std::fs::read(&path) {
            map.insert((*name).to_owned(), hex::encode(Sha256::digest(&bytes)));
        }
    }
    map
}

/// Detects added, removed, or modified lockfiles/setup scripts since `baseline`.
pub fn detect_setup_script_or_lockfile_edits(
    clone_dir: &Path,
    baseline: &BTreeMap<String, String>,
) -> Vec<String> {
    let current = hash_setup_files(clone_dir);
    let mut changed = Vec::new();
    for (file, hash) in &current {
        if baseline.get(file) != Some(hash) {
            changed.push(file.clone());
        }
    }
    for file in baseline.keys() {
        if !current.contains_key(file) {
            changed.push(file.clone());
        }
    }
    changed.sort();
    changed
}

/// Detects Docker, Xcode/Simulator, or GUI window-server failures that cannot run inside
/// Misty's locked sandbox, so Misty reports `"can't run here"` instead of loosening the lock.
pub fn detect_cannot_run_here(program: &str, stderr: &str, stdout: &str) -> Option<String> {
    let combined = format!("{stderr}\n{stdout}").to_ascii_lowercase();
    let prog = Path::new(program)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(program)
        .to_ascii_lowercase();

    if prog == "docker"
        || prog == "docker-compose"
        || combined.contains("cannot connect to the docker daemon")
        || combined.contains("/var/run/docker.sock")
    {
        return Some("Docker daemon access is blocked inside Misty's command lock.".into());
    }
    if prog == "xcodebuild"
        || prog == "xcrun"
        || combined.contains("coresimulator")
        || combined.contains("xcodeservice")
        || combined.contains("unable to boot the simulator")
    {
        return Some(
            "Xcode / Simulator tools require host services blocked by Misty's lock.".into(),
        );
    }
    if combined.contains("cannot open display")
        || combined.contains("windowserver")
        || combined.contains("nsinternalinconsistencyexception")
        || combined.contains("no gui display")
    {
        return Some(
            "GUI application tools cannot run inside Misty's headless command lock.".into(),
        );
    }
    None
}

/// Hard-refuses pushing to `main`, `master`, or any configured default branch.
pub fn validate_branch_push(
    branch: &str,
    default_branches: &[String],
) -> Result<(), CodeWorkError> {
    let clean = branch.trim();
    if clean.is_empty() || clean.starts_with('-') || clean.chars().any(char::is_whitespace) {
        return Err(CodeWorkError::InvalidArgs("Invalid branch name.".into()));
    }
    let lower = clean.to_ascii_lowercase();
    let protected = lower == "main"
        || lower == "master"
        || default_branches
            .iter()
            .any(|b| b.eq_ignore_ascii_case(clean));
    if protected {
        return Err(CodeWorkError::ProtectedBranch(clean.to_owned()));
    }
    Ok(())
}

/// Refuses the branch the repository itself calls its main one, whatever it is named. The server it is pushed to is
/// asked, and what this copy remembers of it counts when that can't be reached.
fn never_the_main_branch(repo: &Path, branch: &str) -> Result<(), CodeWorkError> {
    let git = |args: &[&str]| {
        git_cmd()
            .arg("-C")
            .arg(repo)
            .args(args)
            .output()
            .ok()
            .filter(|said| said.status.success())
            .map(|said| String::from_utf8_lossy(&said.stdout).into_owned())
    };
    let place = pushed_to(repo).unwrap_or_else(|| "origin".to_owned());
    let said = git(&["ls-remote", "--symref", "--", &place, "HEAD"]).and_then(|said| {
        said.lines()
            .find_map(|line| line.strip_prefix("ref: refs/heads/"))
            .and_then(|rest| rest.split_whitespace().next())
            .map(str::to_owned)
    });
    let main = said.or_else(|| {
        git(&["symbolic-ref", "refs/remotes/origin/HEAD"])?
            .trim()
            .strip_prefix("refs/remotes/origin/")
            .map(str::to_owned)
    });
    validate_branch_push(branch, main.as_slice())
}

/// Enforces non-main branch + draft PR only (`draft == true`).
pub fn validate_pr_create(
    branch: &str,
    default_branches: &[String],
    draft: bool,
) -> Result<(), CodeWorkError> {
    validate_branch_push(branch, default_branches)?;
    if !draft {
        return Err(CodeWorkError::DraftPrRequired);
    }
    Ok(())
}

/// Hard-refuses PR merging for Bots.
pub fn validate_pr_merge() -> Result<(), CodeWorkError> {
    Err(CodeWorkError::MergeDisallowed)
}

/// Returns `"gitlab"` when `remote_url` points to a GitLab host, otherwise `"github"`.
pub fn detect_forge_kind(remote_url: &str) -> &'static str {
    let lower = remote_url.trim().to_ascii_lowercase();
    if let Ok(parsed) = url::Url::parse(&lower) {
        if parsed
            .host_str()
            .is_some_and(|host| host == "gitlab.com" || host.contains("gitlab"))
        {
            return "gitlab";
        }
        return "github";
    }
    // Handle SCP-style SSH URLs like `git@gitlab.com:org/repo.git`.
    let host_part = lower
        .split_once('@')
        .map(|(_, rest)| rest)
        .unwrap_or(&lower)
        .split(':')
        .next()
        .unwrap_or("");
    if host_part == "gitlab.com" || host_part.contains("gitlab") {
        "gitlab"
    } else {
        "github"
    }
}

fn first_http_url(text: &str) -> Option<String> {
    text.split_whitespace()
        .find(|tok| tok.starts_with("https://") || tok.starts_with("http://"))
        .map(|tok| tok.trim_end_matches([')', ']', '.', ',', ';']).to_owned())
}

/// Validates and pushes `HEAD` in `repo_dir` to `origin` under `refs/heads/<branch>`
/// non-interactively. Permanently refuses `main`, `master`, and any configured default branch.
pub(crate) fn push_working_branch(
    repo_dir: &Path,
    branch: &str,
    default_branches: &[String],
) -> Result<BranchPushOutcome, CodeWorkError> {
    validate_branch_push(branch, default_branches)?;
    never_the_main_branch(repo_dir, branch)?;
    let branch = branch.trim();
    let refspec = format!("HEAD:refs/heads/{branch}");
    let out = git_cmd()
        .arg("-C")
        .arg(repo_dir)
        .args(["push", "origin", &refspec])
        .output()
        .map_err(|e| CodeWorkError::GitFailed(e.to_string()))?;
    if !out.status.success() {
        let stderr = truncate_utf8(&out.stderr, MAX_OUTPUT_BYTES);
        let stdout = truncate_utf8(&out.stdout, MAX_OUTPUT_BYTES);
        let msg = if stderr.trim().is_empty() {
            stdout.trim().to_owned()
        } else {
            stderr.trim().to_owned()
        };
        return Err(CodeWorkError::GitFailed(format!("git push failed: {msg}")));
    }
    let commit = git_cmd()
        .arg("-C")
        .arg(repo_dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .map(|said| String::from_utf8_lossy(&said.stdout).trim().to_owned())
        .unwrap_or_default();
    Ok(pushed_outcome(branch, commit, &out))
}

/// Validates and opens a DRAFT pull/merge request via `gh` (GitHub) or `glab` (GitLab)
/// inside `repo_dir`, the owner's own project: both start Git there, by the settings of that folder. Permanently refuses protected branches and non-draft PRs.
pub(crate) fn create_draft_pr(
    repo_dir: &Path,
    branch: &str,
    base_branch: Option<&str>,
    title: &str,
    body: &str,
    default_branches: &[String],
) -> Result<DraftPrOutcome, CodeWorkError> {
    validate_pr_create(branch, default_branches, true)?;
    let branch = branch.trim();
    let title = title.trim();
    if title.is_empty() {
        return Err(CodeWorkError::InvalidArgs(
            "Pull request title cannot be empty.".into(),
        ));
    }
    let remote_url = pushed_to(repo_dir).unwrap_or_default();
    let forge = detect_forge_kind(&remote_url);
    let base = base_branch.map(str::trim).filter(|s| !s.is_empty());

    let mut cmd = if forge == "gitlab" {
        let mut c = crate::host::terminal::noninteractive_process::command("glab");
        c.args(["mr", "create", "--draft", "--source-branch", branch]);
        if let Some(target) = base {
            c.args(["--target-branch", target]);
        }
        c.args(["--title", title, "--description", body, "--yes"]);
        c
    } else {
        let mut c = crate::host::terminal::noninteractive_process::command("gh");
        c.args(["pr", "create", "--draft", "--head", branch]);
        if let Some(target) = base {
            c.args(["--base", target]);
        }
        c.args(["--title", title, "--body", body]);
        c
    };
    cmd.current_dir(repo_dir).stdin(Stdio::null());

    let out = cmd.output().map_err(|e| {
        CodeWorkError::GitFailed(format!(
            "Could not run `{}` CLI to open draft PR: {e}",
            if forge == "gitlab" { "glab" } else { "gh" }
        ))
    })?;
    let stdout = truncate_utf8(&out.stdout, MAX_OUTPUT_BYTES);
    let stderr = truncate_utf8(&out.stderr, MAX_OUTPUT_BYTES);
    if !out.status.success() {
        let msg = if stderr.trim().is_empty() {
            stdout.trim().to_owned()
        } else {
            stderr.trim().to_owned()
        };
        return Err(CodeWorkError::GitFailed(format!(
            "Draft PR creation failed: {msg}"
        )));
    }
    let url = first_http_url(&stdout).or_else(|| first_http_url(&stderr));
    let proof_fact = RecordedFact {
        id: String::new(),
        at: now_iso(),
        kind: "command".into(),
        summary: format!("Opened draft PR for branch {branch}"),
        exit_code: Some(0),
        passed: Some(true),
        url: url.clone(),
        details: Some(title.to_owned()),
        data: None,
    };
    Ok(DraftPrOutcome {
        forge: forge.to_owned(),
        branch: branch.to_owned(),
        draft: true,
        url,
        stdout,
        stderr,
        proof_fact,
    })
}

/// Executes a command or test suite inside Misty's cross-platform OS command lock
/// (`misty_core::files::sandbox::command_lock`: macOS Seatbelt, Linux Landlock+seccomp, Windows trial)
/// on `req.clone_dir`, checking for unapproved lockfile/script edits, detecting
/// Docker/Xcode/GUI failures, and recording Misty-recorded proof facts with exit code and diff stats.
#[cfg(test)]
pub(crate) fn run_locked_command(
    req: &LockedCommandRequest,
) -> Result<CommandOutcome, CodeWorkError> {
    run_locked_command_until(req, &std::sync::atomic::AtomicBool::new(false))
}

/// Like [`run_locked_command`], and kills the command with everything it started once `stopped` turns true.
pub(crate) fn run_locked_command_until(
    req: &LockedCommandRequest,
    stopped: &std::sync::atomic::AtomicBool,
) -> Result<CommandOutcome, CodeWorkError> {
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (req, stopped, in_own_computer);
        return Err(CodeWorkError::CannotRunHere(
            "Misty's command lock is not available on Windows yet. Offer an ordinary agent instead."
                .into(),
        ));
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let Some((program, args)) = req.argv.split_first() else {
            return Err(CodeWorkError::InvalidArgs("Command argv is empty.".into()));
        };
        if !req.setup_diff_approved && !req.baseline_setup_hashes.is_empty() {
            let changed =
                detect_setup_script_or_lockfile_edits(&req.clone_dir, &req.baseline_setup_hashes);
            if !changed.is_empty() {
                return Err(CodeWorkError::SetupApprovalRequired {
                    changed_files: changed,
                });
            }
        }
        let timeout_secs = req.timeout.unwrap_or(DEFAULT_CMD_TIMEOUT).as_secs().max(1);
        let (exit_code, stdout, stderr) = match &req.computer {
            Some(computer) => in_own_computer(computer, req, timeout_secs, stopped)?,
            None => in_the_lock(program, args, req, timeout_secs, stopped)?,
        };
        let copy = JobCopy::of(&req.clone_dir);
        let diff_stat = if copy.is_there() {
            copy.started_at()
                .and_then(|from| copy.stat(&from))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let summary = req.argv.join(" ");
        let proof_fact = RecordedFact {
            id: String::new(),
            at: now_iso(),
            kind: if req.is_test {
                "test".into()
            } else {
                "command".into()
            },
            summary,
            exit_code: Some(exit_code),
            passed: Some(exit_code == 0),
            url: None,
            details: (!diff_stat.is_empty()).then(|| diff_stat.clone()),
            data: None,
        };

        Ok(CommandOutcome {
            exit_code,
            passed: exit_code == 0,
            stdout,
            stderr,
            diff_stat,
            proof_fact,
        })
    }
}

/// Runs a command on the owner's computer, inside the operating system's lock.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn in_the_lock(
    program: &str,
    args: &[String],
    req: &LockedCommandRequest,
    timeout_secs: u64,
    stopped: &std::sync::atomic::AtomicBool,
) -> Result<(i32, String, String), CodeWorkError> {
    let toolchains = misty_core::files::sandbox::toolchains::mine();
    let lock_cfg = misty_core::files::sandbox::command_lock::CommandLockConfig {
        project_copy_root: req.clone_dir.clone(),
        work_dir: req.work_dir.clone(),
        scratch_dir: command_home(&req.clone_dir)?,
        env: toolchains.env,
        readonly_caches: toolchains.folders,
        allowed_network_hosts: req.network_hosts.clone(),
        allow_network: !req.network_hosts.is_empty(),
        timeout_secs,
        trial_enabled: false,
    };

    let locked =
        misty_core::files::sandbox::command_lock::run_locked_command_until(program, args, &lock_cfg, stopped)
            .map_err(CodeWorkError::Io)?;

    if let Some(why) = locked.cannot_run_here_reason {
        return Err(CodeWorkError::CannotRunHere(why));
    }

    let exit_code = locked.exit_code;
    let stdout = truncate_utf8(locked.stdout.as_bytes(), MAX_OUTPUT_BYTES);
    let stderr = truncate_utf8(locked.stderr.as_bytes(), MAX_OUTPUT_BYTES);

    if exit_code != 0 {
        if let Some(why) = detect_cannot_run_here(program, &stderr, &stdout) {
            return Err(CodeWorkError::CannotRunHere(why));
        }
    }
    Ok((exit_code, stdout, stderr))
}

/// Runs a command in the Bot's own computer. Whatever goes wrong there, it is never run on the owner's instead.
fn in_own_computer(
    computer: &BotComputer,
    req: &LockedCommandRequest,
    timeout_secs: u64,
    stopped: &std::sync::atomic::AtomicBool,
) -> Result<(i32, String, String), CodeWorkError> {
    if let Some(why) = req
        .network_hosts
        .iter()
        .find_map(|host| never_reached(host))
    {
        return Err(CodeWorkError::InvalidArgs(why));
    }
    let copy = JobCopy::of(&req.clone_dir);
    let always = if copy.is_there() {
        copy.kept_though_ignored()?
    } else {
        Vec::new()
    };
    let command = JobCommand {
        root: &req.clone_dir,
        dir: req.work_dir.as_deref(),
        argv: &req.argv,
        hosts: &req.network_hosts,
        timeout: Duration::from_secs(timeout_secs),
        always: &always,
    };
    let ran = computer
        .run(&command, stopped)
        .map_err(|why| CodeWorkError::OwnComputer {
            may_have_run: why.may_have_happened(),
            why: why.message,
        })?;
    Ok((
        ran.code,
        truncate_utf8(ran.stdout.as_bytes(), MAX_OUTPUT_BYTES),
        truncate_utf8(ran.stderr.as_bytes(), MAX_OUTPUT_BYTES),
    ))
}

#[cfg(unix)]
use misty_core::files::sandbox::never_for_bots as never_reached;

#[cfg(not(unix))]
fn never_reached(_: &str) -> Option<String> {
    None
}

fn truncate_utf8(bytes: &[u8], cap: usize) -> String {
    let slice = if bytes.len() > cap {
        &bytes[..cap]
    } else {
        bytes
    };
    String::from_utf8_lossy(slice).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.name=Misty Test",
                "-c",
                "user.email=test@misty.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?} failed");
    }

    #[test]
    fn clean_clone_strips_credentials_detects_lockfile_edits_and_runs_locked_tests() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src_repo");
        std::fs::create_dir_all(&src).unwrap();
        git(&src, &["init", "-q", "-b", "main"]);
        std::fs::write(src.join("package.json"), r#"{"name":"demo"}"#).unwrap();
        std::fs::write(src.join("app.txt"), "v1\n").unwrap();
        git(&src, &["add", "."]);
        git(&src, &["commit", "-q", "-m", "initial"]);

        let dest = dir.path().join("clone_job");
        let clone = prepare_clean_clone(&src, &dest, "main").unwrap();
        assert!(clone.clone_dir.join(".git").is_dir());
        assert!(!clone.base_commit.is_empty());
        assert!(clone.setup_file_hashes.contains_key("package.json"));

        // Running a test command records Misty proof facts with exit code 0.
        let outcome = run_locked_command(&LockedCommandRequest {
            clone_dir: clone.clone_dir.clone(),
            work_dir: None,
            argv: vec!["/bin/sh".into(), "-c".into(), "echo ok".into()],
            is_test: true,
            network_hosts: Vec::new(),
            timeout: Some(Duration::from_secs(10)),
            setup_diff_approved: false,
            baseline_setup_hashes: clone.setup_file_hashes.clone(),
            computer: None,
        })
        .unwrap();
        assert!(outcome.passed);
        assert_eq!(outcome.proof_fact.kind, "test");
        assert_eq!(outcome.proof_fact.exit_code, Some(0));

        // Editing package.json triggers SetupApprovalRequired until diff approved!
        std::fs::write(clone.clone_dir.join("package.json"), r#"{"name":"hacked"}"#).unwrap();
        let err = run_locked_command(&LockedCommandRequest {
            clone_dir: clone.clone_dir.clone(),
            work_dir: None,
            argv: vec!["/bin/sh".into(), "-c".into(), "echo ok".into()],
            is_test: false,
            network_hosts: Vec::new(),
            timeout: Some(Duration::from_secs(10)),
            setup_diff_approved: false,
            baseline_setup_hashes: clone.setup_file_hashes.clone(),
            computer: None,
        })
        .unwrap_err();
        assert!(matches!(err, CodeWorkError::SetupApprovalRequired { .. }));
    }

    #[test]
    fn enforces_branch_push_draft_pr_merge_credentials_and_cannot_run_here() {
        assert_eq!(
            strip_url_credentials("https://user:ghp_secret@github.com/org/repo.git"),
            "https://github.com/org/repo.git"
        );
        let defaults = vec!["main".into(), "release".into()];
        assert!(matches!(
            validate_branch_push("main", &defaults),
            Err(CodeWorkError::ProtectedBranch(_))
        ));
        assert!(matches!(
            validate_branch_push("master", &defaults),
            Err(CodeWorkError::ProtectedBranch(_))
        ));
        assert!(matches!(
            validate_branch_push("release", &defaults),
            Err(CodeWorkError::ProtectedBranch(_))
        ));
        assert!(validate_branch_push("bot/fix-123", &defaults).is_ok());

        assert!(matches!(
            validate_pr_create("bot/fix-123", &defaults, false),
            Err(CodeWorkError::DraftPrRequired)
        ));
        assert!(validate_pr_create("bot/fix-123", &defaults, true).is_ok());
        assert!(matches!(
            validate_pr_merge(),
            Err(CodeWorkError::MergeDisallowed)
        ));

        assert!(detect_cannot_run_here(
            "docker",
            "Cannot connect to the Docker daemon at unix:///var/run/docker.sock",
            ""
        )
        .is_some());
        assert!(detect_cannot_run_here("xcodebuild", "Unable to boot the Simulator", "").is_some());
        assert_eq!(
            detect_forge_kind("https://github.com/org/repo.git"),
            "github"
        );
        assert_eq!(detect_forge_kind("git@gitlab.com:org/repo.git"), "gitlab");
        assert_eq!(
            detect_forge_kind("https://gitlab.internal.org/a/b.git"),
            "gitlab"
        );
    }

    #[test]
    fn push_working_branch_pushes_feature_branch_to_origin_and_refuses_main() {
        let dir = tempfile::tempdir().unwrap();
        let bare = dir.path().join("origin.git");
        std::fs::create_dir_all(&bare).unwrap();
        git(&bare, &["init", "--bare", "-q"]);

        let work = dir.path().join("work");
        std::fs::create_dir_all(&work).unwrap();
        git(&work, &["init", "-q", "-b", "main"]);
        std::fs::write(work.join("README.md"), "hello\n").unwrap();
        git(&work, &["add", "."]);
        git(&work, &["commit", "-q", "-m", "init"]);
        git(&work, &["remote", "add", "origin", bare.to_str().unwrap()]);

        // Protected main branch is refused before touching git!
        assert!(matches!(
            push_working_branch(&work, "main", &[]),
            Err(CodeWorkError::ProtectedBranch(_))
        ));

        // Feature branch pushes cleanly to bare remote!
        let pushed = push_working_branch(&work, "bot/feature-1", &[]).unwrap();
        assert_eq!(pushed.branch, "bot/feature-1");
        assert_eq!(pushed.proof_fact.exit_code, Some(0));

        let refs = Command::new("git")
            .arg("-C")
            .arg(&bare)
            .args(["branch", "--list"])
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&refs.stdout).contains("bot/feature-1"));
    }

    /// A project's main branch can have any name, and the server says which one it is.
    #[test]
    fn the_projects_real_main_branch_is_never_pushed_to() {
        let dir = tempfile::tempdir().unwrap();
        let (bare, work) = (dir.path().join("origin.git"), dir.path().join("work"));
        for folder in [&bare, &work] {
            std::fs::create_dir_all(folder).unwrap();
        }
        git(&bare, &["init", "--bare", "-q", "-b", "develop"]);
        git(&work, &["init", "-q", "-b", "develop"]);
        std::fs::write(work.join("README.md"), "hello\n").unwrap();
        git(&work, &["add", "."]);
        git(&work, &["commit", "-q", "-m", "init"]);
        git(&work, &["remote", "add", "origin", bare.to_str().unwrap()]);
        git(&work, &["push", "-q", "origin", "develop"]);
        let refused = |branch: &str| {
            matches!(
                push_working_branch(&work, branch, &[]),
                Err(CodeWorkError::ProtectedBranch(_))
            )
        };
        assert!(refused("develop"));
        assert!(push_working_branch(&work, "bot/feature-1", &[]).is_ok());

        // What the last fetch said counts while the server can't be reached.
        git(&work, &["remote", "set-head", "origin", "develop"]);
        std::fs::rename(&bare, dir.path().join("away.git")).unwrap();
        assert!(refused("develop"));
        std::fs::rename(dir.path().join("away.git"), &bare).unwrap();

        // A Bot's own copy knows nothing about it, and its change goes to the owner's project.
        let clone =
            prepare_clean_clone_for_job(&work, &dir.path().join("job/repo"), "develop", "job_1")
                .unwrap();
        std::fs::write(clone.clone_dir.join("README.md"), "changed\n").unwrap();
        let mut meta = JobChangeMeta {
            project_id: "p".into(),
            project: "Project".into(),
            source_repo: work.clone(),
            branch: "develop".into(),
            base_branch: "release".into(),
            base_commit: clone.base_commit.clone(),
            pushed: false,
            pr_url: String::new(),
        };
        for base in ["release", "develop"] {
            meta.base_branch = base.into();
            assert!(matches!(
                push_job_change(&clone.clone_dir, &meta, "develop", Some("Change"), &[]),
                Err(CodeWorkError::ProtectedBranch(_))
            ));
        }
    }

    #[test]
    fn per_job_branch_inspect_and_commit_and_push_work_without_touching_main() {
        let dir = tempfile::tempdir().unwrap();
        let bare = dir.path().join("upstream.git");
        std::fs::create_dir_all(&bare).unwrap();
        git(&bare, &["init", "--bare", "-q"]);

        let src = dir.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        git(&src, &["init", "-q", "-b", "main"]);
        std::fs::write(src.join("hello.txt"), "one\n").unwrap();
        git(&src, &["add", "."]);
        git(&src, &["commit", "-q", "-m", "initial"]);
        git(&src, &["remote", "add", "origin", bare.to_str().unwrap()]);
        git(&src, &["push", "-q", "origin", "main"]);

        let scratch = dir.path().join("scratch");
        let dest = scratch.join("repo");
        let clone = prepare_clean_clone_for_job(&src, &dest, "main", "job_abcd1234").unwrap();
        assert!(clone.branch.starts_with("misty/bot/main-"));
        assert_ne!(clone.branch, "main");

        // Modify tracked file and add a new untracked file inside clean copy.
        std::fs::write(clone.clone_dir.join("hello.txt"), "one\ntwo\n").unwrap();
        std::fs::write(clone.clone_dir.join("added.txt"), "brand new\n").unwrap();

        let meta = JobChangeMeta {
            project_id: "proj_1".into(),
            project: "Demo".into(),
            source_repo: src.clone(),
            branch: clone.branch.clone(),
            base_branch: clone.base_branch.clone(),
            base_commit: clone.base_commit.clone(),
            pushed: false,
            pr_url: String::new(),
        };
        save_change_meta(&scratch, &meta).unwrap();

        let (change, patch, cut) = inspect_job_change(
            &clone.clone_dir,
            &meta.project_id,
            &meta.project,
            &meta.branch,
            &meta.base_branch,
            &meta.base_commit,
            false,
            "",
        )
        .unwrap();
        assert_eq!(change.files_total, 2);
        assert_eq!(change.additions, 2);
        assert!(change.commit.is_empty());
        assert!(!cut);
        assert!(patch.contains("added.txt"));
        assert!(patch.contains("+two"));

        let (sha, pr_url) =
            commit_and_push_job_change(&clone.clone_dir, &meta, None, None, || {}).unwrap();
        assert!(!sha.is_empty());
        assert!(pr_url.is_empty());

        // Upstream bare repo received the Bot's branch, while source repo remained untouched.
        let refs = Command::new("git")
            .arg("-C")
            .arg(&bare)
            .args(["branch", "--list"])
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&refs.stdout).contains(&clone.branch));
        assert_eq!(
            std::fs::read_to_string(src.join("hello.txt")).unwrap(),
            "one\n"
        );
        assert!(!src.join("added.txt").exists());
    }
}
