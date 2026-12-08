use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use file_access::fs;
use serde::{Deserialize, Serialize};

use super::seal::{hash_of, is_hash};

pub(super) const SYNC_DIR: &str = ".misty-sync";
const STATE_FILE: &str = "state.json";
const STAGE_DIR: &str = "stage";
const FETCH_DIR: &str = "fetch";
const OUTPUTS: &str = "outputs";
pub(super) const MOST_FILE: u64 = 256 * 1024 * 1024;
const MIN_CHUNK: usize = 256 * 1024;
const AVERAGE_CHUNK: usize = 1024 * 1024;
pub(super) const MOST_CHUNK: usize = 2 * 1024 * 1024 - 4096;
const MOST_PATH: usize = 4096;
const MOST_FILES: usize = 200_000;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct LocalChunk {
    pub sealed: String,
    pub plain: String,
    pub len: u64,
    pub epoch: u64,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct LocalFile {
    pub size: u64,
    pub modified: u64,
    pub mode: u32,
    pub chunks: Vec<LocalChunk>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct SealedAs {
    pub hash: String,
    pub epoch: u64,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct State {
    #[serde(default)]
    pub version: Option<u64>,
    #[serde(default)]
    pub files: BTreeMap<String, LocalFile>,
    #[serde(default)]
    pub sealed_of: HashMap<String, SealedAs>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Stayed {
    pub path: String,
    pub reason: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct ManifestFile {
    pub path: String,
    pub size: u64,
    pub mode: u32,
    pub mtime: i64,
    pub chunks: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Manifest {
    pub files: Vec<ManifestFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stayed: Vec<Stayed>,
}

pub(super) struct Found {
    pub path: String,
    pub full: PathBuf,
    pub size: u64,
    pub modified: u64,
    pub mode: u32,
}

pub(super) struct Source {
    pub full: PathBuf,
    pub offset: u64,
    pub len: u64,
    pub plain: String,
    pub epoch: u64,
}

pub(super) struct Fetched {
    pub file: PathBuf,
    pub plain: String,
    pub epoch: u64,
}

pub(super) struct Plan {
    keep: BTreeMap<String, LocalFile>,
    build: Vec<ManifestFile>,
    pub local: HashMap<String, Source>,
    pub fetch: BTreeSet<String>,
}

fn io_failed(error: std::io::Error) -> String {
    format!("Misty couldn't work in the thread's folder: {error}")
}

pub(super) fn under(folder: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(folder.to_path_buf(), |path, part| path.join(part))
}

fn sync_dir(folder: &Path) -> Result<PathBuf, String> {
    let dir = folder.join(SYNC_DIR);
    fs::create_dir_all(&dir).map_err(io_failed)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    Ok(dir)
}

pub(super) fn fetch_dir(folder: &Path) -> Result<PathBuf, String> {
    let dir = sync_dir(folder)?.join(FETCH_DIR);
    fs::create_dir_all(&dir).map_err(io_failed)?;
    Ok(dir)
}

pub(super) fn clear_scratch(folder: &Path) {
    let dir = folder.join(SYNC_DIR);
    for name in [STAGE_DIR, FETCH_DIR] {
        let _ = fs::remove_dir_all(dir.join(name));
    }
}

pub(super) fn load_state(folder: &Path) -> State {
    fs::read(folder.join(SYNC_DIR).join(STATE_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub(super) fn save_state(folder: &Path, state: &State) -> Result<(), String> {
    let dir = sync_dir(folder)?;
    let bytes = serde_json::to_vec(state).map_err(|error| error.to_string())?;
    let partial = dir.join(format!("{STATE_FILE}.{}", uuid::Uuid::new_v4().simple()));
    fs::write(&partial, bytes).map_err(io_failed)?;
    fs::rename(&partial, dir.join(STATE_FILE)).map_err(|error| {
        let _ = fs::remove_file(&partial);
        io_failed(error)
    })
}

fn nanos(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|since| since.as_nanos() as u64)
        .unwrap_or(0)
}

pub(super) fn millis(nanos: u64) -> i64 {
    (nanos / 1_000_000) as i64
}

fn mode_of(meta: &fs::Metadata) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o777
    }
    #[cfg(not(unix))]
    {
        if meta.permissions().readonly() {
            0o444
        } else {
            0o644
        }
    }
}

pub(super) fn walk(folder: &Path) -> Result<(Vec<Found>, Vec<Stayed>), String> {
    let mut found = Vec::new();
    let mut stayed = Vec::new();
    walk_into(folder, "", &mut found, &mut stayed)?;
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((found, stayed))
}

fn walk_into(dir: &Path, prefix: &str, found: &mut Vec<Found>, stayed: &mut Vec<Stayed>) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(io_failed)? {
        let entry = entry.map_err(io_failed)?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            stayed.push(Stayed {
                path: format!("{prefix}{}", entry.file_name().to_string_lossy()),
                reason: "a name Misty can't carry".into(),
            });
            continue;
        };
        if prefix.is_empty() && name == SYNC_DIR {
            continue;
        }
        let rel = format!("{prefix}{name}");
        let full = entry.path();
        let meta = fs::symlink_metadata(&full).map_err(io_failed)?;
        let kind = meta.file_type();
        if kind.is_symlink() {
            stayed.push(Stayed { path: rel, reason: "a link".into() });
            continue;
        }
        if rel.len() > MOST_PATH || clean(&rel).is_none() {
            stayed.push(Stayed { path: rel, reason: "a name Misty can't carry".into() });
            continue;
        }
        if kind.is_dir() {
            if let Some(reason) = crate::artifacts::guard::refused(&format!("{rel}/file")) {
                stayed.push(Stayed { path: format!("{rel}/"), reason: reason.into() });
                continue;
            }
            walk_into(&full, &format!("{rel}/"), found, stayed)?;
            continue;
        }
        if !kind.is_file() {
            continue;
        }
        if let Some(reason) = crate::artifacts::guard::refused(&rel) {
            stayed.push(Stayed { path: rel, reason: reason.into() });
            continue;
        }
        if meta.len() > MOST_FILE {
            stayed.push(Stayed { path: rel, reason: "larger than 256 MB".into() });
            continue;
        }
        if found.len() >= MOST_FILES {
            return Err("The thread's folder holds too many files to carry.".into());
        }
        found.push(Found {
            path: rel,
            full,
            size: meta.len(),
            modified: nanos(&meta),
            mode: mode_of(&meta),
        });
    }
    Ok(())
}

pub(super) fn each_chunk<E: From<String>>(full: &Path, mut each: impl FnMut(u64, Vec<u8>) -> Result<(), E>) -> Result<(), E> {
    let file = fs::File::open(full).map_err(io_failed)?;
    for chunk in fastcdc::v2020::StreamCDC::new(file, MIN_CHUNK, AVERAGE_CHUNK, MOST_CHUNK) {
        let chunk = chunk.map_err(|error| format!("Misty couldn't read a file in the thread's folder: {error}"))?;
        each(chunk.offset, chunk.data)?;
    }
    Ok(())
}

pub(super) fn read_range(full: &Path, offset: u64, len: u64) -> Result<Vec<u8>, String> {
    let mut file = fs::File::open(full).map_err(io_failed)?;
    file.seek(SeekFrom::Start(offset)).map_err(io_failed)?;
    let mut bytes = vec![0u8; len as usize];
    file.read_exact(&mut bytes).map_err(io_failed)?;
    Ok(bytes)
}

pub(super) fn clean(rel: &str) -> Option<&str> {
    if rel.is_empty() || rel.len() > MOST_PATH {
        return None;
    }
    let mut parts = rel.split('/');
    if parts.clone().next() == Some(SYNC_DIR) {
        return None;
    }
    let fine = parts.all(|part| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && !part.chars().any(|c| c.is_control() || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*'))
    });
    fine.then_some(rel)
}

fn intact(folder: &Path, path: &str, record: &LocalFile) -> bool {
    fs::symlink_metadata(under(folder, path))
        .ok()
        .is_some_and(|meta| meta.file_type().is_file() && meta.len() == record.size && nanos(&meta) == record.modified)
}

pub(super) fn checked_manifest(manifest: &Manifest) -> Result<(), String> {
    let damaged = || "The thread's folder on the server is damaged.".to_string();
    if manifest.files.len() > MOST_FILES {
        return Err(damaged());
    }
    let mut paths = HashSet::new();
    for file in &manifest.files {
        if clean(&file.path).is_none() || !paths.insert(file.path.as_str()) || !file.chunks.iter().all(|hash| is_hash(hash)) {
            return Err(damaged());
        }
    }
    for file in &manifest.files {
        let mut at = file.path.as_str();
        while let Some((parent, _)) = at.rsplit_once('/') {
            if paths.contains(parent) {
                return Err(damaged());
            }
            at = parent;
        }
    }
    Ok(())
}

pub(super) fn plan(folder: &Path, state: &State, manifest: &Manifest) -> Result<Plan, String> {
    checked_manifest(manifest)?;
    let mut local = HashMap::new();
    let mut intact_files = HashSet::new();
    for (path, record) in &state.files {
        if !intact(folder, path, record) {
            continue;
        }
        intact_files.insert(path.as_str());
        let full = under(folder, path);
        let mut offset = 0u64;
        for chunk in &record.chunks {
            local.entry(chunk.sealed.clone()).or_insert_with(|| Source {
                full: full.clone(),
                offset,
                len: chunk.len,
                plain: chunk.plain.clone(),
                epoch: chunk.epoch,
            });
            offset += chunk.len;
        }
    }
    let mut keep = BTreeMap::new();
    let mut build = Vec::new();
    let mut fetch = BTreeSet::new();
    for file in &manifest.files {
        let record = state.files.get(&file.path);
        let same = record.is_some_and(|record| {
            intact_files.contains(file.path.as_str())
                && record.chunks.len() == file.chunks.len()
                && record.chunks.iter().zip(&file.chunks).all(|(have, want)| &have.sealed == want)
        });
        if let (true, Some(record)) = (same, record) {
            keep.insert(file.path.clone(), record.clone());
            continue;
        }
        for hash in &file.chunks {
            if !local.contains_key(hash) {
                fetch.insert(hash.clone());
            }
        }
        build.push(file.clone());
    }
    Ok(Plan { keep, build, local, fetch })
}

fn make_parents(folder: &Path, rel: &str) -> Result<(), String> {
    let mut parts: Vec<&str> = rel.split('/').collect();
    parts.pop();
    let mut at = folder.to_path_buf();
    for part in parts {
        at = at.join(part);
        match fs::symlink_metadata(&at) {
            Ok(meta) if meta.file_type().is_dir() => continue,
            Ok(_) => {
                fs::remove_file(&at).map_err(io_failed)?;
                fs::create_dir(&at).map_err(io_failed)?;
            }
            Err(_) => fs::create_dir(&at).map_err(io_failed)?,
        }
    }
    Ok(())
}

fn prune(dir: &Path, root: bool) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    let mut empty = true;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let full = entry.path();
        let is_dir = fs::symlink_metadata(&full).is_ok_and(|meta| meta.file_type().is_dir());
        let held = root && (name == SYNC_DIR || name == OUTPUTS);
        if is_dir && !held && prune(&full, false) && fs::remove_dir(&full).is_ok() {
            continue;
        }
        empty = false;
    }
    empty
}

fn stage_one(stage: &Path, file: &ManifestFile, plan: &Plan, fetched: &HashMap<String, Fetched>) -> Result<Vec<LocalChunk>, String> {
    let changed = || "A file in the thread's folder changed while Misty was taking in the newer one. Try again.".to_string();
    let mut out = fs::File::create(stage).map_err(io_failed)?;
    let mut chunks = Vec::with_capacity(file.chunks.len());
    let mut total = 0u64;
    for hash in &file.chunks {
        let (bytes, plain, epoch) = if let Some(got) = fetched.get(hash) {
            let bytes = fs::read(&got.file).map_err(io_failed)?;
            (bytes, got.plain.clone(), got.epoch)
        } else if let Some(source) = plan.local.get(hash) {
            let bytes = read_range(&source.full, source.offset, source.len)?;
            if hash_of(&bytes) != source.plain {
                return Err(changed());
            }
            (bytes, source.plain.clone(), source.epoch)
        } else {
            return Err(changed());
        };
        out.write_all(&bytes).map_err(io_failed)?;
        total += bytes.len() as u64;
        chunks.push(LocalChunk {
            sealed: hash.clone(),
            plain,
            len: bytes.len() as u64,
            epoch,
        });
    }
    if total != file.size {
        return Err("The thread's folder on the server is damaged.".into());
    }
    out.flush().map_err(io_failed)?;
    let modified = UNIX_EPOCH + Duration::from_millis(file.mtime.max(0) as u64);
    let _ = out.set_modified(modified);
    drop(out);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = (file.mode & 0o777) | 0o600;
        let _ = fs::set_permissions(stage, std::fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    {
        if let Ok(meta) = fs::metadata(stage) {
            let mut permissions = meta.permissions();
            permissions.set_readonly(file.mode & 0o200 == 0);
            let _ = fs::set_permissions(stage, permissions);
        }
    }
    Ok(chunks)
}

pub(super) struct Applied {
    pub files: usize,
    pub written: usize,
}

pub(super) fn apply(
    folder: &Path,
    state: &mut State,
    manifest: &Manifest,
    plan: Plan,
    fetched: &HashMap<String, Fetched>,
    version: u64,
) -> Result<Applied, String> {
    let stage_root = sync_dir(folder)?.join(STAGE_DIR);
    let _ = fs::remove_dir_all(&stage_root);
    fs::create_dir_all(&stage_root).map_err(io_failed)?;
    let mut staged = Vec::with_capacity(plan.build.len());
    for (index, file) in plan.build.iter().enumerate() {
        let stage = stage_root.join(index.to_string());
        let chunks = stage_one(&stage, file, &plan, fetched)?;
        staged.push((stage, file, chunks));
    }
    let listed: HashSet<&str> = manifest.files.iter().map(|file| file.path.as_str()).collect();
    let (found, _) = walk(folder)?;
    for file in found {
        if !listed.contains(file.path.as_str()) {
            fs::remove_file(&file.full).map_err(io_failed)?;
        }
    }
    let mut files = plan.keep;
    let written = staged.len();
    for (stage, file, chunks) in staged {
        make_parents(folder, &file.path)?;
        let target = under(folder, &file.path);
        match fs::symlink_metadata(&target) {
            Ok(meta) if meta.file_type().is_dir() => fs::remove_dir_all(&target).map_err(io_failed)?,
            Ok(meta) if meta.file_type().is_symlink() => fs::remove_file(&target).map_err(io_failed)?,
            _ => {}
        }
        fs::rename(&stage, &target).map_err(io_failed)?;
        let meta = fs::symlink_metadata(&target).map_err(io_failed)?;
        files.insert(
            file.path.clone(),
            LocalFile {
                size: meta.len(),
                modified: nanos(&meta),
                mode: file.mode,
                chunks,
            },
        );
    }
    prune(folder, true);
    let _ = fs::create_dir_all(folder.join(OUTPUTS));
    for record in files.values() {
        for chunk in &record.chunks {
            state.sealed_of.insert(
                chunk.plain.clone(),
                SealedAs {
                    hash: chunk.sealed.clone(),
                    epoch: chunk.epoch,
                },
            );
        }
    }
    state.files = files;
    state.version = Some(version);
    save_state(folder, state)?;
    clear_scratch(folder);
    Ok(Applied {
        files: manifest.files.len(),
        written,
    })
}
