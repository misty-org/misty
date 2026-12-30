//! On-demand per-folder sizes for the resource manager. Only totals cross the command boundary.
//! The existing checked walker handles path policy, disappearing directories and no-follow
//! traversal.
use super::{lock, person_window, ModeOwner};
use misty_core::files::disk::{placeholder_flags, walk::walk, ItemKind, WalkFlow, WalkFor};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, LazyLock, Mutex,
    },
    time::{Duration, Instant},
};

const STOPPED: &str = "Workspace scan stopped.";
const FAILED: &str = "Workspace size unavailable.";
const MAX_ITEMS: usize = 500_000;
const MAX_DURATION: Duration = Duration::from_secs(25);

struct Running {
    request: String,
    cancelled: Arc<AtomicBool>,
}

static ACTIVE: LazyLock<Mutex<HashMap<String, Running>>> = LazyLock::new(Default::default);

pub(crate) fn has_tracked_overlap(account: &str, folder: &Path) -> bool {
    let entries = super::tracked();
    entries.values().any(|entry| {
        entry.account == account
            && !entry.folder.as_os_str().is_empty()
            && (crate::engines::store::within(&entry.folder, folder)
                || crate::engines::store::within(folder, &entry.folder))
    })
}

struct Scan {
    window: String,
    cancelled: Arc<AtomicBool>,
}

impl Scan {
    fn start(window: &str, request: &str) -> Result<Self, String> {
        if request.is_empty() || request.len() > 80 {
            return Err(FAILED.into());
        }
        let mut active = lock(&ACTIVE);
        if active
            .get(window)
            .is_some_and(|scan| !scan.cancelled.load(Ordering::Relaxed))
        {
            return Err("Another workspace scan is running.".into());
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        active.insert(
            window.to_owned(),
            Running {
                request: request.to_owned(),
                cancelled: cancelled.clone(),
            },
        );
        Ok(Self {
            window: window.to_owned(),
            cancelled,
        })
    }

    fn cancel(window: &str, request: &str) {
        if let Some(running) = lock(&ACTIVE)
            .get(window)
            .filter(|entry| entry.request == request)
        {
            running.cancelled.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for Scan {
    fn drop(&mut self) {
        let mut active = lock(&ACTIVE);
        if active
            .get(&self.window)
            .is_some_and(|entry| Arc::ptr_eq(&entry.cancelled, &self.cancelled))
        {
            active.remove(&self.window);
        }
    }
}

#[derive(Default, Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceStorage {
    bytes: u64,
    files: u64,
    partial: bool,
}

fn measure(
    root: &Path,
    cancelled: &AtomicBool,
    still_owner: impl Fn() -> bool,
    limit: usize,
) -> Result<WorkspaceStorage, String> {
    let start = Instant::now();
    let mut result = WorkspaceStorage::default();
    let mut seen = HashSet::new();
    let mut visited = 0;
    if cancelled.load(Ordering::Relaxed) || !still_owner() {
        return Err(STOPPED.into());
    }
    walk(
        root,
        misty_core::files::Access::Read,
        WalkFor::Person,
        &mut |step| {
            if cancelled.load(Ordering::Relaxed) || (visited % 1024 == 0 && !still_owner()) {
                cancelled.store(true, Ordering::Relaxed);
                return Ok(WalkFlow::Stop);
            }
            if visited >= limit || start.elapsed() >= MAX_DURATION {
                result.partial = true;
                return Ok(WalkFlow::Stop);
            }
            visited += 1;
            let item = step.item;
            // Do not download cloud placeholders or follow link targets. Count
            // a local inode at most once per linked folder, even across hard links.
            if placeholder_flags(item.flags) {
                return Ok(WalkFlow::SkipDir);
            }
            if item.kind == ItemKind::File && (item.ino == 0 || seen.insert((item.dev, item.ino))) {
                result.bytes = result.bytes.saturating_add(item.len);
                result.files += 1;
            }
            Ok(WalkFlow::Continue)
        },
    )
    .map_err(|_| FAILED.to_string())?;
    if cancelled.load(Ordering::Relaxed) || !still_owner() {
        return Err(STOPPED.into());
    }
    Ok(result)
}

#[tauri::command]
pub async fn project_workspace_storage<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    mode_scope: String,
    request_id: String,
    folder: String,
) -> Result<WorkspaceStorage, String> {
    person_window(&webview)?;
    let label = webview.label().to_owned();
    let scan = Scan::start(&label, &request_id)?;
    let owner = ModeOwner::checked(&label, &mode_scope).await?;
    let root = crate::project::workspace_folder(&webview, &owner.0, &folder).await?;
    let (worker, client, path) = (scan.cancelled.clone(), owner.clone(), root.clone());
    let result = tokio::task::spawn_blocking(move || {
        measure(&path, &worker, || client.matches(&label), MAX_ITEMS)
    })
    .await
    .map_err(|_| FAILED.to_string())??;
    if crate::project::workspace_folder(&webview, &owner.0, &folder).await? != root
        || !owner.matches(webview.label())
        || scan.cancelled.load(Ordering::Relaxed)
    {
        return Err(STOPPED.into());
    }
    Ok(result)
}

#[tauri::command]
pub fn project_cancel_workspace_storage<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    request_id: String,
) -> Result<(), String> {
    person_window(&webview)?;
    Scan::cancel(webview.label(), &request_id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_is_window_and_request_local() {
        let old = Scan::start("one-storage-window", "first").unwrap();
        assert!(Scan::start("one-storage-window", "overlap").is_err());
        Scan::cancel("other-storage-window", "first");
        Scan::cancel("one-storage-window", "later");
        assert!(!old.cancelled.load(Ordering::Relaxed));
        Scan::cancel("one-storage-window", "first");
        assert!(old.cancelled.load(Ordering::Relaxed));
        let new = Scan::start("one-storage-window", "second").unwrap();
        drop(old);
        Scan::cancel("one-storage-window", "second");
        assert!(new.cancelled.load(Ordering::Relaxed));
    }

    #[test]
    fn measurement_never_returns_late_or_silently_incomplete_results() {
        let dir = tempfile::tempdir().unwrap();
        let root = misty_core::files::fs::canonicalize(dir.path()).unwrap();
        misty_core::files::fs::write(root.join("private-file-name"), "123").unwrap();
        let cancel = AtomicBool::new(false);
        let size = measure(&root, &cancel, || true, 10).unwrap();
        assert_eq!((size.files, size.bytes, size.partial), (1, 3, false));
        assert!(!serde_json::to_string(&size)
            .unwrap()
            .contains("private-file"));
        assert!(measure(&root, &cancel, || true, 0).unwrap().partial);
        assert!(measure(&root, &cancel, || false, 100).is_err());
        cancel.store(true, Ordering::Relaxed);
        assert!(measure(&root, &cancel, || true, 100).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn no_symlink_traversal_or_hard_link_double_counting() {
        let dir = tempfile::tempdir().unwrap();
        let root = misty_core::files::fs::canonicalize(dir.path()).unwrap();
        misty_core::files::fs::write(root.join("a"), "data").unwrap();
        std::fs::hard_link(root.join("a"), root.join("b")).unwrap();
        let other = tempfile::tempdir().unwrap();
        misty_core::files::fs::write(other.path().join("outside"), "outside").unwrap();
        std::os::unix::fs::symlink(other.path(), root.join("link")).unwrap();
        std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();
        let size = measure(&root, &AtomicBool::new(false), || true, 100).unwrap();
        assert_eq!((size.files, size.bytes, size.partial), (1, 4, false));
    }
}
