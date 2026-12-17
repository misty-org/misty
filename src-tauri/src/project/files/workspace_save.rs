// Keep the native close guard independent of T3 recovery. The host receives
// one boolean per originating renderer. No draft text or path is persisted.
use super::{person_window, MAX_READ_BYTES};
use ::files::fs;
use std::{
    collections::BTreeSet,
    io::{Read, Write},
    path::Path,
    sync::Mutex,
};

pub(crate) static SAVES: Mutex<()> = Mutex::new(());
static DIRTY: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

pub(crate) fn set_dirty(label: &str, dirty: bool) {
    let mut windows = DIRTY.lock().unwrap_or_else(|e| e.into_inner());
    if dirty {
        windows.insert(label.into());
    } else {
        windows.remove(label);
    }
}

// Other windows expose an aggregate guard, never draft paths or data.
pub(crate) fn another_dirty_window(label: &str, account: &str) -> bool {
    let windows = DIRTY.lock().unwrap_or_else(|e| e.into_inner());
    windows.iter().any(|other| {
        other != label
            && crate::agents::run_control::windows::account_of_window(other).as_deref()
                == Some(account)
    })
}

pub(crate) fn dirty_count(label: Option<&str>) -> usize {
    let windows = DIRTY.lock().unwrap_or_else(|e| e.into_inner());
    label.map_or(windows.len(), |key| usize::from(windows.contains(key)))
}
#[tauri::command]
pub fn project_workspace_dirty<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    dirty: bool,
) -> Result<(), String> {
    person_window(&webview)?;
    set_dirty(webview.label(), dirty);
    Ok(())
}

const CHANGED: &str =
    "This file changed on disk. Copy your edits or discard them and reopen the file.";
const INVALID: &str = "This workspace file is not editable.";
fn check_snapshot(path: &Path, expected: &str) -> Result<std::fs::Permissions, String> {
    let meta = fs::symlink_metadata(path).map_err(|_| CHANGED)?;
    if !meta.is_file()
        || meta.permissions().readonly()
        || fs::canonicalize(path).ok().as_deref() != Some(path)
    {
        return Err(INVALID.into());
    }
    if meta.len() != expected.len() as u64 {
        return Err(CHANGED.into());
    }
    let mut actual = Vec::with_capacity(expected.len());
    fs::File::open(path)
        .map_err(|_| INVALID)?
        .take((MAX_READ_BYTES + 1) as u64)
        .read_to_end(&mut actual)
        .map_err(|_| INVALID)?;
    if actual != expected.as_bytes() {
        return Err(CHANGED.into());
    }
    Ok(meta.permissions())
}

// Stage in the same directory, never truncate the original in place. Comparing
// the exact UTF-8 bytes also rejects a lossy preview or an agent's concurrent edit.
pub(crate) fn save_existing_text(path: &Path, expected: &str, content: &str) -> Result<(), String> {
    if expected.len() > MAX_READ_BYTES
        || content.len() > MAX_READ_BYTES
        || expected.contains('\0')
        || content.contains('\0')
        || super::is_image(path)
    {
        return Err(INVALID.into());
    }
    let permissions = check_snapshot(path, expected)?;
    if content == expected {
        return Ok(());
    }
    let folder = path.parent().ok_or(INVALID)?;
    let temp = folder.join(format!(".misty-{}.tmp", uuid::Uuid::new_v4().simple()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut staged = options
        .open(&temp)
        .map_err(|_| "Couldn't stage this file.")?;
    let result = (|| -> Result<(), String> {
        staged
            .write_all(content.as_bytes())
            .and_then(|()| staged.sync_all())
            .map_err(|_| "Couldn't save the complete file.")?;
        drop(staged);
        #[cfg(unix)]
        let permissions = {
            use std::os::unix::fs::PermissionsExt;
            std::fs::Permissions::from_mode(permissions.mode() & 0o777)
        };
        fs::set_permissions(&temp, permissions).map_err(|_| INVALID)?;
        check_snapshot(path, expected)?;
        fs::rename(&temp, path).map_err(|_| "Couldn't replace this file.".into())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
