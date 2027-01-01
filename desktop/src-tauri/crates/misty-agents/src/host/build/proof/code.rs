//! Names what a folder holds, to find out whether the code changed since a check ran.

use std::path::{Path, PathBuf};
use std::time::Duration;

use misty_core::files::fs;
use misty_core::project::git::Repo;
use sha2::{Digest as _, Sha256};

const FINGERPRINT_TIME: Duration = Duration::from_secs(60);
const MOST_FILES: usize = 50_000;

/// What a folder holds.
#[derive(Clone, Debug, Default)]
pub(super) struct Code {
    pub commit: String,
    /// The same for the same files, whether they are committed or not. Empty when it couldn't be found out, and then no
    /// check counts as fitting.
    pub tree: String,
    pub changed_files: bool,
}

/// Names what a folder holds right now. The repository itself is left as it is: Git writes into a folder of its own.
pub(super) fn code_in(folder: &Path) -> Code {
    let Ok(repo) = Repo::read(folder) else {
        return Code {
            tree: plain_folder(folder).unwrap_or_default(),
            ..Code::default()
        };
    };
    let commit = repo.head().unwrap_or_default();
    let tree = tree_of(&repo).unwrap_or_default();
    let committed = repo.oid("HEAD^{tree}").unwrap_or_default();
    Code {
        changed_files: tree != committed,
        commit,
        tree,
    }
}

fn tree_of(repo: &Repo) -> Option<String> {
    // Misty opens only its own names in the temporary folder.
    let place = tempfile::Builder::new()
        .prefix("misty-proof-")
        .tempdir()
        .ok()?;
    let index = place.path().join("index");
    let objects = place.path().join("objects");
    fs::create_dir(&objects).ok()?;
    // The copy brings along what Git knows about unchanged files, so they aren't read again.
    let own = repo.git_dir.join("index");
    if fs::exists(&own) {
        fs::copy(&own, &index).ok()?;
    }
    let known = repo.ask([
        "rev-parse",
        "--path-format=absolute",
        "--git-path",
        "objects",
    ])?;
    let run = || {
        repo.run()
            .timeout(FINGERPRINT_TIME)
            .env("GIT_INDEX_FILE", &index)
            .env("GIT_OBJECT_DIRECTORY", &objects)
            .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", &known)
    };
    if !run().args(["add", "-A"]).ok() {
        return None;
    }
    run()
        .arg("write-tree")
        .run()
        .ok()
        .map(|out| out.text())
        .filter(|tree| !tree.is_empty())
}

/// For a folder without Git: the names, sizes and times of its files.
fn plain_folder(folder: &Path) -> Option<String> {
    const LEFT_OUT: &[&str] = &[
        "node_modules",
        "target",
        "dist",
        "build",
        "coverage",
        "__pycache__",
    ];
    let mut found: Vec<String> = Vec::new();
    let mut open: Vec<PathBuf> = vec![folder.to_owned()];
    while let Some(dir) = open.pop() {
        for entry in fs::read_dir(&dir).ok()? {
            let entry = entry.ok()?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || LEFT_OUT.contains(&name.as_str()) {
                continue;
            }
            let meta = fs::symlink_metadata(entry.path()).ok()?;
            if meta.is_dir() {
                open.push(entry.path());
                continue;
            }
            let time = meta
                .modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_nanos();
            found.push(format!(
                "{}\0{}\0{time}",
                entry.path().display(),
                meta.len()
            ));
            if found.len() > MOST_FILES {
                return None;
            }
        }
    }
    found.sort();
    let mut hash = Sha256::new();
    for line in found {
        hash.update((line.len() as u64).to_be_bytes());
        hash.update(line.as_bytes());
    }
    Some(hex::encode(hash.finalize()))
}
