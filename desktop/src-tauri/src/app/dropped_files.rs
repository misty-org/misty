use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tauri::{DragDropEvent, Runtime, Webview, WebviewEvent, Window, WindowEvent};

const REMEMBERED: usize = 64;
const LARGEST: u64 = 64 * 1024 * 1024;

static DROPPED: Mutex<VecDeque<PathBuf>> = Mutex::new(VecDeque::new());

pub fn window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event else {
        return;
    };
    remember_for(window.label(), paths);
}

pub fn webview_event<R: Runtime>(webview: &Webview<R>, event: &WebviewEvent) {
    let WebviewEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event else {
        return;
    };
    remember_for(webview.label(), paths);
}

fn remember_for(label: &str, paths: &[PathBuf]) {
    if crate::app::trusted_windows::app_command_policy::allows(label) {
        remember(paths);
    }
}

fn remember(paths: &[PathBuf]) {
    let Ok(mut dropped) = DROPPED.lock() else {
        return;
    };
    for path in paths {
        misty_core::files::allow_picked_file(path, misty_core::files::Access::Read);
        dropped.retain(|known| known != path);
        dropped.push_back(path.clone());
        while dropped.len() > REMEMBERED {
            dropped.pop_front();
        }
    }
}

fn was_dropped(path: &Path) -> bool {
    DROPPED
        .lock()
        .map(|dropped| dropped.iter().any(|known| known == path))
        .unwrap_or(false)
}

#[tauri::command]
pub async fn dropped_file_read(path: String) -> Result<tauri::ipc::Response, String> {
    let path = PathBuf::from(path);
    read(&path).map(tauri::ipc::Response::new)
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "That file".to_owned());
    if !was_dropped(path) {
        return Err(format!("{name} wasn't dropped on Misty."));
    }
    let meta = misty_core::files::fs::metadata(path)
        .map_err(|_| format!("Misty couldn't open {name}."))?;
    if meta.is_dir() {
        return Err(format!(
            "{name} is a folder. Drop the files inside it instead."
        ));
    }
    if meta.len() > LARGEST {
        return Err(format!("{name} is larger than 64 MiB."));
    }
    misty_core::files::fs::read(path).map_err(|_| format!("Misty couldn't read {name}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_files_that_were_dropped() {
        let dir = std::env::temp_dir().join(format!("misty-drop-{}", std::process::id()));
        misty_core::files::fs::create_dir_all(&dir).unwrap();
        let dropped = dir.join("notes.txt");
        let other = dir.join("secret.txt");
        misty_core::files::fs::write(&dropped, b"hello").unwrap();
        misty_core::files::fs::write(&other, b"nope").unwrap();

        remember(std::slice::from_ref(&dropped));

        assert_eq!(read(&dropped).unwrap(), b"hello");
        assert!(read(&other).unwrap_err().contains("wasn't dropped"));
        remember(std::slice::from_ref(&dir));
        assert!(read(&dir).unwrap_err().contains("folder"));
        let _ = misty_core::files::fs::remove_dir_all(&dir);
    }
}
