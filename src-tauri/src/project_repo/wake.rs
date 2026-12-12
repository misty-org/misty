use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};

pub(crate) fn person_window(webview: &tauri::Webview) -> Result<(), String> {
    if crate::browser::app_windows::is_person_window(webview.label()) {
        Ok(())
    } else {
        Err("Only Misty's own windows can do that.".into())
    }
}

static WAKES: LazyLock<Mutex<HashSet<i64>>> = LazyLock::new(Default::default);

#[tauri::command]
pub fn project_wake_claim(webview: tauri::Webview, message_id: i64) -> Result<bool, String> {
    person_window(&webview)?;
    let mut claimed = WAKES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if claimed.len() > 4096 {
        claimed.clear();
    }
    Ok(claimed.insert(message_id))
}
