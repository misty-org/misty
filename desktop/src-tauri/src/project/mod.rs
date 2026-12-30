pub mod access;
pub mod file_protocol;
pub mod files;
pub mod html_preview;
mod linux_agents;
pub mod maintenance;
pub mod maintenance_cleanup;
pub mod misty_json;
pub mod open_app;
pub mod port_forward;
pub mod reveal;
pub mod server_wizard;
pub mod shared_workspace;
pub mod ssh_bridge;
pub mod ssh_requests;
pub mod ssh_setup;
pub mod terminal;
pub mod worktree_manager;

use std::path::{Path, PathBuf};

use tauri::Manager;

use crate::app::runtime::MistyRuntime;

pub(crate) fn person_window<R: tauri::Runtime>(webview: &tauri::Webview<R>) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only a profile's window can do this.".into())
    }
}

pub(crate) async fn linked_path<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    account: &str,
    path: &str,
) -> Result<PathBuf, String> {
    let asked = PathBuf::from(path);
    if !asked.is_absolute()
        || asked
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err("That path isn't in a linked folder.".into());
    }
    let db = app.state::<MistyRuntime>().environment.store();
    let account = account.to_string();
    tokio::task::spawn_blocking(move || {
        let real = match misty_core::files::fs::canonicalize(&asked) {
            Ok(real) => real,
            Err(_) => {
                let mut cursor = asked.as_path();
                let mut tail = Vec::new();
                let base = loop {
                    let name = cursor
                        .file_name()
                        .ok_or("That path isn't in a linked folder.")?;
                    tail.push(name.to_os_string());
                    cursor = cursor
                        .parent()
                        .ok_or("That path isn't in a linked folder.")?;
                    if let Ok(found) = misty_core::files::fs::canonicalize(cursor) {
                        break found;
                    }
                };
                tail.into_iter()
                    .rev()
                    .fold(base, |acc, part| acc.join(part))
            }
        };
        if crate::engines::store::is_linked(&db, &account, &real)? {
            Ok(real)
        } else {
            Err("That path isn't in a linked folder.".to_string())
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

pub(super) fn workspace_spelling(path: &Path) -> &Path {
    #[cfg(windows)]
    {
        dunce::simplified(path)
    }
    #[cfg(not(windows))]
    {
        path
    }
}

pub(crate) async fn workspace_folder<R: tauri::Runtime>(
    webview: &tauri::Webview<R>,
    account: &str,
    requested: &str,
) -> Result<PathBuf, String> {
    const INVALID: &str = "That workspace is no longer linked to this window.";
    let owned = || {
        !account.is_empty()
            && crate::agents::run_control::windows::account_of_window(webview.label()).as_deref()
                == Some(account)
    };
    person_window(webview)?;
    if !owned() || !Path::new(requested).is_absolute() {
        return Err(INVALID.into());
    }
    let db = webview
        .app_handle()
        .state::<MistyRuntime>()
        .environment
        .store();
    let asked = PathBuf::from(requested);
    let id = account.to_string();
    let path = tokio::task::spawn_blocking(move || -> Result<PathBuf, String> {
        let path = misty_core::files::fs::canonicalize(&asked).map_err(|_| INVALID)?;
        let db = db.connect().map_err(|_| INVALID)?;
        if !misty_core::files::fs::is_dir(&path)
            || workspace_spelling(&asked) != workspace_spelling(&path)
            || !crate::engines::store::in_linked_project(&db, &id, &path)?
        {
            return Err(INVALID.into());
        }
        Ok(path)
    })
    .await
    .map_err(|_| INVALID)??;
    if !owned() {
        return Err(INVALID.into());
    }
    Ok(path)
}
