// The host receives one boolean per originating renderer. No draft text or path is persisted.
use super::person_window;
pub(crate) use misty_core::project::files::{save_existing_text, SAVES};
use std::{collections::BTreeSet, sync::Mutex};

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
