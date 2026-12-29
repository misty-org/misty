//! Tells when files in a project change, so its file list and Git changes stay current. What
//! changed isn't told: whoever listens reads the project again, with its own access check.

use std::path::{Component, Path, PathBuf};
use std::sync::{mpsc, Arc, Weak};
use std::time::Duration;

use ignore::gitignore::{Gitignore, GitignoreBuilder};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::project::git_dirs;

/// How long to gather changes, so switching a branch is one message.
const GATHER: Duration = Duration::from_millis(250);

/// The parts of a Git folder that change what a checkout shows. The rest is Git's own storage.
const GIT_STATE: [&str; 9] = [
    "HEAD",
    "index",
    "packed-refs",
    "refs",
    "MERGE_HEAD",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "rebase-merge",
    "rebase-apply",
];

/// Folders git doesn't ignore. Linux watches one folder at a time and has few watches to give.
#[cfg(target_os = "linux")]
fn watch_all(watcher: &mut RecommendedWatcher, from: &Path) {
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
fn watch_all(watcher: &mut RecommendedWatcher, from: &Path) {
    let _ = watcher.watch(from, RecursiveMode::Recursive);
}

struct Rules {
    root: PathBuf,
    /// Where Git keeps a linked worktree's state, outside the worktree itself.
    git: Vec<PathBuf>,
    ignored: Gitignore,
}

fn ignored(root: &Path) -> Gitignore {
    let mut rules = GitignoreBuilder::new(root);
    rules.add(root.join(".gitignore"));
    rules.add(root.join(".git/info/exclude"));
    rules.build().unwrap_or_else(|_| Gitignore::empty())
}

fn git_state(inside: &Path) -> bool {
    let first = inside.components().next().and_then(|part| match part {
        Component::Normal(name) => name.to_str(),
        _ => None,
    });
    first.is_some_and(|name| GIT_STATE.contains(&name))
        && inside.extension().is_none_or(|ending| ending != "lock")
}

impl Rules {
    fn new(root: &Path, git: Vec<PathBuf>) -> Self {
        Self {
            root: root.to_path_buf(),
            git,
            ignored: ignored(root),
        }
    }

    fn matters(&self, path: &Path) -> bool {
        if let Some(inside) = self.git.iter().find_map(|git| path.strip_prefix(git).ok()) {
            return git_state(inside);
        }
        let Ok(inside) = path.strip_prefix(&self.root) else {
            return false;
        };
        let mut parts = inside.components();
        while let Some(part) = parts.next() {
            if part.as_os_str() == ".git" {
                return git_state(parts.as_path());
            }
        }
        // An ignored file still shows in the file list, but what a build writes inside an ignored
        // folder doesn't.
        let Some(folder) = inside
            .parent()
            .filter(|parent| parent.components().count() > 0)
        else {
            return true;
        };
        !folder
            .components()
            .any(|part| part.as_os_str() == "node_modules")
            && !self
                .ignored
                .matched_path_or_any_parents(folder, true)
                .is_ignore()
    }
}

/// Stops watching when dropped.
pub struct FolderWatch(mpsc::Sender<PathBuf>, Option<Arc<()>>);

impl Drop for FolderWatch {
    fn drop(&mut self) {
        self.1 = None;
        // Wakes the thread, so it sees that nobody listens anymore.
        let _ = self.0.send(PathBuf::new());
    }
}

/// Calls `changed` once for each burst of changes in `root`, which must be a real path.
/// Changes made after this returns are noticed.
pub fn watch_folder(root: &Path, changed: impl Fn() + Send + 'static) -> Option<FolderWatch> {
    let (found, paths) = mpsc::channel::<PathBuf>();
    let sender = found.clone();
    // Lost events could be about anything, which the folder itself stands for.
    let whole = root.to_path_buf();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        if event.kind.is_access() {
            return;
        }
        if event.need_rescan() {
            let _ = found.send(whole.clone());
        }
        for path in event.paths {
            let _ = found.send(path);
        }
    })
    .ok()?;
    let mut git = Vec::new();
    if let Ok(Some((admin, common))) = git_dirs::directories(root, &|_| true) {
        for folder in [admin, common] {
            if !git.contains(&folder) {
                git.push(folder);
            }
        }
    }
    watch_all(&mut watcher, root);
    for folder in &git {
        #[cfg(not(target_os = "linux"))]
        if folder.starts_with(root) {
            continue;
        }
        watch_git(&mut watcher, folder);
    }
    let alive = Arc::new(());
    let listening: Weak<()> = Arc::downgrade(&alive);
    let mut rules = Rules::new(root, git);
    std::thread::Builder::new()
        .name("misty-folder-watch".into())
        .spawn(move || {
            // Kept here, so it stops with the thread.
            #[allow(unused_mut, unused_variables)]
            let mut watcher = watcher;
            while let Ok(first) = paths.recv() {
                if listening.upgrade().is_none() {
                    return;
                }
                let mut told = false;
                let mut look = |path: PathBuf| {
                    #[cfg(target_os = "linux")]
                    if path.is_dir() && rules.matters(&path) {
                        watch_all(&mut watcher, &path);
                    }
                    if path.file_name().is_some_and(|name| name == ".gitignore") {
                        rules.ignored = ignored(&rules.root);
                    }
                    told |= rules.matters(&path);
                };
                look(first);
                std::thread::sleep(GATHER);
                paths.try_iter().for_each(&mut look);
                if listening.upgrade().is_none() {
                    return;
                }
                if told {
                    changed();
                }
            }
        })
        .ok()?;
    Some(FolderWatch(sender, Some(alive)))
}

/// Git's state is a few files at the top and the branches under `refs`.
fn watch_git(watcher: &mut notify::RecommendedWatcher, folder: &Path) {
    use notify::{RecursiveMode, Watcher};
    let _ = watcher.watch(folder, RecursiveMode::NonRecursive);
    let _ = watcher.watch(&folder.join("refs"), RecursiveMode::Recursive);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_and_gits_own_storage_are_not_changes() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        std::fs::write(root.join(".gitignore"), "target/\n*.log\n").unwrap();
        let rules = Rules::new(&root, vec![PathBuf::from("/elsewhere/.git/worktrees/one")]);
        for path in [
            "a.txt",
            "src/a.txt",
            "target",
            "run.log",
            ".git/HEAD",
            ".git/index",
            ".git/refs/heads/main",
        ] {
            assert!(rules.matters(&root.join(path)), "{path}");
        }
        for path in [
            "target/debug/a",
            "node_modules/a/b.js",
            ".git/objects/ab/cd",
            ".git/index.lock",
            ".git/logs/HEAD",
            ".git",
        ] {
            assert!(!rules.matters(&root.join(path)), "{path}");
        }
        assert!(rules.matters(Path::new("/elsewhere/.git/worktrees/one/index")));
        assert!(!rules.matters(Path::new("/elsewhere/a.txt")));
    }

    #[test]
    fn a_new_file_is_told_and_a_dropped_watch_is_silent() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let (tell, told) = mpsc::channel();
        let watch = watch_folder(&root, move || {
            let _ = tell.send(());
        })
        .unwrap();
        std::fs::write(root.join("a.txt"), "a").unwrap();
        told.recv_timeout(Duration::from_secs(10)).unwrap();
        drop(watch);
        // The sender goes with the thread.
        loop {
            match told.recv_timeout(Duration::from_secs(10)) {
                Ok(()) => continue,
                Err(error) => {
                    assert_eq!(error, mpsc::RecvTimeoutError::Disconnected);
                    break;
                }
            }
        }
    }
}
