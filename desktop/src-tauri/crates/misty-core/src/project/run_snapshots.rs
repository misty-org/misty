//! What a folder held before and after each run of an agent, in a private store on this computer.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use git2::{IndexAddOption, Oid, Repository};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub(crate) use crate::clock::now_ms;
use crate::project::disk;

/// The folder inside a Misty app's own files that holds its snapshots.
pub const STORE: &str = "turn-snapshots";
const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
const SNAPSHOT_TIME: Duration = Duration::from_secs(20);
const KEPT_DAYS: i64 = 30;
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
    let canonical = disk::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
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
            disk::create_dir_all(&dir).map_err(|error| error.to_string())?;
            let repository = Repository::init_bare(&dir).map_err(git_text)?;
            let mut config = repository.config().map_err(git_text)?;
            config.set_bool("core.autocrlf", false).map_err(git_text)?;
            config.set_str("core.safecrlf", "false").map_err(git_text)?;
            let info = dir.join("info");
            disk::create_dir_all(&info).map_err(|error| error.to_string())?;
            disk::write(info.join("exclude"), ALWAYS_IGNORED).map_err(|error| error.to_string())?;
            repository
        }
    };
    repository.set_workdir(folder, false).map_err(git_text)?;
    Ok(repository)
}

fn too_big(folder: &Path, path: &Path) -> bool {
    disk::symlink_metadata(folder.join(path))
        .map(|meta| meta.is_file() && meta.len() > MAX_FILE_BYTES)
        .unwrap_or(false)
}

fn snapshot(root: &Path, folder: &Path) -> Result<Oid, String> {
    disk::check_read(folder).map_err(|error| error.to_string())?;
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

/// Every place where a Misty app on this computer keeps such snapshots. Each version has its own.
pub fn stores_in(misty_root: &Path) -> Vec<PathBuf> {
    ["rel", "dev"]
        .iter()
        .filter_map(|kind| disk::read_dir(misty_root.join(kind)).ok())
        .flat_map(|versions| versions.flatten())
        .map(|version| version.path().join(STORE))
        .collect()
}

pub fn repository(root: &Path, folder: &Path) -> Result<Repository, String> {
    open(root, folder)
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Record {
    pub run_id: String,
    pub account: String,
    pub conversation: String,
    pub folder: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub started_at: i64,
}

fn record_path(root: &Path, run_id: &str) -> PathBuf {
    root.join("runs")
        .join(format!("{}.json", hex_key(run_id, 40)))
}

pub fn read_record(root: &Path, run_id: &str) -> Option<Record> {
    let text = disk::read_to_string(record_path(root, run_id)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn write_record(root: &Path, record: &Record) -> Result<(), String> {
    let path = record_path(root, &record.run_id);
    let text = serde_json::to_string(record).map_err(|error| error.to_string())?;
    disk::create_dir_all(root.join("runs")).map_err(|error| error.to_string())?;
    let partial = path.with_extension("json.partial");
    disk::write(&partial, text).map_err(|error| error.to_string())?;
    disk::rename(&partial, &path).map_err(|error| error.to_string())
}

pub fn prune(root: &Path, oldest: i64) {
    let mut kept = BTreeSet::new();
    if let Ok(entries) = disk::read_dir(root.join("runs")) {
        for entry in entries.flatten() {
            let record = disk::read_to_string(entry.path())
                .ok()
                .and_then(|text| serde_json::from_str::<Record>(&text).ok());
            match record {
                Some(record) if record.started_at >= oldest => {
                    kept.insert(store_dir(root, Path::new(&record.folder)));
                }
                _ => {
                    let _ = disk::remove_file(entry.path());
                }
            }
        }
    }
    if let Ok(entries) = disk::read_dir(root.join("stores")) {
        for entry in entries.flatten() {
            if !kept.contains(&entry.path()) {
                let _ = disk::remove_dir_all(entry.path());
            }
        }
    }
}

/// Waits for the other program that works in this folder of Misty's own. A disk without file locks has none, and only the
/// lock inside this program.
pub fn lock_between_programs(dir: &Path) -> Option<std::fs::File> {
    disk::create_dir_all(dir).ok()?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("misty.lock"))
        .ok()?;
    file.lock().ok()?;
    Some(file)
}

fn folder_lock(folder: &Path) -> Arc<Mutex<()>> {
    static LOCKS: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> =
        LazyLock::new(Default::default);
    let key = disk::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    LOCKS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(key)
        .or_default()
        .clone()
}

/// Saves a folder as it is now. One at a time for each folder, also when the app and `misty-agents` both want to.
pub fn take(root: &Path, folder: &Path) -> Result<Oid, String> {
    let lock = folder_lock(folder);
    let _held = lock.lock().unwrap_or_else(PoisonError::into_inner);
    let _alone = lock_between_programs(&store_dir(root, folder));
    snapshot(root, folder)
}

/// Notes what a run's folder holds before the run touches it.
pub fn begin_record(
    root: &Path,
    run_id: String,
    account: String,
    conversation: String,
    folder: &Path,
) {
    static PRUNED: std::sync::Once = std::sync::Once::new();
    PRUNED.call_once(|| prune(root, now_ms() - KEPT_DAYS * 24 * 60 * 60 * 1000));
    if read_record(root, &run_id).is_some() {
        return;
    }
    let started_at = now_ms();
    let before = take(root, folder).ok().map(|id| id.to_string());
    let _ = write_record(
        root,
        &Record {
            run_id,
            account,
            conversation,
            folder: folder.to_string_lossy().into_owned(),
            before,
            after: None,
            started_at,
        },
    );
}

/// Notes what a run left behind, once.
pub fn finish_record(root: &Path, run_id: &str) {
    let Some(mut record) = read_record(root, run_id) else {
        return;
    };
    if record.before.is_none() || record.after.is_some() {
        return;
    }
    record.after = take(root, Path::new(&record.folder))
        .ok()
        .map(|id| id.to_string());
    let _ = write_record(root, &record);
}

#[cfg(test)]
#[path = "run_snapshots_tests.rs"]
mod tests;
