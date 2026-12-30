// The file panel: a linked folder's tree one level at a time with its Git-ignore state, a file's
// text (an image's bytes load by URL; see `file_protocol.rs`), the tree's new file,
// paste, move to trash, and search.
//
// Every path a window names passes `linked_path` first, and every read and write goes through the
// file gate.

#[cfg(test)]
mod commands_tests;
pub mod search;
#[cfg(test)]
mod tests;
pub mod workspace_changes;
pub mod workspace_mutation;
pub mod workspace_range;
pub mod workspace_save;
pub mod workspace_watch;

use std::path::Path;

use tauri::Manager;

use super::{linked_path, person_window};

use misty_core::project::copy::{paste, FileOpResult};
pub(crate) use misty_core::project::file_ops::move_to_trash;
pub(crate) use misty_core::project::files::{is_image, MAX_READ_BYTES};
pub use misty_core::project::files::{
    ProjectDirEntry as DirEntry, ProjectFileContent as FileContent,
};

/// The project crate asks the file gate about every path, as `misty_core::files::fs` does.
pub(crate) fn guard_projects() {
    use misty_core::files::{check, check_link, Access};
    use misty_core::project::disk::{set_gate, Use};
    set_gate(|path, what| match what {
        Use::Read => check(path, Access::Read),
        Use::Write => check(path, Access::Write),
        Use::ReadEntry => check_link(path, Access::Read),
        Use::WriteEntry => check_link(path, Access::Write),
    });
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

// A linked parent may contain other worktrees or projects. Workspace file operations narrow an
// existing account grant to exactly one canonical checkout.
async fn workspace_path<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    app: &tauri::AppHandle<R>,
    account: &str,
    path: &str,
    workspace_root: Option<&str>,
) -> Result<std::path::PathBuf, String> {
    let Some(workspace_root) = workspace_root else {
        return linked_path(app, account, path).await;
    };
    const DENIED: &str = "Choose a file in this workspace.";
    use super::workspace_spelling;
    let root = super::workspace_folder(webview, account, workspace_root).await?;
    let asked = workspace_spelling(Path::new(path));
    let relative = asked
        .strip_prefix(workspace_spelling(&root))
        .map_err(|_| DENIED)?;
    for component in relative.components() {
        let std::path::Component::Normal(name) = component else {
            return Err(DENIED.into());
        };
        let text = name.to_string_lossy();
        if text.eq_ignore_ascii_case(".git") || text.contains([':', '\\']) {
            return Err(DENIED.into());
        }
    }
    let resolved = linked_path(app, account, path).await?;
    if workspace_spelling(&resolved) != asked || !resolved.starts_with(&root) {
        return Err(DENIED.into());
    }
    Ok(resolved)
}

#[cfg(test)]
pub(crate) fn list_dir_blocking(
    dir: &Path,
    ignore_root: Option<&Path>,
) -> Result<Vec<DirEntry>, String> {
    misty_core::project::files::list_folder(dir, ignore_root, false)
}

#[tauri::command]
pub async fn project_list_dir<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    account: String,
    path: String,
    git_ignore_root: Option<String>,
    workspace_root: Option<String>,
) -> Result<Vec<DirEntry>, String> {
    person_window(&webview)?;
    let dir = workspace_path(&webview, &app, &account, &path, workspace_root.as_deref()).await?;
    let workspace = workspace_root.is_some();
    let root = match workspace_root.or(git_ignore_root) {
        Some(root) => Some(linked_path(&app, &account, &root).await?),
        None => None,
    };
    blocking(move || misty_core::project::files::list_folder(&dir, root.as_deref(), workspace))
        .await
}

pub(crate) fn image_mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "apng" => "image/apng",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        _ => "image/png",
    }
}

pub(crate) fn read_file_blocking(file: &Path) -> Result<FileContent, String> {
    read_version(file, false)
}

fn read_version(file: &Path, workspace: bool) -> Result<FileContent, String> {
    // Taken before the text, so a change in between makes the first page request fail.
    let range = misty_core::files::fs::metadata(file)
        .ok()
        .filter(|_| workspace)
        .and_then(|meta| workspace_range::revision(file, &meta));
    let mut content = misty_core::project::files::read_path(file, workspace)?;
    if content.truncated {
        content.range_revision = range;
    }
    Ok(content)
}

#[tauri::command]
pub async fn project_read_file<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    account: String,
    path: String,
    workspace_root: Option<String>,
) -> Result<FileContent, String> {
    person_window(&webview)?;
    let file = workspace_path(&webview, &app, &account, &path, workspace_root.as_deref()).await?;
    let Some(root) = workspace_root else {
        return blocking(move || read_file_blocking(&file)).await;
    };
    // A read prompted by the file watcher can race grant revocation, account
    // switches or a path substitution. Return no contents from a stale grant.
    let target = file.clone();
    let read = blocking(move || read_version(&target, true)).await;
    if workspace_path(&webview, &app, &account, &path, Some(&root)).await? != file {
        return Err("This workspace file cannot be read.".into());
    }
    read
}

const MAX_BYTES: u64 = 100 * 1024 * 1024;

fn read_bytes_blocking(file: &Path) -> Result<Vec<u8>, String> {
    let name = file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "That file".to_owned());
    let meta = misty_core::files::fs::metadata(file)
        .map_err(|_| format!("Misty couldn't open {name}."))?;
    if meta.is_dir() {
        return Err(format!("{name} is a folder."));
    }
    if meta.len() > MAX_BYTES {
        return Err(format!("{name} is larger than 100 MB."));
    }
    misty_core::files::fs::read(file).map_err(|_| format!("Misty couldn't read {name}."))
}

#[tauri::command]
pub async fn project_read_bytes<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    account: String,
    path: String,
    workspace_root: Option<String>,
    range: Option<workspace_range::DatasetRange>,
) -> Result<tauri::ipc::Response, String> {
    person_window(&webview)?;
    let file = workspace_path(&webview, &app, &account, &path, workspace_root.as_deref()).await?;
    if let Some(range) = range {
        let root = workspace_root
            .as_deref()
            .ok_or(workspace_range::UNAVAILABLE)?;
        let target = file.clone();
        let bytes = blocking(move || workspace_range::read(&target, range)).await?;
        if workspace_path(&webview, &app, &account, &path, Some(root)).await? != file {
            return Err(workspace_range::UNAVAILABLE.into());
        }
        return Ok(tauri::ipc::Response::new(bytes));
    }
    blocking(move || read_bytes_blocking(&file))
        .await
        .map(tauri::ipc::Response::new)
}

#[tauri::command]
pub async fn project_write_file<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    account: String,
    path: String,
    content: String,
    workspace_root: Option<String>,
    expected: Option<String>,
) -> Result<(), String> {
    person_window(&webview)?;
    if workspace_root.is_some() != expected.is_some() {
        return Err("Reopen the workspace file before saving.".into());
    }
    let file = workspace_path(&webview, &app, &account, &path, workspace_root.as_deref()).await?;
    blocking(move || {
        let _guard = workspace_save::SAVES
            .lock()
            .map_err(|_| "Saving is unavailable.")?;
        if let Some(previous) = expected {
            return workspace_save::save_existing_text(&file, &previous, &content);
        }
        misty_core::files::fs::write(&file, content)
            .map_err(|error| format!("Couldn't save {}: {error}", file.display()))
    })
    .await
}

#[tauri::command]
pub async fn project_create_file<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    account: String,
    path: String,
) -> Result<(), String> {
    person_window(&webview)?;
    let file = linked_path(&app, &account, &path).await?;
    blocking(move || {
        misty_core::files::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)
            .map(|_| ())
            .map_err(|error| format!("Couldn't make {}: {error}", file.display()))
    })
    .await
}

#[tauri::command]
pub async fn project_trash<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    account: String,
    path: String,
) -> Result<(), String> {
    person_window(&webview)?;
    let target = linked_path(&app, &account, &path).await?;
    let store = app
        .state::<crate::app::runtime::MistyRuntime>()
        .environment
        .store();
    let roots = blocking(move || crate::engines::store::all_folders(&store)).await?;
    if roots.contains(&target) {
        return Err("A linked folder can't be moved to the trash from here.".into());
    }
    blocking(move || {
        move_to_trash(&target)
            .map_err(|error| format!("Couldn't move {} to the trash: {error}", target.display()))
    })
    .await
}

#[tauri::command]
pub async fn project_paste<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    account: String,
    source: String,
    target_dir: String,
) -> Result<FileOpResult, String> {
    person_window(&webview)?;
    let source = linked_path(&app, &account, &source).await?;
    let dir = linked_path(&app, &account, &target_dir).await?;
    blocking(move || paste(&source, &dir)).await
}
