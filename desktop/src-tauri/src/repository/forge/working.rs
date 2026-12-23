use ::project::{
    git::with_trusted_programs,
    git_client::{git_push, PushOptions},
    git_ops::{self, CommitQuery, CommitSelection},
    git_remote::{self, GitOrigin},
    git_review::{git_review, GitReview},
};
use serde::Serialize;

use super::*;

/// Runs one Git action in a checkout the person works in.
async fn in_checkout<T: Send + 'static>(
    folder: String,
    work: impl FnOnce(&Path) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(move || {
        let cwd = validate_folder(&folder)?;
        with_trusted_programs(|| work(cwd))
    })
    .await
    .map_err(|err| err.to_string())?
}

fn patch_diff(ref_label: String, patch: String) -> GitPatchDiff {
    GitPatchDiff {
        files: split_unified_patch(&patch),
        ref_label,
        patch,
    }
}

fn review_diff(review: GitReview) -> GitPatchDiff {
    patch_diff(review.label, review.patch)
}

fn named(base: Option<&str>) -> Option<&str> {
    base.map(str::trim)
        .filter(|name| !name.is_empty() && !name.starts_with('-'))
}

fn is_full_hash(sha: &str) -> bool {
    matches!(sha.len(), 40 | 64) && sha.bytes().all(|b| b.is_ascii_hexdigit())
}

#[tauri::command]
pub async fn repo_git_diff_base(
    folder: String,
    base_ref: Option<String>,
) -> Result<GitPatchDiff, String> {
    in_checkout(folder, move |cwd| {
        git_remote::git_compare(cwd, named(base_ref.as_deref())).map(review_diff)
    })
    .await
}

#[tauri::command]
pub async fn repo_git_commit_diff(
    folder: String,
    sha: String,
    parent_number: Option<u32>,
) -> Result<GitPatchDiff, String> {
    in_checkout(folder, move |cwd| {
        let clean = sha.trim();
        if parent_number.is_some() && !is_full_hash(clean) {
            return Err("Choose a parent of the selected commit.".into());
        }
        let patch = git_ops::git_commit_diff(cwd, clean, parent_number)?;
        Ok(patch_diff(clean.to_owned(), patch))
    })
    .await
}

#[tauri::command]
pub async fn repo_git_commits(
    folder: String,
    limit: Option<u32>,
    anchor: Option<String>,
    offset: Option<u32>,
) -> Result<Vec<GitCommitItem>, String> {
    in_checkout(folder, move |cwd| {
        // Continue against a pinned commit when HEAD moves during paging.
        // No caller-provided revision expressions or command options.
        if anchor.as_deref().is_some_and(|sha| !is_full_hash(sha)) {
            return Err("Invalid history anchor.".into());
        }
        git_ops::git_commits(
            cwd,
            &CommitQuery {
                limit: limit.unwrap_or(100).clamp(1, 100),
                offset: offset.unwrap_or_default(),
                anchor: anchor.as_deref(),
                ..Default::default()
            },
        )
    })
    .await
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

#[tauri::command]
pub async fn repo_git_commit_and_push(
    folder: String,
    message: String,
    push: bool,
    selection: Option<String>,
    signed: Option<bool>,
) -> Result<String, CommitFailure> {
    let (said, pushed) = in_checkout(folder, move |cwd| {
        // Workbench explicitly chooses a scope. Never turn a stale staged request into add -A.
        let selection = match selection.as_deref() {
            None => None,
            Some("staged") => Some(CommitSelection::Staged),
            Some("all") => Some(CommitSelection::All),
            Some(_) => return Err("Invalid commit scope.".into()),
        };
        let signed = signed.unwrap_or(false);
        if push {
            git_ops::git_commit_and_push(cwd, &message, selection, signed)
        } else {
            git_ops::git_commit(cwd, &message, selection, signed).map(|said| (said, Ok(())))
        }
    })
    .await
    .map_err(CommitFailure::BeforeCommit)?;
    pushed
        .map(|()| said)
        .map_err(|push_error| CommitFailure::AfterCommit { push_error })
}

#[tauri::command]
pub async fn repo_git_status(folder: String) -> Result<GitRepoStatus, String> {
    in_checkout(folder, |cwd| {
        let live = git_ops::git_status(cwd)?;
        let mut status = GitRepoStatus {
            has_remotes: live.has_remotes,
            branch: live.branch,
            upstream: live.upstream,
            ahead: live.ahead,
            behind: live.behind,
            staged: Vec::new(),
            unstaged: Vec::new(),
            untracked: Vec::new(),
        };
        for entry in live.entries {
            let path = entry.path;
            let row = |status: char| GitStatusEntry {
                path: path.clone(),
                status: status.to_string(),
            };
            let mut letters = entry.status.chars();
            let (index, tree) = (letters.next(), letters.next());
            if entry.untracked {
                status.untracked.push(path);
            } else if entry.conflicted {
                status.unstaged.push(row('U'));
            } else {
                if entry.staged {
                    status.staged.extend(index.map(row));
                }
                if entry.unstaged {
                    status.unstaged.extend(tree.map(row));
                }
            }
        }
        Ok(status)
    })
    .await
}

#[tauri::command]
pub async fn repo_git_working_diff(
    folder: String,
    scope: String,
    base_ref: Option<String>,
) -> Result<GitPatchDiff, String> {
    in_checkout(folder, move |cwd| {
        git_review(cwd, &scope, named(base_ref.as_deref())).map(review_diff)
    })
    .await
}

#[tauri::command]
pub async fn repo_git_stage(folder: String, paths: Vec<String>) -> Result<String, String> {
    in_checkout(folder, move |cwd| {
        git_ops::git_stage(cwd, &paths).map(|()| String::new())
    })
    .await
}

#[tauri::command]
pub async fn repo_git_unstage(folder: String, paths: Vec<String>) -> Result<String, String> {
    in_checkout(folder, move |cwd| {
        git_ops::git_unstage(cwd, &paths).map(|()| String::new())
    })
    .await
}

#[tauri::command]
pub async fn repo_git_discard(
    folder: String,
    path: String,
    untracked: bool,
) -> Result<String, String> {
    in_checkout(folder, move |cwd| {
        git_ops::git_discard(cwd, &path, untracked)
    })
    .await
}

#[tauri::command]
pub async fn repo_git_push(folder: String) -> Result<String, String> {
    in_checkout(folder, |cwd| {
        git_push(cwd, PushOptions::default()).map(|done| done.outcome.unwrap_or_default())
    })
    .await
}

#[tauri::command]
pub async fn repo_git_pull(folder: String) -> Result<String, String> {
    in_checkout(folder, git_ops::git_pull).await
}

#[tauri::command]
pub async fn repo_git_remote_info(folder: String) -> Result<GitOrigin, String> {
    in_checkout(folder, git_remote::git_origin).await
}

#[tauri::command]
pub async fn repo_git_clone(
    url: String,
    parent_folder: String,
    directory_name: Option<String>,
) -> Result<String, String> {
    in_checkout(parent_folder, move |parent| {
        git_remote::git_clone(parent, &url, directory_name.as_deref())
            .map(|made| made.to_string_lossy().into_owned())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::project::git_ops::{git_discard, git_stage, git_unstage};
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
        git_stage(root, &selected).unwrap();
        let status = repo_git_status(root.to_str().unwrap().into())
            .await
            .unwrap();
        assert_eq!(
            status.staged.iter().map(|e| &e.path).collect::<Vec<_>>(),
            selected.iter().collect::<Vec<_>>()
        );
        assert!(status.untracked.contains(&"nested/file1.ts".to_string()));
        assert!(git_discard(root, &selected[0], true).is_err());
        git_unstage(root, &selected).unwrap();
        git_discard(root, &selected[0], true).unwrap();
        assert!(root.join("nested/file1.ts").exists());
        assert!(!root.join(&selected[0]).exists());
        assert!(git_discard(root, "nested", true).is_err());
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
        git_stage(root, &[old.into()]).unwrap();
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
            assert!(::project::path::check_git_rel_path(path).is_err(), "{path}");
        }
        for path in ["file..ts", "-a", "file name", "lib/[ab].js"] {
            assert!(::project::path::check_git_rel_path(path).is_ok());
        }
    }
    #[cfg(unix)]
    #[tokio::test]
    async fn untracked_preview_does_not_follow_links() {
        let dir = fixture();
        fs::write(dir.path().join("original"), "body").unwrap();
        std::os::unix::fs::symlink("original", dir.path().join("link")).unwrap();
        let folder = dir.path().to_str().unwrap().to_owned();
        let diff = repo_git_working_diff(folder, "all".into(), None)
            .await
            .unwrap();
        let shown: Vec<_> = diff.files.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(shown, ["original"]);
    }
}
