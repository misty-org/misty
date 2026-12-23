//! Copies of a checkout's files and staging area, and putting back only what one action changed.
//!
//! A copy is made of ordinary Git objects through a staging area of its own, so taking one never
//! touches the person's files, their staging area or their stash list. It includes untracked files
//! and works while a merge has conflicts.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::git::{nul_list, Failure, Output, Repo, LONG};

const NOT_COPIED: &str =
    "Misty couldn't save a copy of your uncommitted changes, so it changed nothing.";

/// How a checkout looked at one moment.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub head: String,
    /// A tree holding every file that isn't ignored. Missing when they all match `head`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<String>,
    /// A tree holding the staging area. Missing when it matches `head`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<String>,
}

impl Snapshot {
    pub fn files(&self) -> &str {
        self.files.as_deref().unwrap_or(&self.head)
    }

    pub fn index(&self) -> &str {
        self.index.as_deref().unwrap_or(&self.head)
    }

    pub fn oids(&self) -> impl Iterator<Item = &str> {
        [
            Some(self.head.as_str()),
            self.files.as_deref(),
            self.index.as_deref(),
        ]
        .into_iter()
        .flatten()
        .filter(|oid| !oid.is_empty())
    }
}

type Entry = (String, String);

/// One path that differs between two trees, as `(mode, object)` on each side.
#[derive(Debug, Clone)]
struct Change {
    path: String,
    old: Entry,
    new: Entry,
}

const NONE: &str = "000000";
const SUBMODULE: &str = "160000";

fn diff(repo: &Repo, from: &str, to: &str) -> Result<Vec<Change>, String> {
    if from == to {
        return Ok(Vec::new());
    }
    let raw = repo
        .run()
        .timeout(LONG)
        .args([
            "diff-tree",
            "-r",
            "-z",
            "--raw",
            "--no-renames",
            "--no-abbrev",
        ])
        .args([format!("{from}^{{tree}}"), format!("{to}^{{tree}}")])
        .run()
        .map_err(|e| e.plain(None))?
        .raw();
    let mut parts = raw.split('\0');
    let mut changes = Vec::new();
    while let (Some(meta), Some(path)) = (parts.next(), parts.next()) {
        let fields: Vec<&str> = meta.trim_start_matches(':').split(' ').collect();
        if let [old_mode, new_mode, old, new, _] = fields[..] {
            changes.push(Change {
                path: path.to_owned(),
                old: (old_mode.into(), old.into()),
                new: (new_mode.into(), new.into()),
            });
        }
    }
    Ok(changes)
}

/// Deletes the copy's own staging area when the copy is done.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let _ = std::fs::remove_file(self.0.with_extension("lock"));
    }
}

/// Copies the checkout as it is now.
pub fn take(repo: &Repo) -> Result<Snapshot, String> {
    let head = repo
        .head()
        .ok_or("Create the first commit before using history actions.")?;
    let clean = repo
        .run()
        .timeout(LONG)
        .args(["status", "--porcelain", "--untracked-files=normal", "-z"])
        .run()
        .map_err(|e| e.plain(None))?
        .stdout
        .is_empty();
    if clean {
        return Ok(Snapshot {
            head,
            ..Default::default()
        });
    }
    let folder = recovery_dir(repo)?;
    let scratch = Scratch(folder.join(format!("index-{}", uuid::Uuid::new_v4().simple())));
    // Starting from the real staging area lets Git skip files that haven't changed.
    let real = repo.git_dir.join("index");
    if real.exists() {
        std::fs::copy(&real, &scratch.0).map_err(|_| NOT_COPIED)?;
        // Git compares this time with each file's to notice edits made in the same instant.
        let copied = real
            .metadata()
            .and_then(|meta| meta.modified())
            .and_then(|time| {
                std::fs::OpenOptions::new()
                    .write(true)
                    .open(&scratch.0)?
                    .set_modified(time)
            });
        copied.map_err(|_| NOT_COPIED)?;
    }
    let run = |args: &[&str], input: Option<Vec<u8>>| -> Result<Output, Failure> {
        let run = repo
            .run()
            .timeout(LONG)
            .env("GIT_INDEX_FILE", &scratch.0)
            .args(args);
        match input {
            Some(bytes) => run.input(bytes),
            None => run,
        }
        .run()
    };
    let committed = repo.oid(&format!("{head}^{{tree}}"));
    let differs = |tree: String| (committed.as_ref() != Some(&tree)).then_some(tree);
    // The staging area can't be copied on its own while it has conflicts.
    let index = run(&["write-tree"], None)
        .ok()
        .and_then(|tree| differs(tree.text()));
    run(&["add", "-u"], None).map_err(|_| NOT_COPIED)?;
    let untracked = run(&["ls-files", "--others", "--exclude-standard", "-z"], None)
        .map_err(|_| NOT_COPIED)?
        .raw();
    // A path ending in a slash is another repository inside this one. Git never touches those.
    let untracked: String = nul_list(&untracked)
        .into_iter()
        .filter(|path| !path.ends_with('/'))
        .flat_map(|path| [path, "\0".into()])
        .collect();
    if !untracked.is_empty() {
        run(
            &["update-index", "--add", "--remove", "-z", "--stdin"],
            Some(untracked.into_bytes()),
        )
        .map_err(|_| NOT_COPIED)?;
    }
    let tree = run(&["write-tree"], None).map_err(|_| NOT_COPIED)?.text();
    Ok(Snapshot {
        files: differs(tree),
        index,
        head,
    })
}

pub(crate) fn recovery_dir(repo: &Repo) -> Result<PathBuf, String> {
    let dir = repo.git_dir.join("misty-recovery");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Couldn't prepare the recovery folder: {e}"))?;
    Ok(dir)
}

/// What putting an action back will do, worked out before anything changes.
#[derive(Debug)]
pub struct Restore {
    write: Vec<String>,
    delete: Vec<String>,
    source: String,
    index: Vec<Change>,
    replace_index: Option<String>,
    /// Files changed again since the action. Nothing is restored while there are any.
    pub changed_since: Vec<String>,
}

impl Restore {
    /// Files this would put back, and files the action added that it would delete.
    pub fn written_and_deleted(&self) -> (&[String], &[String]) {
        (&self.write, &self.delete)
    }

    /// Every file this would write or delete.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.write.iter().chain(&self.delete).map(String::as_str)
    }
}

/// Plans to take back what changed between `from` and `to`, given how things look `now`.
pub fn plan(
    repo: &Repo,
    now: &Snapshot,
    from: &Snapshot,
    to: &Snapshot,
) -> Result<Restore, String> {
    let current: HashMap<String, Entry> = diff(repo, from.files(), now.files())?
        .into_iter()
        .map(|change| (change.path, change.new))
        .collect();
    let mut restore = Restore {
        write: Vec::new(),
        delete: Vec::new(),
        source: to.files().to_owned(),
        index: Vec::new(),
        replace_index: None,
        changed_since: Vec::new(),
    };
    for change in diff(repo, from.files(), to.files())? {
        let here = current.get(&change.path).unwrap_or(&change.old);
        if *here == change.new || change.new.0 == SUBMODULE || change.old.0 == SUBMODULE {
            continue;
        }
        // An ignored file in the way isn't in any copy, so it counts as the person's own.
        let hidden = here.0 == NONE && repo.top.join(&change.path).symlink_metadata().is_ok();
        if *here != change.old || hidden {
            restore.changed_since.push(change.path);
        } else if change.new.0 == NONE {
            restore.delete.push(change.path);
        } else {
            restore.write.push(change.path);
        }
    }
    if repo.conflicts().is_empty() {
        let staged: HashSet<String> = diff(repo, from.index(), now.index())?
            .into_iter()
            .map(|change| change.path)
            .collect();
        // Leave alone whatever the person staged since.
        restore.index = diff(repo, from.index(), to.index())?
            .into_iter()
            .filter(|change| !staged.contains(&change.path))
            .collect();
    } else {
        restore.replace_index = Some(to.index().to_owned());
    }
    Ok(restore)
}

/// Ignored files a hard reset to `target` would overwrite. No copy has them.
pub fn hidden_in_the_way(repo: &Repo, now: &Snapshot, target: &str) -> Result<Vec<String>, String> {
    Ok(diff(repo, now.files(), target)?
        .into_iter()
        .filter(|change| {
            change.old.0 == NONE && repo.top.join(&change.path).symlink_metadata().is_ok()
        })
        .map(|change| change.path)
        .collect())
}

/// "a.txt, b.txt and 3 more"
pub(crate) fn name_files<'a>(paths: impl IntoIterator<Item = &'a str>) -> String {
    let paths: Vec<&str> = paths.into_iter().collect();
    match paths.len() {
        0..=3 => paths.join(", "),
        count => format!("{} and {} more", paths[..3].join(", "), count - 3),
    }
}

fn remove_file(top: &Path, path: &str) -> std::io::Result<()> {
    let full = top.join(path);
    match std::fs::remove_file(&full) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(err),
        _ => {}
    }
    // Git keeps no empty folders, so clear the ones this leaves behind.
    let mut parent = full.parent();
    while let Some(dir) = parent.filter(|dir| *dir != top && dir.starts_with(top)) {
        if std::fs::remove_dir(dir).is_err() {
            break;
        }
        parent = dir.parent();
    }
    Ok(())
}

/// Carries out a plan. The caller holds the checkout's lock and has saved a recovery point.
pub fn apply(repo: &Repo, restore: &Restore) -> Result<(), String> {
    if !restore.changed_since.is_empty() {
        return Err(format!(
            "You changed {} since then. Commit or stash that first.",
            name_files(restore.changed_since.iter().map(String::as_str))
        ));
    }
    for path in &restore.delete {
        remove_file(&repo.top, path).map_err(|e| format!("Couldn't remove {path}: {e}"))?;
    }
    if !restore.write.is_empty() {
        repo.run()
            .timeout(LONG)
            .args(["--literal-pathspecs", "restore", "--worktree"])
            .arg(format!("--source={}", restore.source))
            .args(["--pathspec-from-file=-", "--pathspec-file-nul"])
            .input(restore.write.join("\0").into_bytes())
            .run()
            .map_err(|e| e.plain(None))?;
    }
    if let Some(tree) = &restore.replace_index {
        repo.run()
            .args(["read-tree", tree])
            .run()
            .map_err(|e| e.plain(None))?;
    } else if !restore.index.is_empty() {
        let entries: String = restore
            .index
            .iter()
            .map(|change| match change.new.0.as_str() {
                NONE => format!("0 {}\t{}\0", "0".repeat(change.new.1.len()), change.path),
                mode => format!("{mode} {}\t{}\0", change.new.1, change.path),
            })
            .collect();
        repo.run()
            .args(["update-index", "-z", "--index-info"])
            .input(entries.into_bytes())
            .run()
            .map_err(|e| e.plain(None))?;
    }
    let _ = repo
        .run()
        .timeout(LONG)
        .args(["update-index", "-q", "--refresh"])
        .run();
    Ok(())
}
