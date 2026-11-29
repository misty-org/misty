#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(any(target_os = "linux", windows))]
use tauri::Manager;
use tauri::Webview;

use crate::files::pick::Pick;

#[cfg(any(target_os = "linux", windows))]
pub(crate) fn person_of(page: &Webview) -> Option<Webview> {
    let window = page.window().label().to_owned();
    page.app_handle().webviews().into_values().find(|webview| {
        crate::browser::app_windows::is_person_window(webview.label())
            && webview.window().label() == window
    })
}

#[cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code))]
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
    #[cfg(target_os = "linux")]
    return linux::install(page);
    #[cfg(windows)]
    return windows::install(page);
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = page;
        Ok(())
    }
}
