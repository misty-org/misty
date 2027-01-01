use misty_core::protocol::{ClientMessage, GitInfo, Reply, WorktreeInfo, WorktreeRequest};

use super::commands::{ask_git, linked, person_window};

#[tauri::command]
pub async fn host_worktree_list(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    account: String,
    repo: String,
) -> Result<Vec<WorktreeInfo>, String> {
    person_window(&webview)?;
    let repo = linked(&app, &account, &repo).await?;
    match ask_git(ClientMessage::Worktree(WorktreeRequest::List { repo })).await? {
        Reply::Worktrees(list) => Ok(list),
        _ => Err("Misty's agents host didn't list the worktrees.".into()),
    }
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn host_worktree_add(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    account: String,
    repo: String,
    path: String,
    branch: Option<String>,
    new_branch: bool,
    base: Option<String>,
) -> Result<WorktreeInfo, String> {
    person_window(&webview)?;
    let repo = linked(&app, &account, &repo).await?;
    let path = linked(&app, &account, &path).await?;
    match ask_git(ClientMessage::Worktree(WorktreeRequest::Add {
        repo,
        branch,
        new_branch,
        base,
        path: Some(path),
    }))
    .await?
    {
        Reply::Worktree(info) => Ok(info),
        _ => Err("Misty's agents host didn't add the worktree.".into()),
    }
}

#[tauri::command]
pub async fn host_worktree_remove(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    account: String,
    path: String,
    force: Option<bool>,
) -> Result<(), String> {
    person_window(&webview)?;
    let path = linked(&app, &account, &path).await?;
    match ask_git(ClientMessage::Worktree(WorktreeRequest::Remove {
        path,
        force: force.unwrap_or(false),
    }))
    .await?
    {
        Reply::Done => Ok(()),
        _ => Err("Misty's agents host didn't remove the worktree.".into()),
    }
}

#[tauri::command]
pub async fn host_git_info(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    account: String,
    path: String,
) -> Result<Option<GitInfo>, String> {
    person_window(&webview)?;
    let path = linked(&app, &account, &path).await?;
    match ask_git(ClientMessage::GitInfo { path }).await? {
        Reply::Git(info) => Ok(info),
        _ => Err("Misty's agents host didn't read the folder's Git.".into()),
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CarryUncommittedReport {
    pub applied_patch: bool,
    pub copied_untracked: usize,
}

/// Copies staged, unstaged, and untracked non-ignored changes from `source_repo` into `target_worktree`
/// without altering `source_repo` and without following symlinks outside the repository.
#[tauri::command]
pub async fn host_worktree_carry_uncommitted(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    account: String,
    source_repo: String,
    target_worktree: String,
) -> Result<CarryUncommittedReport, String> {
    person_window(&webview)?;
    let src = linked(&app, &account, &source_repo).await?;
    let dst = linked(&app, &account, &target_worktree).await?;
    tokio::task::spawn_blocking(move || {
        use std::io::Write;
        use std::path::{Component, Path};
        use std::process::{Command, Stdio};

        let src_dir = Path::new(&src);
        let dst_dir = Path::new(&dst);
        if !src_dir.is_dir() || !dst_dir.is_dir() {
            return Err("Both the source repository and target worktree must exist.".into());
        }

        // 1. Capture combined staged + unstaged diff against HEAD (or cached diff if no HEAD commit yet).
        let has_head = Command::new("git")
            .args(["rev-parse", "--verify", "-q", "HEAD"])
            .env("GIT_TERMINAL_PROMPT", "0")
            .current_dir(src_dir)
            .output()
            .is_ok_and(|o| o.status.success());
        let diff_args: &[&str] = if has_head {
            &["diff", "--binary", "HEAD"]
        } else {
            &["diff", "--binary", "--cached"]
        };
        let diff_out = Command::new("git")
            .args(diff_args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .current_dir(src_dir)
            .output()
            .map_err(|e| format!("Couldn't inspect uncommitted changes: {e}"))?;
        if !diff_out.status.success() {
            return Err(String::from_utf8_lossy(&diff_out.stderr).trim().to_owned());
        }

        let mut applied_patch = false;
        if !diff_out.stdout.is_empty() {
            let mut apply = Command::new("git")
                .args(["apply", "--3way", "--whitespace=nowarn", "-"])
                .env("GIT_TERMINAL_PROMPT", "0")
                .current_dir(dst_dir)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| format!("Couldn't apply changes to new worktree: {e}"))?;
            if let Some(mut stdin) = apply.stdin.take() {
                stdin
                    .write_all(&diff_out.stdout)
                    .map_err(|e| format!("Couldn't stream diff patch: {e}"))?;
            }
            let apply_out = apply
                .wait_with_output()
                .map_err(|e| format!("Couldn't finish applying changes: {e}"))?;
            if !apply_out.status.success() {
                let stderr = String::from_utf8_lossy(&apply_out.stderr).trim().to_owned();
                return Err(if stderr.is_empty() {
                    "Couldn't carry uncommitted changes cleanly onto the new worktree.".into()
                } else {
                    format!("Couldn't carry uncommitted changes cleanly: {stderr}")
                });
            }
            applied_patch = true;
        }

        // 2. Copy untracked (non-ignored) files safely without following symlinks.
        let untracked = Command::new("git")
            .args(["ls-files", "--others", "--exclude-standard", "-z"])
            .env("GIT_TERMINAL_PROMPT", "0")
            .current_dir(src_dir)
            .output()
            .map_err(|e| format!("Couldn't list untracked files: {e}"))?;
        let mut copied_untracked = 0usize;
        if untracked.status.success() {
            for raw in untracked.stdout.split(|b| *b == 0) {
                if raw.is_empty() {
                    continue;
                }
                let rel_str = String::from_utf8_lossy(raw);
                let rel = Path::new(rel_str.as_ref());
                if rel.is_absolute()
                    || rel.components().any(|c| {
                        matches!(
                            c,
                            Component::ParentDir | Component::RootDir | Component::Prefix(_)
                        )
                    })
                {
                    continue;
                }
                let src_file = src_dir.join(rel);
                let Ok(meta) = std::fs::symlink_metadata(&src_file) else {
                    continue;
                };
                if !meta.file_type().is_file() {
                    continue;
                }
                let dst_file = dst_dir.join(rel);
                if let Some(parent) = dst_file.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("Couldn't prepare directory for {rel_str}: {e}"))?;
                }
                std::fs::copy(&src_file, &dst_file)
                    .map_err(|e| format!("Couldn't copy untracked file {rel_str}: {e}"))?;
                copied_untracked += 1;
            }
        }

        Ok(CarryUncommittedReport {
            applied_patch,
            copied_untracked,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}
