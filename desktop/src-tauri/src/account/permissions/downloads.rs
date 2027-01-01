use std::path::PathBuf;

use tauri::AppHandle;

use super::store;

const SCOPE: &str = "grant:downloads";

fn downloads_folder() -> Option<PathBuf> {
    dirs::download_dir().filter(|path| path.is_absolute())
}

pub fn downloads_granted(app: &AppHandle) -> bool {
    store::read(app, SCOPE)
}

pub fn restore_downloads_grant(app: &AppHandle) {
    if downloads_granted(app) {
        if let Some(folder) = downloads_folder() {
            misty_core::files::allow_downloads_folder(&folder);
        }
    }
}

pub fn revoke_downloads_folder(app: &AppHandle) {
    store::write(app, SCOPE, false);
    misty_core::files::revoke_downloads_folder();
}
