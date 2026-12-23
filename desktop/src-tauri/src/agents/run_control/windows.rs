use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock, PoisonError},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Runtime};

fn windows() -> &'static Mutex<HashMap<String, String>> {
    static WINDOWS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    WINDOWS.get_or_init(Default::default)
}

pub(crate) fn note_window(label: &str, account: &str) {
    windows()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(label.to_owned(), account.to_owned());
}

pub(crate) fn account_of_window(label: &str) -> Option<String> {
    windows()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(label)
        .cloned()
}

fn labels_for(all: &HashMap<String, String>, account: &str) -> Vec<String> {
    all.iter()
        .filter(|(_, held)| account.is_empty() || held.as_str() == account)
        .map(|(label, _)| label.clone())
        .collect()
}

pub(crate) fn emit_to_account<R: Runtime, S: Serialize + Clone>(
    app: &AppHandle<R>,
    account: &str,
    event: &str,
    payload: S,
) {
    let labels = labels_for(
        &windows().lock().unwrap_or_else(PoisonError::into_inner),
        account,
    );
    for label in labels {
        let _ = app.emit_to(label.as_str(), event, payload.clone());
    }
}

fn own_labels(all: &HashMap<String, String>, account: &str) -> Vec<String> {
    all.iter()
        .filter(|(label, held)| {
            held.as_str() == account && crate::browser::app_windows::is_person_window(label)
        })
        .map(|(label, _)| label.clone())
        .collect()
}

/// Whether a window of exactly this account is open.
pub(crate) fn has_own<R: Runtime>(app: &AppHandle<R>, account: &str) -> bool {
    use tauri::Manager;
    own_labels(
        &windows().lock().unwrap_or_else(PoisonError::into_inner),
        account,
    )
    .iter()
    .any(|label| app.get_window(label).is_some())
}

/// Tells only the windows of exactly this account. A run without one is told to nobody.
pub(crate) fn emit_to_own<R: Runtime, S: Serialize + Clone>(
    app: &AppHandle<R>,
    account: &str,
    event: &str,
    payload: S,
) {
    let labels = own_labels(
        &windows().lock().unwrap_or_else(PoisonError::into_inner),
        account,
    );
    for label in labels {
        let _ = app.emit_to(label.as_str(), event, payload.clone());
    }
}

#[tauri::command]
pub fn agent_window_account<R: Runtime>(
    webview: tauri::Webview<R>,
    account: String,
) -> Result<(), String> {
    if !crate::browser::app_windows::is_person_window(webview.label()) {
        return Err("Only a profile's window has an account.".into());
    }
    note_window(webview.label(), &account);
    crate::files::agent_ask::show_in(&webview, &account);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_accounts_own_windows_hear_it() {
        let all = HashMap::from([
            ("window-1".to_owned(), "a".to_owned()),
            ("window-2".to_owned(), "b".to_owned()),
        ]);
        assert_eq!(labels_for(&all, "a"), ["window-1"]);
        assert!(labels_for(&all, "c").is_empty());
        assert_eq!(labels_for(&all, "").len(), 2);
        assert_eq!(own_labels(&all, "a"), ["window-1"]);
        assert!(own_labels(&all, "").is_empty());
    }
}
