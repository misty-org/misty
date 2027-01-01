// Tells a window that something changed in an open workspace. The window only gets a status and
// reads what it shows again, so no path or name leaves here.
use super::{blocking, person_window, workspace_watch::Signal};
use misty_core::project::folder_watch::{watch_folder, FolderWatch};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use tokio::sync::Notify;

const UNAVAILABLE: &str = "This workspace cannot be monitored.";
const MAX_PER_WINDOW: usize = 32;
const WAIT: Duration = Duration::from_secs(30);
/// A page that reloads can't say it stopped listening.
const FORGOTTEN: Duration = Duration::from_secs(90);

type Key = (String, String, uuid::Uuid);

struct Watched {
    folder: std::path::PathBuf,
    /// Keeps one change until the window asks again, so none is missed in between.
    changed: Arc<Notify>,
    stopped: Arc<Notify>,
    asked: Instant,
    _watch: FolderWatch,
}

static WATCHED: LazyLock<Mutex<HashMap<Key, Watched>>> = LazyLock::new(Mutex::default);

fn watched() -> MutexGuard<'static, HashMap<Key, Watched>> {
    WATCHED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether a workspace is watched yet. A program that was just built starts its first watch slowly on a Mac.
#[cfg(test)]
pub(super) fn is_watched(watch_id: &str) -> bool {
    watched().keys().any(|key| key.2.to_string() == watch_id)
}

fn stop(matching: impl Fn(&Key, &Watched) -> bool) {
    watched().retain(|key, each| {
        let stops = matching(key, each);
        if stops {
            each.stopped.notify_one();
        }
        !stops
    });
}

pub(crate) fn cancel_window(label: &str) {
    stop(|key, _| key.0 == label);
}

/// Waits until something in the workspace changes. Asking again with the same id carries on.
#[tauri::command]
pub async fn project_workspace_changed<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    workspace_root: String,
    watch_id: String,
    stop_watching: Option<bool>,
) -> Result<Signal, String> {
    person_window(&webview)?;
    let key = (
        webview.label().to_owned(),
        account.clone(),
        uuid::Uuid::parse_str(&watch_id).map_err(|_| UNAVAILABLE)?,
    );
    if stop_watching == Some(true) {
        stop(|each, _| *each == key);
        return Ok(Signal::Cancelled);
    }
    let linked = || crate::project::workspace_folder(&webview, &account, &workspace_root);
    let folder = linked().await?;
    stop(|_, each| each.asked.elapsed() > FORGOTTEN);
    let known = watched().contains_key(&key);
    if !known {
        if watched().keys().filter(|each| each.0 == key.0).count() >= MAX_PER_WINDOW {
            return Err(UNAVAILABLE.into());
        }
        let changed = Arc::new(Notify::new());
        let (tell, root) = (changed.clone(), folder.clone());
        let watch = blocking(move || {
            watch_folder(&root, move || tell.notify_one()).ok_or_else(|| UNAVAILABLE.to_owned())
        })
        .await?;
        watched().insert(
            key.clone(),
            Watched {
                folder: folder.clone(),
                changed,
                stopped: Arc::new(Notify::new()),
                asked: Instant::now(),
                _watch: watch,
            },
        );
    }
    let (changed, stopped) = {
        let mut all = watched();
        let each = all.get_mut(&key).ok_or(UNAVAILABLE)?;
        if each.folder != folder {
            return Err(UNAVAILABLE.into());
        }
        each.asked = Instant::now();
        (each.changed.clone(), each.stopped.clone())
    };
    let signal = tokio::select! {
        biased;
        _ = stopped.notified() => return Ok(Signal::Cancelled),
        _ = changed.notified() => Signal::Changed,
        _ = tokio::time::sleep(WAIT) => Signal::Timeout,
    };
    // Say nothing more once the folder is no longer linked.
    if linked().await.ok().as_ref() != Some(&folder) {
        stop(|each, _| *each == key);
        return Err(UNAVAILABLE.into());
    }
    Ok(signal)
}
