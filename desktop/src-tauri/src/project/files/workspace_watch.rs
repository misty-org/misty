// A short-lived file-specific wakeup. The renderer only gets a status, never
// a path, bytes, a grant, or events from elsewhere in the watched directory.
use super::{blocking, person_window, read_version, workspace_path};
use crate::project::workspace_spelling;
use notify::{RecursiveMode, Watcher};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::Duration,
};
use tokio::sync::{mpsc, watch};

const UNAVAILABLE: &str = "This workspace file cannot be monitored.";
const MAX_PER_WINDOW: usize = 24;
type LeaseKey = (String, String, uuid::Uuid);
static WATCHES: LazyLock<Mutex<HashMap<LeaseKey, watch::Sender<bool>>>> =
    LazyLock::new(Mutex::default);

#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Signal {
    Changed,
    Timeout,
    Cancelled,
}

struct Lease(LeaseKey);
impl Lease {
    fn register(key: LeaseKey) -> Result<(Self, watch::Receiver<bool>), String> {
        let mut watches = WATCHES.lock().map_err(|_| UNAVAILABLE)?;
        if watches.contains_key(&key)
            || watches.keys().filter(|owner| owner.0 == key.0).count() >= MAX_PER_WINDOW
        {
            return Err(UNAVAILABLE.into());
        }
        let (send, receive) = watch::channel(false);
        watches.insert(key.clone(), send);
        Ok((Self(key), receive))
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        if let Ok(mut watches) = WATCHES.lock() {
            watches.remove(&self.0);
        }
    }
}

pub(crate) fn cancel_window(label: &str) {
    if let Ok(watches) = WATCHES.lock() {
        for (key, task) in watches.iter() {
            if key.0 == label {
                let _ = task.send(true);
            }
        }
    }
}

fn observes(event: &notify::Event, file: &Path) -> bool {
    event.need_rescan()
        || (!event.kind.is_access()
            && event
                .paths
                .iter()
                .any(|p| workspace_spelling(p) == workspace_spelling(file)))
}

fn watch_parent(file: PathBuf, sender: mpsc::Sender<()>) -> Option<notify::RecommendedWatcher> {
    // Atomic saves swap the inode. Observe only the exact path in its parent.
    let parent = file.parent()?.to_owned();
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<notify::Event>| {
        if result.as_ref().map_or(true, |event| observes(event, &file)) {
            let _ = sender.try_send(());
        }
    })
    .ok()?;
    watcher.watch(&parent, RecursiveMode::NonRecursive).ok()?;
    Some(watcher)
}

fn differs(file: &Path, expected: &str) -> bool {
    if !misty_core::files::fs::symlink_metadata(file).is_ok_and(|m| m.is_file())
        || misty_core::files::fs::canonicalize(file).ok().as_deref() != Some(file)
    {
        return true;
    }
    read_version(file, true)
        .ok()
        .and_then(|content| content.revision)
        .as_deref()
        != Some(expected)
}

#[tauri::command]
pub async fn project_workspace_file_changed<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    webview: tauri::Webview<R>,
    account: String,
    workspace_root: String,
    path: String,
    watch_id: String,
    revision: Option<String>,
) -> Result<Signal, String> {
    person_window(&webview)?;
    let key = (
        webview.label().to_owned(),
        account.clone(),
        uuid::Uuid::parse_str(&watch_id).map_err(|_| UNAVAILABLE)?,
    );
    // Cancelling by nonce is restricted to its own originating window/account.
    // This must still work after a checkout grant is removed.
    let Some(revision) = revision else {
        if let Some(task) = WATCHES.lock().map_err(|_| UNAVAILABLE)?.get(&key) {
            let _ = task.send(true);
        }
        return Ok(Signal::Cancelled);
    };
    if revision.len() != 64 || !revision.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(UNAVAILABLE.into());
    }
    let (_lease, mut cancelled) = Lease::register(key)?;
    let resolve = || workspace_path(&webview, &app, &account, &path, Some(&workspace_root));
    let file = resolve().await.map_err(|_| UNAVAILABLE)?;
    if *cancelled.borrow() {
        return Ok(Signal::Cancelled);
    }
    // Reject the checkout directory itself, whose parent could be outside the grant.
    if workspace_spelling(&file) == workspace_spelling(Path::new(&workspace_root)) {
        return Err(UNAVAILABLE.into());
    }
    let target = file.clone();
    let (sender, mut events) = mpsc::channel(1);
    let watcher = blocking(move || {
        if !misty_core::files::fs::symlink_metadata(&target).is_ok_and(|m| m.is_file())
            || misty_core::files::fs::canonicalize(&target).ok().as_deref() != Some(&target)
        {
            return Ok(None);
        }
        Ok(watch_parent(target, sender))
    })
    .await?;
    let supported = watcher.is_some();
    let check = || async {
        if resolve().await.map_err(|_| UNAVAILABLE)? != file {
            return Err(UNAVAILABLE.to_owned());
        }
        let target = file.clone();
        let expected = revision.clone();
        let changed = blocking(move || Ok(differs(&target, &expected))).await?;
        if resolve().await.map_err(|_| UNAVAILABLE)? != file {
            return Err(UNAVAILABLE.to_owned());
        }
        Ok::<bool, String>(changed)
    };
    // Establish the watch before checking the revision, closing the gap between
    // the initial read and subscription, including saves with identical mtimes.
    let deadline =
        tokio::time::Instant::now() + Duration::from_secs(if supported { 30 } else { 4 });
    loop {
        if *cancelled.borrow() {
            return Ok(Signal::Cancelled);
        }
        let changed = check().await?;
        if *cancelled.borrow() {
            return Ok(Signal::Cancelled);
        }
        if changed {
            return Ok(Signal::Changed);
        }
        if tokio::time::Instant::now() >= deadline {
            return Ok(Signal::Timeout);
        }
        loop {
            tokio::select! {
                biased;
                _ = cancelled.changed()=>return Ok(Signal::Cancelled),
                _ = tokio::time::sleep_until(deadline)=>break,
                signal = events.recv(), if supported=>{
                    if signal.is_none(){return Err(UNAVAILABLE.into());}
                    tokio::time::sleep(Duration::from_millis(90)).await;
                    break;
                }
                _ = tokio::time::sleep(Duration::from_secs(3))=>{
                    // Stop on revoked access even if this file never changes.
                    if resolve().await.map_err(|_|UNAVAILABLE)?!=file{return Err(UNAVAILABLE.into());}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_exact_paths_can_wake_a_watch() {
        let file = PathBuf::from("a/name.txt");
        let event = notify::Event::new(notify::EventKind::Remove(notify::event::RemoveKind::File));
        assert!(!observes(
            &event.clone().add_path(PathBuf::from("a/neighbor.txt")),
            &file
        ));
        assert!(!observes(
            &event.clone().add_path(PathBuf::from("b/name.txt")),
            &file
        ));
        assert!(observes(&event.add_path(file.clone()), &file));
    }

    #[test]
    fn teardown_closes_only_this_window_and_releases_the_slot() {
        let owner = (
            "watch-test".to_string(),
            "person".to_string(),
            uuid::Uuid::new_v4(),
        );
        let (lease, cancelled) = Lease::register(owner.clone()).unwrap();
        assert!(Lease::register(owner.clone()).is_err());
        cancel_window("other-window");
        assert!(!*cancelled.borrow());
        cancel_window("watch-test");
        assert!(*cancelled.borrow());
        drop(lease);
        assert!(Lease::register(owner).is_ok());
    }
}
