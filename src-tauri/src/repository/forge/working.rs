use super::*;

// A UI preview needs standard paths even when the user's Git configuration
// changes prefixes, enables colour or delegates diffing to an external tool.
fn read_patch(cwd: &Path, command: &str, revisions: &[&str]) -> Result<String, String> {
    let mut args = vec![
        "-c",
        "core.quotePath=false",
        command,
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "--unified=3",
    ];
    args.extend_from_slice(revisions);
    args.push("--");
    run_cli("git", &args, cwd)
}

fn read_diff(cwd: &Path, revisions: &[&str]) -> Result<String, String> {
    read_patch(cwd, "diff", revisions)
}

fn working_tree_diff(cwd: &Path) -> Result<String, String> {
    read_diff(cwd, &["HEAD"]).or_else(|error| {
        // There is no HEAD before the first commit. A plain git diff would
        // omit staged files, so compare the working tree to the empty tree.
        let unborn = git2::Repository::discover(cwd).is_ok_and(|repo| {
            repo.head()
                .is_err_and(|e| e.code() == git2::ErrorCode::UnbornBranch)
        });
        if !unborn {
            return Err(error);
        }
        let empty = run_cli("git", &["hash-object", "-t", "tree", "--stdin"], cwd)?;
        read_diff(cwd, &[empty.trim()])
    })
}

fn default_base_branch(cwd: &Path) -> String {
    run_cli(
        "git",
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
        cwd,
    )
    .ok()
    .and_then(|s| s.trim().strip_prefix("origin/").map(str::to_owned))
    .unwrap_or_else(|| crate::config::known_names::DEFAULT_GIT_BRANCH.to_owned())
}

#[tauri::command]
pub async fn repo_git_diff_base(
    folder: String,
    base_ref: Option<String>,
) -> Result<GitPatchDiff, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let requested = base_ref
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('-'))
            .map(str::to_owned)
            .unwrap_or_else(|| default_base_branch(cwd));

        let range_primary = format!("{requested}...HEAD");
        let mut patch = read_diff(cwd, &[&range_primary])
            .or_else(|_| {
                let origin_range = format!("origin/{requested}...HEAD");
                read_diff(cwd, &[&origin_range])
            })
            .or_else(|_| {
                let two_dot = format!("{requested}..HEAD");
                read_diff(cwd, &[&two_dot])
            })?;

        let mut ref_label = requested;
        if patch.trim().is_empty() {
            if let Ok(working) = read_diff(cwd, &["HEAD"]) {
                if !working.trim().is_empty() {
                    patch = working;
                    ref_label = "working tree".to_owned();
                }
            }
        }

        let files = split_unified_patch(&patch);
        Ok(GitPatchDiff {
            ref_label,
            patch,
            files,
        })
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_commit_diff(
    folder: String,
    sha: String,
    parent_number: Option<u32>,
) -> Result<GitPatchDiff, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let clean = sha.trim();
        if clean.is_empty()
            || clean.starts_with('-')
            || !clean.chars().all(|c| {
                c.is_ascii_alphanumeric() || matches!(c, '^' | '~' | '.' | '-' | '_' | '/')
            })
        {
            return Err("Invalid commit SHA.".into());
        }
        let patch = if let Some(number) = parent_number {
            if number == 0
                || !matches!(clean.len(), 40 | 64)
                || !clean.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err("Choose a parent of the selected commit.".into());
            }
            // Show a two-way patch for merges, including clean merges that
            // combined Git output would otherwise render as an empty change.
            read_diff(cwd, &[&format!("{clean}^{number}"), clean])?
        } else {
            read_patch(cwd, "show", &["--format=", "--patch", clean])?
        };
        let files = split_unified_patch(&patch);
        Ok(GitPatchDiff {
            ref_label: clean.to_owned(),
            patch,
            files,
        })
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_commits(
    folder: String,
    limit: Option<u32>,
    anchor: Option<String>,
    offset: Option<u32>,
) -> Result<Vec<GitCommitItem>, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let cap = limit.unwrap_or(100).clamp(1, 100).to_string();
        let skip = format!("--skip={}", offset.unwrap_or_default());
        // Continue against a pinned commit when HEAD moves during paging.
        // No caller-provided revision expressions or command options.
        let revision = match anchor.as_deref() {
            Some(sha)
                if matches!(sha.len(), 40 | 64) && sha.bytes().all(|b| b.is_ascii_hexdigit()) =>
            {
                sha
            }
            Some(_) => return Err("Invalid history anchor.".into()),
            None => {
                if git2::Repository::discover(cwd).is_ok_and(|repo| {
                    repo.head()
                        .is_err_and(|e| e.code() == git2::ErrorCode::UnbornBranch)
                }) {
                    return Ok(Vec::new());
                }
                "HEAD"
            }
        };
        let out = run_cli(
            "git",
            &[
                "log",
                "--no-color",
                "--no-show-signature",
                "-n",
                &cap,
                &skip,
                "--topo-order",
                "--decorate=full",
                "-z",
                "--pretty=format:%H%x00%h%x00%s%x00%an%x00%aI%x00%P%x00%D%x00%b",
                revision,
                "--",
            ],
            cwd,
        )?;
        let mut commits = Vec::new();
        // Preserve multiline messages and separator characters in subjects.
        // -z supplies the eighth delimiter between successive commits.
        let fields: Vec<_> = out.split('\0').collect();
        for parts in fields.chunks_exact(8) {
            commits.push(GitCommitItem {
                sha: parts[0].to_owned(),
                short_sha: parts[1].to_owned(),
                subject: parts[2].to_owned(),
                author: parts[3].to_owned(),
                date_iso: parts[4].to_owned(),
                parent_ids: parts[5]
                    .split_ascii_whitespace()
                    .map(str::to_owned)
                    .collect(),
                decorations: parts[6].to_owned(),
                body: parts[7].trim_end().chars().take(16384).collect(),
            });
        }
        Ok(commits)
    })
    .await
    .map_err(|err| err.to_string())?
}

// The T3 composer omits selection and retains its staged-first behavior.
// Workbench explicitly chooses a scope. Never turn a stale staged request into add -A.
fn prepare_commit(cwd: &Path, selection: Option<&str>) -> Result<(), String> {
    let staged = !run_cli("git", &["diff", "--cached", "--name-only", "-z"], cwd)?.is_empty();
    match (selection, staged) {
        (Some("staged"), false) | (Some("all"), true) => {
            return Err("The staging area changed. Refresh changes before committing.".into())
        }
        (None | Some("all"), false) => {
            run_cli("git", &["add", "-A"], cwd)?;
        }
        (None | Some("staged"), true) => {}
        _ => return Err("Invalid commit scope.".into()),
    }
    Ok(())
}
// Preserve the existing error string for failures before the commit. A
// failed push has a different recovery action and must never retry commit.
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum CommitFailure {
    BeforeCommit(String),
    AfterCommit {
        #[serde(rename = "pushError")]
        push_error: String,
    },
}

impl From<String> for CommitFailure {
    fn from(message: String) -> Self {
        Self::BeforeCommit(message)
    }
}

fn commit_args<'a>(msg: &'a str, signed: bool) -> Vec<&'a str> {
    if signed {
        vec!["commit", "-S", "-m", msg]
    } else {
        vec!["commit", "-m", msg]
    }
}

#[tauri::command]
pub async fn repo_git_commit_and_push(
    folder: String,
    message: String,
    push: bool,
    selection: Option<String>,
    signed: Option<bool>,
) -> Result<String, CommitFailure> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let _write = crate::repository::write_guard::CheckoutWrite::acquire(cwd)?;
        let msg = message.trim();
        if msg.is_empty() {
            return Err(CommitFailure::BeforeCommit(
                "Write a commit message first.".into(),
            ));
        }
        prepare_commit(cwd, selection.as_deref())?;
        let args = commit_args(msg, signed.unwrap_or(false));
        let commit_out = run_cli("git", &args, cwd)?;
        if push {
            push_with_upstream_fallback(cwd)
                .map_err(|push_error| CommitFailure::AfterCommit { push_error })?;
        }
        Ok(commit_out)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_status(folder: String) -> Result<GitRepoStatus, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        // The list and patch must agree on paths. In particular, never offer
        // a directory as an untracked file or split a quoted/renamed name.
        let raw = run_cli(
            "git",
            &[
                "status",
                "--porcelain=v2",
                "--branch",
                "--untracked-files=all",
                "-z",
            ],
            cwd,
        )?;
        let mut branch = String::new();
        let mut upstream = None;
        let mut ahead = 0u32;
        let mut behind = 0u32;
        let mut staged = Vec::new();
        let mut unstaged = Vec::new();
        let mut untracked = Vec::new();

        let mut records = raw.split_terminator('\0');
        while let Some(line) = records.next() {
            if let Some(rest) = line.strip_prefix("# branch.head ") {
                branch = rest.trim().to_owned();
            } else if let Some(rest) = line.strip_prefix("# branch.upstream ") {
                upstream = Some(rest.trim().to_owned());
            } else if let Some(rest) = line.strip_prefix("# branch.ab ") {
                let mut parts = rest.split_whitespace();
                if let Some(a) = parts.next().and_then(|s| s.strip_prefix('+')) {
                    ahead = a.parse().unwrap_or(0);
                }
                if let Some(b) = parts.next().and_then(|s| s.strip_prefix('-')) {
                    behind = b.parse().unwrap_or(0);
                }
            } else if let Some(path) = line.strip_prefix("? ") {
                untracked.push(path.to_owned());
            } else if line.starts_with("1 ") || line.starts_with("2 ") {
                let is_rename = line.starts_with("2 ");
                let mut parts = line.splitn(if is_rename { 10 } else { 9 }, ' ');
                let _kind = parts.next();
                let xy = parts.next().unwrap_or("..");
                let path = parts.last().unwrap_or("");
                if is_rename {
                    records.next();
                }
                if path.is_empty() {
                    continue;
                }
                let mut chars = xy.chars();
                let x = chars.next().unwrap_or('.');
                let y = chars.next().unwrap_or('.');
                if x != '.' {
                    staged.push(GitStatusEntry {
                        path: path.to_owned(),
                        status: x.to_string(),
                    });
                }
                if y != '.' {
                    unstaged.push(GitStatusEntry {
                        path: path.to_owned(),
                        status: y.to_string(),
                    });
                }
            } else if line.starts_with("u ") {
                let path = line.splitn(11, ' ').last().unwrap_or("");
                if !path.is_empty() {
                    unstaged.push(GitStatusEntry {
                        path: path.to_owned(),
                        status: "U".to_owned(),
                    });
                }
            }
        }
        // Missing upstream is not evidence that publishing is available.
        let has_remotes = git2::Repository::open(cwd)
            .and_then(|repo| repo.remotes().map(|remotes| !remotes.is_empty()))
            .unwrap_or(true);
        Ok(GitRepoStatus {
            has_remotes,
            branch,
            upstream,
            ahead,
            behind,
            staged,
            unstaged,
            untracked,
        })
    })
    .await
    .map_err(|err| err.to_string())?
}

fn synthetic_untracked_patch(cwd: &Path, rel: &str) -> Option<GitDiffFile> {
    use std::io::Read;
    check_path(rel).ok()?;
    if rel.contains(['\r', '\n']) {
        return None;
    }
    let full = cwd.join(rel);
    if !std::fs::symlink_metadata(&full).ok()?.is_file() {
        return None;
    }
    let file = crate::files::gated::open_read(&full).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > 256 * 1024 {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(256 * 1024 + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() > 256 * 1024 || bytes.contains(&0) {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    let lines: Vec<&str> = text.lines().collect();
    let count = lines.len();
    let mut patch = format!(
        "diff --git a/{rel} b/{rel}\nnew file mode 100644\n--- /dev/null\n+++ b/{rel}\n@@ -0,0 +1,{count} @@\n"
    );
    for l in &lines {
        patch.push('+');
        patch.push_str(l);
        patch.push('\n');
    }
    Some(GitDiffFile {
        path: rel.to_owned(),
        previous_path: None,
        added: count as u32,
        removed: 0,
        patch,
    })
}

#[tauri::command]
pub async fn repo_git_working_diff(
    folder: String,
    scope: String,
    base_ref: Option<String>,
) -> Result<GitPatchDiff, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let (ref_label, patch, include_untracked) = match scope.as_str() {
            "staged" => ("staged".to_owned(), read_diff(cwd, &["--cached"])?, false),
            "unstaged" => ("unstaged".to_owned(), read_diff(cwd, &[])?, true),
            "base" => {
                let requested = base_ref
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && !s.starts_with('-'))
                    .map(str::to_owned)
                    .unwrap_or_else(|| default_base_branch(cwd));
                let range = format!("{requested}...HEAD");
                let p = read_diff(cwd, &[&range])
                    .or_else(|_| read_diff(cwd, &[&format!("origin/{requested}...HEAD")]))
                    .map_err(|err| {
                        format!("Couldn't compare this branch with {requested}. {err}")
                    })?;
                (requested, p, false)
            }
            _ => ("working tree".to_owned(), working_tree_diff(cwd)?, true),
        };
        let mut files = split_unified_patch(&patch);
        let mut full_patch = patch;
        if include_untracked {
            if let Ok(raw) = run_cli(
                "git",
                &["ls-files", "--others", "--exclude-standard", "-z"],
                cwd,
            ) {
                for rel in raw
                    .split_terminator('\0')
                    .filter(|l| !l.is_empty())
                    .take(50)
                {
                    if !files.iter().any(|f| f.path == rel) {
                        if let Some(f) = synthetic_untracked_patch(cwd, rel) {
                            full_patch.push_str(&f.patch);
                            files.push(f);
                        }
                    }
                }
            }
        }
        Ok(GitPatchDiff {
            ref_label,
            patch: full_patch,
            files,
        })
    })
    .await
    .map_err(|err| err.to_string())?
}

// A path selected in the UI is a literal repository entry, never a Git
// pathspec. Keep valid spaces and punctuation, including leading dashes.
fn check_path(path: &str) -> Result<(), String> {
    if path.is_empty()
        || path.contains(['\0', '\u{fffd}'])
        || path
            .split('/')
            .any(|part| matches!(part, "" | "." | "..") || part.eq_ignore_ascii_case(".git"))
        || Path::new(path)
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err("Select a file inside the repository.".into());
    }
    Ok(())
}

fn edit_index(cwd: &Path, paths: &[String], stage: bool) -> Result<String, String> {
    for path in paths {
        check_path(path)?;
    }
    let mut args = vec!["--literal-pathspecs"];
    if stage {
        if paths.is_empty() {
            args.extend(["add", "-A"]);
        } else {
            args.extend(["add", "--"]);
        }
    } else if run_cli("git", &["rev-parse", "--verify", "HEAD"], cwd).is_ok() {
        args.extend(["reset", "HEAD", "--"]);
    } else {
        // An unborn branch has no HEAD to reset to. Never fall back to
        // removing the index entry after an unrelated reset failure.
        args.extend(["rm", "--cached", "-r", "--"]);
        if paths.is_empty() {
            args.push(".");
        }
    }
    args.extend(paths.iter().map(String::as_str));
    run_cli("git", &args, cwd)
}

#[tauri::command]
pub async fn repo_git_stage(folder: String, paths: Vec<String>) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let _write = crate::repository::write_guard::CheckoutWrite::acquire(cwd)?;
        edit_index(cwd, &paths, true)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_unstage(folder: String, paths: Vec<String>) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let _write = crate::repository::write_guard::CheckoutWrite::acquire(cwd)?;
        edit_index(cwd, &paths, false)
    })
    .await
    .map_err(|err| err.to_string())?
}

fn discard_entry(cwd: &Path, path: &str, untracked: bool) -> Result<String, String> {
    check_path(path)?;
    if untracked {
        let listed = run_cli(
            "git",
            &[
                "--literal-pathspecs",
                "ls-files",
                "--others",
                "--exclude-standard",
                "-z",
                "--",
                path,
            ],
            cwd,
        )?;
        if listed != format!("{path}\0") {
            return Err(
                "That path is no longer a single untracked file. Refresh the changes.".into(),
            );
        }
        // Let Git re-check the index and ignore rules at the point of removal.
        return run_cli(
            "git",
            &["--literal-pathspecs", "clean", "-f", "--", path],
            cwd,
        );
    }
    run_cli("git", &["--literal-pathspecs", "checkout", "--", path], cwd)
}

#[tauri::command]
pub async fn repo_git_discard(
    folder: String,
    path: String,
    untracked: bool,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let _write = crate::repository::write_guard::CheckoutWrite::acquire(cwd)?;
        discard_entry(cwd, &path, untracked)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_push(folder: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let _write = crate::repository::write_guard::CheckoutWrite::acquire(cwd)?;
        push_with_upstream_fallback(cwd)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_pull(folder: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let _write = crate::repository::write_guard::CheckoutWrite::acquire(cwd)?;
        run_cli("git", &["pull", "--ff-only"], cwd)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoRemoteInfo {
    pub root: String,
    pub url: String,
    pub default_branch: String,
}

fn repo_folder_name_from_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    let tail = trimmed
        .rsplit(['/', ':'])
        .next()
        .unwrap_or("repository")
        .trim_end_matches(".git");
    let clean: String = tail
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    if clean.is_empty() || clean == "." || clean == ".." {
        "repository".to_owned()
    } else {
        clean
    }
}

#[tauri::command]
pub async fn repo_git_remote_info(folder: String) -> Result<RepoRemoteInfo, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        let root = run_cli("git", &["rev-parse", "--show-toplevel"], cwd)?
            .trim()
            .to_owned();
        let url = run_cli("git", &["remote", "get-url", "origin"], cwd)?
            .trim()
            .to_owned();
        let default_branch = run_cli(
            "git",
            &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
            cwd,
        )
        .ok()
        .and_then(|s| {
            let trimmed = s.trim();
            trimmed.strip_prefix("origin/").map(str::to_owned)
        })
        .or_else(|| {
            run_cli("git", &["rev-parse", "--abbrev-ref", "HEAD"], cwd)
                .ok()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty() && s != "HEAD")
        })
        .unwrap_or_else(|| crate::config::known_names::DEFAULT_GIT_BRANCH.to_owned());
        Ok(RepoRemoteInfo {
            root,
            url,
            default_branch,
        })
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn repo_git_clone(
    url: String,
    parent_folder: String,
    directory_name: Option<String>,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let trimmed_url = url.trim();
        if trimmed_url.is_empty() || trimmed_url.starts_with('-') {
            return Err("Invalid repository URL.".into());
        }
        let parent = validate_folder(&parent_folder)?;
        let name = directory_name
            .as_deref()
            .map(str::trim)
            .filter(|s| {
                !s.is_empty() && !s.contains('/') && !s.contains('\\') && *s != "." && *s != ".."
            })
            .map(str::to_owned)
            .unwrap_or_else(|| repo_folder_name_from_url(trimmed_url));
        let target = parent.join(&name);
        if target.exists() {
            return Err(format!("Destination already exists: {}", target.display()));
        }
        let target_str = target.to_string_lossy().into_owned();
        run_cli("git", &["clone", "--", trimmed_url, &target_str], parent)?;
        Ok(target_str)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        run_cli("git", &["init", "--quiet"], root.path()).unwrap();
        root
    }
    #[tokio::test]
    async fn filtered_staging_keeps_exact_untracked_names_and_does_not_expand_globs() {
        let dir = fixture();
        let root = dir.path();
        fs::create_dir(root.join("nested")).unwrap();
        for name in [
            "nested/name with space.ts",
            "nested/café.ts",
            "-other.txt",
            "nested/file1.ts",
            "nested/file[1].ts",
        ] {
            fs::write(root.join(name), "sample").unwrap();
        }
        let status = repo_git_status(root.to_str().unwrap().into())
            .await
            .unwrap();
        assert_eq!(status.untracked.len(), 5);
        assert!(status.untracked.contains(&"nested/café.ts".to_string()));
        let selected = vec![
            "nested/file[1].ts".to_string(),
            "nested/name with space.ts".to_string(),
        ];
        assert!(prepare_commit(root, Some("staged")).is_err());
        edit_index(root, &selected, true).unwrap();
        assert!(prepare_commit(root, Some("all")).is_err());
        prepare_commit(root, Some("staged")).unwrap();
        let status = repo_git_status(root.to_str().unwrap().into())
            .await
            .unwrap();
        assert_eq!(
            status.staged.iter().map(|e| &e.path).collect::<Vec<_>>(),
            selected.iter().collect::<Vec<_>>()
        );
        assert!(status.untracked.contains(&"nested/file1.ts".to_string()));
        assert!(discard_entry(root, &selected[0], true).is_err());
        edit_index(root, &selected, false).unwrap();
        discard_entry(root, &selected[0], true).unwrap();
        assert!(root.join("nested/file1.ts").exists());
        assert!(!root.join(&selected[0]).exists());
        assert!(discard_entry(root, "nested", true).is_err());
        assert!(root.join("nested/café.ts").exists());
    }

    #[tokio::test]
    async fn shows_staged_files_on_unborn_branch_and_real_paths_after_rename() {
        let dir = fixture();
        let root = dir.path();
        let folder = root.to_str().unwrap().to_owned();
        run_cli("git", &["config", "diff.noprefix", "true"], root).unwrap();
        run_cli("git", &["config", "color.ui", "always"], root).unwrap();
        let old = "first café [notes].ts";
        let name = "renamed café [notes].ts";
        fs::write(root.join(old), "one\ntwo\nthree\n").unwrap();
        edit_index(root, &[old.into()], true).unwrap();
        let all = repo_git_working_diff(folder.clone(), "all".into(), None)
            .await
            .unwrap();
        assert_eq!(all.files.len(), 1);
        assert_eq!(all.files[0].path, old);
        assert_eq!(all.files[0].added, 3);
        run_cli(
            "git",
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgSign=false",
                "-c",
                "core.hooksPath=/dev/null",
                "commit",
                "-m",
                "fixture",
            ],
            root,
        )
        .unwrap();
        run_cli("git", &["mv", "--", old, name], root).unwrap();
        let staged = repo_git_working_diff(folder.clone(), "staged".into(), None)
            .await
            .unwrap();
        assert_eq!(staged.files.len(), 1);
        assert_eq!(staged.files[0].path, name);
        assert_eq!(staged.files[0].previous_path.as_deref(), Some(old));
        assert!(
            repo_git_working_diff(folder, "base".into(), Some("no-such-base".into()))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn history_stays_pinned_and_push_failure_preserves_local_commit() {
        let dir = fixture();
        let cwd = dir.path();
        let folder = cwd.to_str().unwrap().to_owned();
        for (name, value) in [
            ("user.name", "Test"),
            ("user.email", "test@example.invalid"),
            ("commit.gpgSign", "false"),
            ("core.hooksPath", ".git/no-hooks"),
            ("push.default", "current"),
            ("remote.origin.url", "./not-a-remote"),
        ] {
            run_cli("git", &["config", "--local", name, value], cwd).unwrap();
        }
        assert!(repo_git_commits(folder.clone(), Some(1), None, None)
            .await
            .unwrap()
            .is_empty());
        for text in ["a", "b", "c"] {
            fs::write(cwd.join("note"), text).unwrap();
            let result = repo_git_commit_and_push(
                folder.clone(),
                text.into(),
                text == "c",
                Some("all".into()),
                None,
            )
            .await;
            if text == "c" {
                let err = serde_json::to_value(result.unwrap_err()).unwrap();
                assert!(err["pushError"].is_string());
            } else {
                result.unwrap();
            }
        }
        let history = repo_git_commits(folder.clone(), Some(3), None, None)
            .await
            .unwrap();
        assert_eq!(history.len(), 3);
        assert_eq!(history[0].subject, "c");
        assert_eq!(history[0].parent_ids, vec![history[1].sha.clone()]);
        assert!(history[0].decorations.contains("HEAD"));
        assert!(history[2].parent_ids.is_empty());
        let patch = repo_git_commit_diff(folder.clone(), history[0].sha.clone(), Some(1))
            .await
            .unwrap();
        assert_eq!(patch.files[0].path, "note");
        assert!(
            repo_git_commit_diff(folder.clone(), history[0].sha.clone(), Some(2))
                .await
                .is_err()
        );
        let page = repo_git_commits(
            folder.clone(),
            Some(1),
            Some(history[1].sha.clone()),
            Some(1),
        )
        .await
        .unwrap();
        assert_eq!(page[0].subject, "a");
        assert!(
            repo_git_commits(folder.clone(), None, Some("--all".into()), None)
                .await
                .is_err()
        );
        let err =
            repo_git_commit_and_push(folder, "empty".into(), true, Some("staged".into()), None)
                .await
                .unwrap_err();
        assert!(serde_json::to_value(err).unwrap().is_string());
    }

    #[test]
    fn commit_args_respects_signed_flag() {
        assert_eq!(commit_args("feat: test", false), vec!["commit", "-m", "feat: test"]);
        assert_eq!(
            commit_args("feat: test", true),
            vec!["commit", "-S", "-m", "feat: test"]
        );
    }

    #[test]
    fn refuses_non_file_targets() {
        for path in [
            "",
            "..",
            "/abs",
            "directory/",
            "f/../g",
            ".git/config",
            "./other",
        ] {
            assert!(check_path(path).is_err(), "{path}");
        }
        for path in ["file..ts", "-a", "file name", "lib/[ab].js"] {
            assert!(check_path(path).is_ok());
        }
    }
    #[cfg(unix)]
    #[test]
    fn untracked_preview_does_not_follow_links() {
        let dir = fixture();
        fs::write(dir.path().join("original"), "body").unwrap();
        std::os::unix::fs::symlink("original", dir.path().join("link")).unwrap();
        assert!(synthetic_untracked_patch(dir.path(), "link").is_none());
        assert!(synthetic_untracked_patch(dir.path(), "original").is_some());
    }
}
