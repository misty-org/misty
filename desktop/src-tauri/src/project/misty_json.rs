//! A repository's own scripts, for a folder on this computer. The project crate does the work.

use std::path::Path;

pub(crate) use ::project::repo_scripts::*;

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|err| err.to_string())?
}

#[tauri::command]
pub async fn project_misty_json_read(folder: String) -> Result<Option<MistyJsonConfig>, String> {
    blocking(move || read(Path::new(&folder))).await
}

#[tauri::command]
pub async fn project_misty_json_run(folder: String, script: String) -> Result<String, String> {
    blocking(move || run(Path::new(&folder), &script)).await
}

#[tauri::command]
pub async fn project_misty_json_on_worktree_create(
    repo_root: String,
    worktree_path: String,
) -> Result<MistyJsonHookReport, String> {
    blocking(move || {
        apply_worktree_create_hooks(Path::new(&repo_root), Path::new(&worktree_path))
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
    trust_repo_script(Path::new(&folder), &file, &sha256)
}
