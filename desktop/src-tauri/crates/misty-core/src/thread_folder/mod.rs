pub mod guard;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use crate::files::fs;
use serde::{Deserialize, Serialize};

pub const SYNC_DIR: &str = ".misty-sync";
const GIT_DIR: &str = ".git";
const STATE_FORMAT: u32 = 2;
const STATE_FILE: &str = "state.json";
const STAGE_DIR: &str = "stage";
const FETCH_DIR: &str = "fetch";
const OUTPUTS: &str = "outputs";
pub const MOST_FILE: u64 = 256 * 1024 * 1024;
const MIN_CHUNK: usize = 256 * 1024;
const AVERAGE_CHUNK: usize = 1024 * 1024;
pub const MOST_CHUNK: usize = 2 * 1024 * 1024;
const MOST_PATH: usize = 4096;
const MOST_FILES: usize = 200_000;

#[derive(Clone, Serialize, Deserialize)]
pub struct LocalChunk {
    pub hash: String,
    pub len: u64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct LocalFile {
    pub size: u64,
    pub modified: u64,
    pub mode: u32,
    pub chunks: Vec<LocalChunk>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingPush {
    pub turn_nonce: String,
    pub base_version: u64,
}

#[derive(Default, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub format: u32,
    #[serde(default)]
    pub version: Option<u64>,
    #[serde(default)]
    pub files: BTreeMap<String, LocalFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_push: Option<PendingPush>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Stayed {
    pub path: String,
    pub reason: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ManifestFile {
    pub path: String,
    pub size: u64,
    pub mode: u32,
    pub mtime: i64,
    pub chunks: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Manifest {
    pub files: Vec<ManifestFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stayed: Vec<Stayed>,
}

pub struct Found {
    pub path: String,
    pub full: PathBuf,
    pub size: u64,
    pub modified: u64,
    pub mode: u32,
}

pub struct Source {
    pub full: PathBuf,
    pub offset: u64,
    pub len: u64,
}

pub struct Fetched {
    pub file: PathBuf,
}

pub struct Plan {
    keep: BTreeMap<String, LocalFile>,
    build: Vec<ManifestFile>,
    pub local: HashMap<String, Source>,
    pub fetch: BTreeSet<String>,
}

pub fn is_git_name(name: &str) -> bool {
    name.trim_end_matches(['.', ' '])
        .eq_ignore_ascii_case(GIT_DIR)
        || name.eq_ignore_ascii_case("git~1")
}

fn io_failed(error: std::io::Error) -> String {
    format!("Misty couldn't work in the thread's folder: {error}")
}

pub fn under(folder: &Path, rel: &str) -> PathBuf {
    rel.split('/')
        .fold(folder.to_path_buf(), |path, part| path.join(part))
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

pub fn fetch_dir(folder: &Path) -> Result<PathBuf, String> {
    let dir = sync_dir(folder)?.join(FETCH_DIR);
    fs::create_dir_all(&dir).map_err(io_failed)?;
    Ok(dir)
}

pub fn clear_scratch(folder: &Path) {
    let dir = folder.join(SYNC_DIR);
    for name in [STAGE_DIR, FETCH_DIR] {
        let _ = fs::remove_dir_all(dir.join(name));
    }
}

pub fn hash_of(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

pub fn is_hash(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn load_state(folder: &Path) -> State {
    fs::read(folder.join(SYNC_DIR).join(STATE_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<State>(&bytes).ok())
        .filter(|state| state.format == STATE_FORMAT)
        .unwrap_or_default()
}

pub fn save_state(folder: &Path, state: &State) -> Result<(), String> {
    let dir = sync_dir(folder)?;
    let state = State {
        format: STATE_FORMAT,
        version: state.version,
        files: state.files.clone(),
        pending_push: state.pending_push.clone(),
    };
    let bytes = serde_json::to_vec(&state).map_err(|error| error.to_string())?;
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

pub fn millis(nanos: u64) -> i64 {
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

pub fn walk(folder: &Path) -> Result<(Vec<Found>, Vec<Stayed>), String> {
    let mut found = Vec::new();
    let mut stayed = Vec::new();
    walk_into(folder, "", &mut found, &mut stayed)?;
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((found, stayed))
}

fn walk_into(
    dir: &Path,
    prefix: &str,
    found: &mut Vec<Found>,
    stayed: &mut Vec<Stayed>,
) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(io_failed)? {
        let entry = entry.map_err(io_failed)?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            stayed.push(Stayed {
                path: format!("{prefix}{}", entry.file_name().to_string_lossy()),
                reason: "a name Misty can't carry".into(),
            });
            continue;
        };
        if name == SYNC_DIR || is_git_name(&name) {
            continue;
        }
        let rel = format!("{prefix}{name}");
        let full = entry.path();
        let meta = fs::symlink_metadata(&full).map_err(io_failed)?;
        let kind = meta.file_type();
        if kind.is_symlink() {
            stayed.push(Stayed {
                path: rel,
                reason: "a link".into(),
            });
            continue;
        }
        if rel.len() > MOST_PATH || clean(&rel).is_none() {
            stayed.push(Stayed {
                path: rel,
                reason: "a name Misty can't carry".into(),
            });
            continue;
        }
        if kind.is_dir() {
            if let Some(reason) = guard::refused(&format!("{rel}/file")) {
                stayed.push(Stayed {
                    path: format!("{rel}/"),
                    reason: reason.into(),
                });
                continue;
            }
            walk_into(&full, &format!("{rel}/"), found, stayed)?;
            continue;
        }
        if !kind.is_file() {
            continue;
        }
        if let Some(reason) = guard::refused(&rel) {
            stayed.push(Stayed {
                path: rel,
                reason: reason.into(),
            });
            continue;
        }
        if meta.len() > MOST_FILE {
            stayed.push(Stayed {
                path: rel,
                reason: "larger than 256 MB".into(),
            });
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

pub fn each_chunk<E: From<String>>(
    full: &Path,
    mut each: impl FnMut(u64, Vec<u8>) -> Result<(), E>,
) -> Result<(), E> {
    let file = fs::File::open(full).map_err(io_failed)?;
    for chunk in fastcdc::v2020::StreamCDC::new(file, MIN_CHUNK, AVERAGE_CHUNK, MOST_CHUNK) {
        let chunk = chunk.map_err(|error| {
            format!("Misty couldn't read a file in the thread's folder: {error}")
        })?;
        each(chunk.offset, chunk.data)?;
    }
    Ok(())
}

pub fn read_range(full: &Path, offset: u64, len: u64) -> Result<Vec<u8>, String> {
    let mut file = fs::File::open(full).map_err(io_failed)?;
    file.seek(SeekFrom::Start(offset)).map_err(io_failed)?;
    let mut bytes = vec![0u8; len as usize];
    file.read_exact(&mut bytes).map_err(io_failed)?;
    Ok(bytes)
}

pub fn clean(rel: &str) -> Option<&str> {
    if rel.is_empty() || rel.len() > MOST_PATH {
        return None;
    }
    let fine = rel.split('/').all(|part| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part != SYNC_DIR
            && !is_git_name(part)
            && !part.chars().any(|c| {
                c.is_control() || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
            })
    });
    fine.then_some(rel)
}

fn intact(folder: &Path, path: &str, record: &LocalFile) -> bool {
    fs::symlink_metadata(under(folder, path))
        .ok()
        .is_some_and(|meta| {
            meta.file_type().is_file()
                && meta.len() == record.size
                && nanos(&meta) == record.modified
        })
}

pub fn checked_manifest(manifest: &Manifest) -> Result<(), String> {
    let damaged = || "The thread's folder on the server is damaged.".to_string();
    if manifest.files.len() > MOST_FILES {
        return Err(damaged());
    }
    let mut paths = HashSet::new();
    for file in &manifest.files {
        if clean(&file.path).is_none()
            || !paths.insert(file.path.as_str())
            || !file.chunks.iter().all(|hash| is_hash(hash))
        {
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

pub fn plan(folder: &Path, state: &State, manifest: &Manifest) -> Result<Plan, String> {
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
            local.entry(chunk.hash.clone()).or_insert_with(|| Source {
                full: full.clone(),
                offset,
                len: chunk.len,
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
                && record
                    .chunks
                    .iter()
                    .zip(&file.chunks)
                    .all(|(have, want)| &have.hash == want)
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
    Ok(Plan {
        keep,
        build,
        local,
        fetch,
    })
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
        let held =
            (root && name == OUTPUTS) || name == SYNC_DIR || name.to_str().is_some_and(is_git_name);
        if is_dir && !held && prune(&full, false) && fs::remove_dir(&full).is_ok() {
            continue;
        }
        empty = false;
    }
    empty
}

fn stage_one(
    stage: &Path,
    file: &ManifestFile,
    plan: &Plan,
    fetched: &HashMap<String, Fetched>,
) -> Result<Vec<LocalChunk>, String> {
    let changed = || {
        "A file in the thread's folder changed while Misty was taking in the newer one. Try again."
            .to_string()
    };
    let mut out = fs::File::create(stage).map_err(io_failed)?;
    let mut chunks = Vec::with_capacity(file.chunks.len());
    let mut total = 0u64;
    for hash in &file.chunks {
        let bytes = if let Some(got) = fetched.get(hash) {
            fs::read(&got.file).map_err(io_failed)?
        } else if let Some(source) = plan.local.get(hash) {
            read_range(&source.full, source.offset, source.len)?
        } else {
            return Err(changed());
        };
        if &hash_of(&bytes) != hash {
            return Err(changed());
        }
        out.write_all(&bytes).map_err(io_failed)?;
        total += bytes.len() as u64;
        chunks.push(LocalChunk {
            hash: hash.clone(),
            len: bytes.len() as u64,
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

pub struct Applied {
    pub files: usize,
    pub written: usize,
}

pub fn apply(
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
    let listed: HashSet<&str> = manifest
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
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
            Ok(meta) if meta.file_type().is_dir() => {
                fs::remove_dir_all(&target).map_err(io_failed)?
            }
            Ok(meta) if meta.file_type().is_symlink() => {
                fs::remove_file(&target).map_err(io_failed)?
            }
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
    state.files = files;
    state.version = Some(version);
    state.pending_push = None;
    save_state(folder, state)?;
    clear_scratch(folder);
    Ok(Applied {
        files: manifest.files.len(),
        written,
    })
}

pub fn matches_state(folder: &Path, state: &State) -> bool {
    let Ok((found, _)) = walk(folder) else {
        return false;
    };
    if found.len() != state.files.len() {
        return false;
    }
    found.iter().all(|file| {
        state
            .files
            .get(&file.path)
            .is_some_and(|record| record.size == file.size && record.modified == file.modified)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "misty-thread-folder-{name}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn matches_state_detects_clean_and_dirty_folders() {
        let dir = temp_folder("matches");
        let file = dir.join("report.md");
        std::fs::write(&file, b"hello world").unwrap();
        let (found, _) = walk(&dir).unwrap();
        let entry = found.iter().find(|item| item.path == "report.md").unwrap();
        let mut state = State {
            version: Some(3),
            ..State::default()
        };
        state.files.insert(
            entry.path.clone(),
            LocalFile {
                size: entry.size,
                modified: entry.modified,
                mode: entry.mode,
                chunks: Vec::new(),
            },
        );
        assert!(matches_state(&dir, &state));

        std::fs::write(&file, b"hello world updated").unwrap();
        assert!(!matches_state(&dir, &state));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn git_folders_never_travel_and_never_land() {
        let dir = temp_folder("git");
        std::fs::create_dir_all(dir.join(".git/objects")).unwrap();
        std::fs::write(dir.join(".git/HEAD"), b"ref: refs/heads/main").unwrap();
        std::fs::create_dir_all(dir.join("app")).unwrap();
        std::fs::write(dir.join("app/.git"), b"gitdir: ../.git/worktrees/app").unwrap();
        std::fs::write(dir.join("app/notes.md"), b"notes").unwrap();
        let (found, stayed) = walk(&dir).unwrap();
        let paths: Vec<&str> = found.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(paths, ["app/notes.md"]);
        assert!(stayed.is_empty());
        assert!(clean(".git/hooks/pre-commit").is_none());
        assert!(clean("app/.git").is_none());
        assert!(clean("app/.gitignore").is_some());
        prune(&dir, true);
        assert!(dir.join(".git/objects").is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn walk_skips_git_dirs_and_files() {
        let dir = temp_folder("walk-git");
        for name in [".git", ".GIT", "nested/.Git", "nested/deeper/.git"] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
            std::fs::write(dir.join(name).join("config"), b"[core]").unwrap();
        }
        std::fs::create_dir_all(dir.join("worktree")).unwrap();
        std::fs::write(dir.join("worktree/.git"), b"gitdir: /elsewhere").unwrap();
        std::fs::write(dir.join("worktree/.git."), b"alias").unwrap();
        std::fs::write(dir.join("worktree/.git "), b"alias").unwrap();
        std::fs::write(dir.join("worktree/GIT~1"), b"alias").unwrap();
        std::fs::create_dir_all(dir.join("nested/.misty-sync")).unwrap();
        std::fs::write(dir.join("nested/.misty-sync/state.json"), b"{}").unwrap();
        std::fs::write(dir.join("nested/kept.txt"), b"kept").unwrap();
        std::fs::write(dir.join("worktree/.gitignore"), b"target/").unwrap();
        let (found, stayed) = walk(&dir).unwrap();
        let paths: Vec<&str> = found.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(paths, ["nested/kept.txt", "worktree/.gitignore"]);
        assert!(stayed.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn manifest_naming(path: &str) -> Manifest {
        Manifest {
            files: vec![ManifestFile {
                path: path.into(),
                size: 0,
                mode: 0o644,
                mtime: 0,
                chunks: Vec::new(),
            }],
            stayed: Vec::new(),
        }
    }

    #[test]
    fn manifest_with_git_component_is_damaged() {
        for path in [
            ".git/config",
            ".GIT/hooks/post-checkout",
            "app/.git",
            "app/.Git/HEAD",
            ".git./config",
            ".git /config",
            "git~1/config",
            "GIT~1/config",
            "app/.misty-sync/state.json",
            ".misty-sync/state.json",
        ] {
            assert!(
                checked_manifest(&manifest_naming(path)).is_err(),
                "{path} passed"
            );
        }
        for path in [
            "app/.gitignore",
            ".github/workflows/ci.yml",
            "git/notes.md",
            ".gitattributes",
        ] {
            assert!(
                checked_manifest(&manifest_naming(path)).is_ok(),
                "{path} refused"
            );
        }
    }

    #[test]
    fn apply_leaves_git_alone() {
        let dir = temp_folder("apply-git");
        std::fs::create_dir_all(dir.join(".git/objects/ab")).unwrap();
        std::fs::write(dir.join(".git/HEAD"), b"ref: refs/heads/main").unwrap();
        std::fs::write(dir.join(".git/objects/ab/cdef"), b"object").unwrap();
        std::fs::create_dir_all(dir.join("app")).unwrap();
        std::fs::write(dir.join("app/.git"), b"gitdir: /elsewhere").unwrap();
        std::fs::write(dir.join("app/old.md"), b"old").unwrap();
        let mut state = State::default();
        let manifest = Manifest::default();
        let planned = plan(&dir, &state, &manifest).unwrap();
        apply(&dir, &mut state, &manifest, planned, &HashMap::new(), 2).unwrap();
        assert_eq!(
            std::fs::read(dir.join(".git/HEAD")).unwrap(),
            b"ref: refs/heads/main"
        );
        assert_eq!(
            std::fs::read(dir.join(".git/objects/ab/cdef")).unwrap(),
            b"object"
        );
        assert_eq!(
            std::fs::read(dir.join("app/.git")).unwrap(),
            b"gitdir: /elsewhere"
        );
        assert!(!dir.join("app/old.md").exists());
        assert!(dir.join(OUTPUTS).is_dir());
        assert_eq!(state.version, Some(2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_state_from_before_plain_folders_reads_as_empty() {
        let dir = temp_folder("format");
        std::fs::create_dir_all(dir.join(SYNC_DIR)).unwrap();
        std::fs::write(
            dir.join(SYNC_DIR).join(STATE_FILE),
            br#"{"version":7,"files":{},"sealed_of":{}}"#,
        )
        .unwrap();
        assert_eq!(load_state(&dir).version, None);
        save_state(
            &dir,
            &State {
                version: Some(8),
                ..State::default()
            },
        )
        .unwrap();
        assert_eq!(load_state(&dir).version, Some(8));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_chunk_is_named_by_the_hash_of_its_own_bytes() {
        assert_eq!(
            hash_of(b"hello"),
            blake3::hash(b"hello").to_hex().to_string()
        );
        assert!(is_hash(&hash_of(b"hello")));
        assert!(!is_hash("ABC"));
    }

    #[test]
    fn pending_push_round_trips_through_state_file() {
        let dir = temp_folder("pending");
        let pending = PendingPush {
            turn_nonce: "turn_abc".into(),
            base_version: 4,
        };
        let state = State {
            version: Some(4),
            pending_push: Some(pending.clone()),
            ..State::default()
        };
        save_state(&dir, &state).unwrap();
        let loaded = load_state(&dir);
        assert_eq!(loaded.version, Some(4));
        assert_eq!(loaded.pending_push, Some(pending));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
