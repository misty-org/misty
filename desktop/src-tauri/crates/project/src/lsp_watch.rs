//! Tells a language server about files that changed outside the editor. Most servers watch the
//! project themselves; Go's relies on the editor for files that aren't open.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::lsp::LspLanguage;
use crate::lsp_session::path_to_uri;

/// How long to gather changes, so switching a branch is one message.
const GATHER: Duration = Duration::from_millis(400);

fn matters(root: &Path, path: &Path) -> bool {
    let Ok(inside) = path.strip_prefix(root) else {
        return false;
    };
    let skipped = inside
        .components()
        .any(|part| matches!(part.as_os_str().to_str(), Some(".git" | "node_modules")));
    let name = path.file_name().and_then(|name| name.to_str());
    !skipped
        && (path.extension().is_some_and(|ending| ending == "go")
            || matches!(name, Some("go.mod" | "go.sum" | "go.work")))
}

/// Folders git doesn't ignore. Linux watches one folder at a time and has few watches to give.
#[cfg(target_os = "linux")]
pub(crate) fn watch_all(watcher: &mut RecommendedWatcher, from: &Path) {
    let folders = ignore::WalkBuilder::new(from)
        .hidden(true)
        .build()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_dir()));
    for folder in folders {
        let _ = watcher.watch(folder.path(), RecursiveMode::NonRecursive);
    }
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn watch_all(watcher: &mut RecommendedWatcher, from: &Path) {
    let _ = watcher.watch(from, RecursiveMode::Recursive);
}

/// Stops watching when dropped.
pub(crate) struct Watching(
    #[allow(dead_code)] mpsc::Sender<PathBuf>,
    std::sync::Arc<()>,
);

/// Calls `changed` with addresses and whether each file is new (1), changed (2) or gone (3).
pub(crate) fn watch_sources(
    root: &Path,
    language: LspLanguage,
    changed: impl Fn(Vec<(String, u8)>) + Send + 'static,
) -> Option<Watching> {
    if language != LspLanguage::Go {
        return None;
    }
    let (found, paths) = mpsc::channel::<PathBuf>();
    let alive = std::sync::Arc::new(());
    let (watched, sender) = (std::sync::Arc::downgrade(&alive), found.clone());
    let root = root.to_path_buf();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        if matches!(event.kind, notify::EventKind::Access(_)) {
            return;
        }
        for path in event.paths {
            let _ = found.send(path);
        }
    })
    .ok()?;
    std::thread::Builder::new()
        .name("misty-lsp-watch".into())
        .spawn(move || {
            watch_all(&mut watcher, &root);
            while let Ok(first) = paths.recv() {
                std::thread::sleep(GATHER);
                if watched.upgrade().is_none() {
                    return;
                }
                let mut changes = BTreeMap::new();
                for path in std::iter::once(first).chain(paths.try_iter()) {
                    #[cfg(target_os = "linux")]
                    if path.is_dir() {
                        watch_all(&mut watcher, &path);
                    }
                    if matters(&root, &path) {
                        // A new file is reported as changed too, and servers read it either way.
                        let kind = if path.is_file() { 2 } else { 3 };
                        changes.insert(path_to_uri(&path), kind);
                    }
                }
                if !changes.is_empty() {
                    changed(changes.into_iter().collect());
                }
            }
        })
        .ok()?;
    Some(Watching(sender, alive))
}

impl Drop for Watching {
    fn drop(&mut self) {
        self.1 = std::sync::Arc::new(());
        // Wakes the thread, so it sees that nobody listens anymore.
        let _ = self.0.send(PathBuf::new());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_file_that_is_not_open_is_reported() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let (tell, told) = mpsc::channel();
        let _watching = watch_sources(&root, LspLanguage::Go, move |changes| {
            let _ = tell.send(changes);
        });
        assert!(watch_sources(&root, LspLanguage::Rust, |_| {}).is_none());
        // The watch starts on its own thread.
        let mut got = Vec::new();
        for round in 0..40 {
            std::fs::write(root.join("a.go"), format!("package a // {round}")).unwrap();
            std::fs::write(root.join("notes.txt"), "x").unwrap();
            if let Ok(changes) = told.recv_timeout(Duration::from_millis(500)) {
                got = changes;
                break;
            }
        }
        assert_eq!(got, [(path_to_uri(&root.join("a.go")), 2)]);
    }

    #[test]
    fn only_go_sources_outside_ignored_folders_matter() {
        let root = Path::new("/work");
        for (path, wanted) in [
            ("/work/a/b.go", true),
            ("/work/go.mod", true),
            ("/work/node_modules/x.go", false),
            ("/work/a.txt", false),
            ("/elsewhere/a.go", false),
        ] {
            assert_eq!(matters(root, Path::new(path)), wanted, "{path}");
        }
    }
}
