use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use git2::{IndexAddOption, Oid, Repository};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
const SNAPSHOT_TIME: Duration = Duration::from_secs(20);
pub(super) const KEPT_DAYS: i64 = 30;
const ALWAYS_IGNORED: &str = "node_modules/\n.DS_Store\n";

fn hex_key(text: &str, length: usize) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
        .chars()
        .take(length)
        .collect()
}

fn store_dir(root: &Path, folder: &Path) -> PathBuf {
    let canonical = file_access::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    root.join("stores")
        .join(hex_key(&canonical.to_string_lossy(), 32))
}

fn git_text(error: git2::Error) -> String {
    error.message().to_string()
}

fn open(root: &Path, folder: &Path) -> Result<Repository, String> {
    let dir = store_dir(root, folder);
    let repository = match Repository::open_bare(&dir) {
        Ok(repository) => repository,
        Err(_) => {
            file_access::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
            let repository = Repository::init_bare(&dir).map_err(git_text)?;
            let mut config = repository.config().map_err(git_text)?;
            config.set_bool("core.autocrlf", false).map_err(git_text)?;
            config.set_str("core.safecrlf", "false").map_err(git_text)?;
            let info = dir.join("info");
            file_access::fs::create_dir_all(&info).map_err(|error| error.to_string())?;
            file_access::fs::write(info.join("exclude"), ALWAYS_IGNORED)
                .map_err(|error| error.to_string())?;
            repository
        }
    };
    repository.set_workdir(folder, false).map_err(git_text)?;
    Ok(repository)
}

fn too_big(folder: &Path, path: &Path) -> bool {
    file_access::fs::symlink_metadata(folder.join(path))
        .map(|meta| meta.is_file() && meta.len() > MAX_FILE_BYTES)
        .unwrap_or(false)
}

pub(super) fn snapshot(root: &Path, folder: &Path) -> Result<Oid, String> {
    file_access::check(folder, file_access::Access::Read).map_err(|error| error.to_string())?;
    let repository = open(root, folder)?;
    let mut index = repository.index().map_err(git_text)?;
    let started = Instant::now();
    let mut skipped: Vec<PathBuf> = Vec::new();
    {
        let mut check = |path: &Path, _spec: &[u8]| -> i32 {
            if started.elapsed() > SNAPSHOT_TIME {
                return -1;
            }
            if path.to_string_lossy().ends_with('/') {
                return 1;
            }
            if too_big(folder, path) {
                skipped.push(path.to_path_buf());
                return 1;
            }
            0
        };
        let failed = |error: git2::Error| {
            if started.elapsed() > SNAPSHOT_TIME {
                "The folder took too long to save.".to_string()
            } else {
                git_text(error)
            }
        };
        index
            .add_all(["*"], IndexAddOption::DEFAULT, Some(&mut check))
            .map_err(failed)?;
        index.update_all(["*"], Some(&mut check)).map_err(failed)?;
    }
    for path in skipped {
        let _ = index.remove_path(&path);
    }
    let links: Vec<PathBuf> = index
        .iter()
        .filter(|entry| entry.mode == 0o160000)
        .map(|entry| PathBuf::from(String::from_utf8_lossy(&entry.path).into_owned()))
        .collect();
    for path in links {
        let _ = index.remove_path(&path);
    }
    index.write().map_err(git_text)?;
    index.write_tree().map_err(git_text)
}

pub(super) fn repository(root: &Path, folder: &Path) -> Result<Repository, String> {
    open(root, folder)
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub(super) struct Record {
    pub(super) run_id: String,
    pub(super) account: String,
    pub(super) conversation: String,
    pub(super) folder: String,
    pub(super) before: Option<String>,
    pub(super) after: Option<String>,
    pub(super) started_at: i64,
}

fn record_path(root: &Path, run_id: &str) -> PathBuf {
    root.join("runs")
        .join(format!("{}.json", hex_key(run_id, 40)))
}

pub(super) fn read_record(root: &Path, run_id: &str) -> Option<Record> {
    let text = file_access::fs::read_to_string(record_path(root, run_id)).ok()?;
    serde_json::from_str(&text).ok()
}

pub(super) fn write_record(root: &Path, record: &Record) -> Result<(), String> {
    let path = record_path(root, &record.run_id);
    let text = serde_json::to_string(record).map_err(|error| error.to_string())?;
    file_access::fs::create_dir_all(root.join("runs")).map_err(|error| error.to_string())?;
    let partial = path.with_extension("json.partial");
    file_access::fs::write(&partial, text).map_err(|error| error.to_string())?;
    file_access::fs::rename(&partial, &path).map_err(|error| error.to_string())
}

pub(super) fn prune(root: &Path, oldest: i64) {
    let mut kept = BTreeSet::new();
    if let Ok(entries) = file_access::fs::read_dir(root.join("runs")) {
        for entry in entries.flatten() {
            let record = file_access::fs::read_to_string(entry.path())
                .ok()
                .and_then(|text| serde_json::from_str::<Record>(&text).ok());
            match record {
                Some(record) if record.started_at >= oldest => {
                    kept.insert(store_dir(root, Path::new(&record.folder)));
                }
                _ => {
                    let _ = file_access::fs::remove_file(entry.path());
                }
            }
        }
    }
    if let Ok(entries) = file_access::fs::read_dir(root.join("stores")) {
        for entry in entries.flatten() {
            if !kept.contains(&entry.path()) {
                let _ = file_access::fs::remove_dir_all(entry.path());
            }
        }
    }
}

#[cfg(test)]
#[path = "turn_snapshots_tests.rs"]
mod tests;
