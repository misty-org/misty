#[cfg(windows)]
mod windows;

#[cfg(windows)]
use tauri::Manager;
use tauri::Webview;

use crate::files::pick::Pick;

#[cfg(windows)]
pub(crate) fn person_of(page: &Webview) -> Option<Webview> {
    let window = page.window().label().to_owned();
    page.app_handle().webviews().into_values().find(|webview| {
        crate::browser::app_windows::is_person_window(webview.label())
            && webview.window().label() == window
    })
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn pick_for(multiple: bool, folders: bool, accept: Vec<String>) -> Pick {
    let mut pick = Pick::file("Open");
    pick.multiple = multiple;
    pick.folders = folders;
    pick.accept = accept
        .into_iter()
        .map(|kind| kind.trim().to_ascii_lowercase())
        .filter(|kind| !kind.is_empty())
        .map(|kind| {
            if kind.starts_with('.') || kind.contains('/') {
                kind
            } else {
                format!(".{kind}")
            }
        })
        .collect();
    pick
}

pub(crate) fn install(page: &Webview) -> Result<(), String> {
    #[cfg(windows)]
    return windows::install(page);
    #[cfg(not(windows))]
    {
        let _ = page;
        Ok(())
    }
}
