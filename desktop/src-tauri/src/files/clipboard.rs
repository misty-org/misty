use std::sync::{LazyLock, Mutex};

use misty_core::files::disk::fs_files;
use serde::Serialize;

use super::{asked_path, person_window, system_clipboard as system};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardFiles {
    pub paths: Vec<String>,
    pub cut: bool,
    /// Changes whenever something is copied, where the system says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stamp: Option<u64>,
}

struct Written {
    paths: Vec<String>,
    cut: bool,
    change_count: Option<u64>,
}

static WRITTEN: LazyLock<Mutex<Option<Written>>> = LazyLock::new(Mutex::default);

fn written() -> std::sync::MutexGuard<'static, Option<Written>> {
    WRITTEN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[tauri::command]
pub async fn files_clipboard_set(
    app: tauri::AppHandle,
    webview: tauri::Webview,
    paths: Vec<String>,
    cut: bool,
) -> Result<(), String> {
    person_window(&webview)?;
    let mut kept = Vec::new();
    for path in &paths {
        let path = asked_path(path)?;
        if fs_files::exists(&path) {
            kept.push(path.display().to_string());
        }
    }
    if kept.is_empty() {
        return Err("Nothing to copy.".into());
    }
    let change_count = system::write_checked_paths_on_main_thread(&app, kept.clone())
        .await
        .unwrap_or(None);
    *written() = Some(Written {
        paths: kept,
        cut,
        change_count,
    });
    Ok(())
}

#[tauri::command]
pub async fn files_clipboard(
    app: tauri::AppHandle,
    webview: tauri::Webview,
) -> Result<ClipboardFiles, String> {
    person_window(&webview)?;
    let snapshot = system::snapshot_on_main_thread(&app).await?;
    let guard = written();
    let ours = guard.as_ref();
    if snapshot.change_count.is_none() && snapshot.paths.is_empty() {
        return Ok(match ours {
            Some(written) => ClipboardFiles {
                paths: written.paths.clone(),
                cut: written.cut,
                stamp: None,
            },
            None => ClipboardFiles {
                paths: Vec::new(),
                cut: false,
                stamp: None,
            },
        });
    }
    let cut = ours.is_some_and(|written| {
        written.cut
            && written.change_count.is_some()
            && written.change_count == snapshot.change_count
    });
    Ok(ClipboardFiles {
        paths: snapshot.paths,
        cut,
        stamp: snapshot.change_count,
    })
}
