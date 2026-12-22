
#[cfg(windows)]
use tauri::Manager;


use crate::files::pick::Pick;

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

