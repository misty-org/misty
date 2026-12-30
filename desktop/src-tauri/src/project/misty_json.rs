//! A repository's own scripts, for a folder on this computer. The project crate does the work.

use std::path::Path;

use serde_json::json;
use tauri::{Emitter, Manager as _};

pub(crate) use misty_core::project::repo_scripts::*;

fn window_account(webview: &tauri::Webview) -> Result<String, String> {
    crate::project::person_window(webview)?;
    crate::agents::run_control::windows::account_of_window(webview.label())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "This window has no account.".to_owned())
}

#[allow(
    clippy::disallowed_methods,
    reason = "checks symlink metadata on <folder>/misty.json before reading or writing through misty_core::project::repo_scripts"
)]
fn reject_misty_json_symlink(folder: &Path) -> Result<(), String> {
    let target = folder.join("misty.json");
    if let Ok(meta) = std::fs::symlink_metadata(&target) {
        if meta.file_type().is_symlink() {
            return Err("Refusing to read or modify a symlinked misty.json.".into());
        }
    }
    Ok(())
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn project_misty_json_read(folder: String) -> Result<Option<MistyJsonConfig>, String> {
    blocking(move || {
        let root = Path::new(&folder);
        reject_misty_json_symlink(root)?;
        read(root)
    })
    .await
}

#[tauri::command]
pub async fn project_misty_json_run(folder: String, script: String) -> Result<String, String> {
    blocking(move || {
        let root = Path::new(&folder);
        reject_misty_json_symlink(root)?;
        run(root, &script)
    })
    .await
}

#[tauri::command]
pub async fn project_misty_json_on_worktree_create(
    repo_root: String,
    worktree_path: String,
) -> Result<MistyJsonHookReport, String> {
    blocking(move || {
        let repo = Path::new(&repo_root);
        let worktree = Path::new(&worktree_path);
        reject_misty_json_symlink(repo)?;
        reject_misty_json_symlink(worktree)?;
        apply_worktree_create_hooks(repo, worktree)
    })
    .await
}

#[tauri::command]
pub fn project_misty_json_trust(
    webview: tauri::Webview,
    folder: String,
    file: String,
    sha256: String,
) -> Result<(), String> {
    crate::project::person_window(&webview)?;
    let root = Path::new(&folder);
    reject_misty_json_symlink(root)?;
    trust_repo_script(root, &file, &sha256)
}

#[tauri::command]
pub async fn project_misty_json_write_scripts(
    webview: tauri::Webview,
    folder: String,
    scripts: MistyJsonScriptsByOs,
) -> Result<MistyJsonConfig, String> {
    let account = window_account(&webview)?;
    let root = crate::project::linked_path(webview.app_handle(), &account, &folder).await?;
    blocking(move || {
        reject_misty_json_symlink(&root)?;
        let saved = write_scripts_config(&root, scripts)?;
        if let (Some(file), Some(sha)) = (saved.source_file.as_deref(), saved.sha256.as_deref()) {
            let _ = trust_repo_script(&root, file, sha);
        }
        Ok(saved)
    })
    .await
}

#[tauri::command]
pub async fn project_misty_json_run_setup_visible(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    run_id: String,
    repo_root: String,
    worktree_path: String,
) -> Result<SetupStreamOutcome, String> {
    let account = window_account(&webview)?;
    let linked_repo =
        crate::project::linked_path(webview.app_handle(), &account, &repo_root).await?;
    let linked_worktree =
        crate::project::linked_path(webview.app_handle(), &account, &worktree_path).await?;
    blocking(move || {
        reject_misty_json_symlink(&linked_repo)?;
        reject_misty_json_symlink(&linked_worktree)?;
        run_worktree_setup_streaming(&linked_repo, &linked_worktree, move |chunk| {
            let _ = app.emit(
                "misty:worktree-setup-log",
                json!({
                    "runId": run_id,
                    "chunk": chunk,
                }),
            );
        })
    })
    .await
}

#[tauri::command]
pub fn worktree_agent_policy_get(webview: tauri::Webview) -> Result<AgentWorktreePolicy, String> {
    crate::project::person_window(&webview)?;
    Ok(read_agent_worktree_policy())
}

#[tauri::command]
pub fn worktree_agent_policy_set(
    webview: tauri::Webview,
    policy: AgentWorktreePolicy,
) -> Result<AgentWorktreePolicy, String> {
    crate::project::person_window(&webview)?;
    write_agent_worktree_policy(policy)?;
    Ok(policy)
}

#[tauri::command]
pub fn shell_config_get(
    webview: tauri::Webview,
) -> Result<misty_core::project::shell_config::ShellConfig, String> {
    crate::project::person_window(&webview)?;
    Ok(misty_core::project::shell_config::read_shell_config())
}

#[tauri::command]
pub fn shell_config_save(
    webview: tauri::Webview,
    config: misty_core::project::shell_config::ShellConfig,
) -> Result<misty_core::project::shell_config::ShellConfig, String> {
    crate::project::person_window(&webview)?;
    misty_core::project::shell_config::write_shell_config(config)
}

#[tauri::command]
pub fn shell_config_detect(
    webview: tauri::Webview,
) -> Result<Vec<misty_core::project::shell_config::DetectedShell>, String> {
    crate::project::person_window(&webview)?;
    Ok(misty_core::project::shell_config::detect_available_shells())
}
