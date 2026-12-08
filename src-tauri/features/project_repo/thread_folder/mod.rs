mod local;
mod seal;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use futures_util::StreamExt;
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use self::local::{
    each_chunk, load_state, millis, read_range, save_state, walk, Fetched, LocalChunk, LocalFile, Manifest, ManifestFile,
    SealedAs, Source, Stayed,
};
use self::seal::{epoch_of, hash_of, is_hash, open_chunk, open_manifest, seal_chunk, seal_manifest};
use super::rooms::{ring, safe};
use crate::project_repo::seal::SealError;
use crate::project_repo::vault::EpochKeys;
use crate::server_api::{segment, Server, ServerError};

const MOST_SEALED_CHUNK: usize = local::MOST_CHUNK + 4096;
const BATCH_BYTES: usize = 32 * 1024 * 1024;
const BATCH_HASHES: usize = 512;
const AT_ONCE: usize = 6;

static BUSY: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

struct Held(String);

impl Drop for Held {
    fn drop(&mut self) {
        if let Ok(mut busy) = BUSY.lock() {
            busy.remove(&self.0);
        }
    }
}

fn hold(thread_id: &str) -> Result<Held, String> {
    let mut busy = BUSY.lock().map_err(|_| "The thread's folder is busy.")?;
    if !busy.insert(thread_id.to_owned()) {
        return Err("Misty is already bringing this thread's folder up to date.".into());
    }
    Ok(Held(thread_id.to_owned()))
}

#[derive(Clone)]
struct Target {
    space_id: String,
    project_id: String,
    channel_id: String,
    thread_id: String,
}

impl Target {
    fn checked(space_id: String, project_id: String, channel_id: String, thread_id: String) -> Result<Self, String> {
        if ![&space_id, &project_id, &channel_id, &thread_id].iter().all(|id| safe(id)) {
            return Err("That agent thread isn't available.".into());
        }
        Ok(Self {
            space_id,
            project_id,
            channel_id,
            thread_id,
        })
    }

    fn path(&self, rest: &str) -> String {
        format!(
            "/spaces/{}/conversations/{}/agent-threads/{}{rest}",
            segment(&self.space_id),
            segment(&self.channel_id),
            segment(&self.thread_id)
        )
    }

    fn folder(&self) -> Result<PathBuf, String> {
        let store = crate::server_api::store().ok_or("Misty isn't ready yet.")?;
        crate::engines::chat_folder::working_folder(&store, &self.thread_id)
    }
}

struct Keys {
    project_id: String,
    ring: Arc<EpochKeys>,
    fresh: bool,
}

impl Keys {
    fn new(project_id: &str, fresh: bool) -> Result<Self, String> {
        Ok(Self {
            project_id: project_id.to_owned(),
            ring: ring(project_id, fresh)?,
            fresh,
        })
    }

    fn open<T>(&mut self, open: impl Fn(&EpochKeys) -> Result<T, SealError>) -> Result<T, String> {
        match open(&self.ring) {
            Err(SealError::UnknownEpoch) if !self.fresh => {
                self.ring = ring(&self.project_id, true)?;
                self.fresh = true;
                open(&self.ring).map_err(|error| error.to_string())
            }
            other => other.map_err(|error| error.to_string()),
        }
    }
}

fn block<T>(future: impl std::future::Future<Output = Result<T, ServerError>>) -> Result<T, ServerError> {
    tauri::async_runtime::block_on(future)
}

#[derive(Deserialize)]
struct WireFolder {
    version: u64,
    epoch: u64,
    sealed: String,
}

#[derive(Deserialize)]
struct WireMissing {
    missing: Vec<String>,
}

#[derive(Serialize)]
pub struct Pulled {
    version: Option<u64>,
    files: usize,
    written: usize,
    fetched: usize,
    stayed_elsewhere: Vec<Stayed>,
}

#[derive(Serialize)]
pub struct Pushed {
    version: u64,
    files: usize,
    uploaded: usize,
    stayed_local: Vec<Stayed>,
}

#[derive(Serialize)]
pub struct FolderVersion {
    version: u64,
    turn_nonce: Option<String>,
    created_at: Value,
}

fn damaged() -> String {
    "The thread's folder on the server is damaged.".into()
}

fn latest(server: &Server, target: &Target) -> Result<Option<WireFolder>, String> {
    match block(server.json::<WireFolder>(Method::GET, &target.path("/folder"), None)) {
        Ok(folder) => Ok(Some(folder)),
        Err(error) if error.status == 404 && error.code == "no_folder" => Ok(None),
        Err(error) => Err(error.message),
    }
}

fn open_wire_manifest(keys: &mut Keys, target: &Target, wire: &WireFolder) -> Result<Manifest, String> {
    let sealed = STANDARD.decode(&wire.sealed).map_err(|_| damaged())?;
    if epoch_of(&sealed) != Some(wire.epoch) {
        return Err(damaged());
    }
    let plain = keys.open(|ring| open_manifest(ring, &target.project_id, &target.channel_id, &target.thread_id, wire.version, &sealed))?;
    serde_json::from_slice(&plain).map_err(|_| damaged())
}

fn fetch_chunks(server: &Server, target: &Target, keys: &mut Keys, folder: &Path, wanted: &BTreeSet<String>) -> Result<HashMap<String, Fetched>, String> {
    if wanted.is_empty() {
        return Ok(HashMap::new());
    }
    let dir = local::fetch_dir(folder)?;
    let downloads = wanted.iter().cloned().map(|hash| {
        let server = server.clone();
        let path = target.path(&format!("/chunks/{hash}"));
        async move {
            let got = server.get_bytes(&path, MOST_SEALED_CHUNK).await;
            (hash, got)
        }
    });
    let mut sealed_files = Vec::with_capacity(wanted.len());
    tauri::async_runtime::block_on(async {
        let mut stream = futures_util::stream::iter(downloads).buffer_unordered(AT_ONCE);
        while let Some((hash, got)) = stream.next().await {
            let sealed = got.map_err(|error| error.message)?;
            if hash_of(&sealed) != hash {
                return Err(damaged());
            }
            let file = dir.join(format!("{hash}.sealed"));
            file_access::fs::write(&file, &sealed).map_err(|error| format!("Misty couldn't keep a piece of the thread's folder: {error}"))?;
            sealed_files.push((hash, file));
        }
        Ok::<(), String>(())
    })?;
    let mut fetched = HashMap::with_capacity(sealed_files.len());
    for (hash, sealed_file) in sealed_files {
        let sealed = file_access::fs::read(&sealed_file).map_err(|error| format!("Misty couldn't read a piece of the thread's folder: {error}"))?;
        let epoch = epoch_of(&sealed).ok_or_else(damaged)?;
        let plain = keys.open(|ring| open_chunk(ring, &target.project_id, &target.channel_id, &target.thread_id, &sealed))?;
        let file = dir.join(&hash);
        file_access::fs::write(&file, plain.as_slice()).map_err(|error| format!("Misty couldn't keep a piece of the thread's folder: {error}"))?;
        let _ = file_access::fs::remove_file(&sealed_file);
        fetched.insert(
            hash,
            Fetched {
                file,
                plain: hash_of(&plain),
                epoch,
            },
        );
    }
    Ok(fetched)
}

fn apply_manifest(server: &Server, target: &Target, keys: &mut Keys, folder: &Path, manifest: &Manifest, version: u64) -> Result<(usize, usize, usize), String> {
    let mut state = load_state(folder);
    let plan = local::plan(folder, &state, manifest)?;
    let wanted = plan.fetch.clone();
    let result = fetch_chunks(server, target, keys, folder, &wanted).and_then(|fetched| {
        let count = fetched.len();
        local::apply(folder, &mut state, manifest, plan, &fetched, version).map(|applied| (applied.files, applied.written, count))
    });
    local::clear_scratch(folder);
    result
}

fn pull(target: &Target) -> Result<Pulled, String> {
    let folder = target.folder()?;
    let server = crate::server_api::active()?;
    let Some(wire) = latest(&server, target)? else {
        return Ok(Pulled {
            version: None,
            files: 0,
            written: 0,
            fetched: 0,
            stayed_elsewhere: Vec::new(),
        });
    };
    let mut keys = Keys::new(&target.project_id, false)?;
    let manifest = open_wire_manifest(&mut keys, target, &wire)?;
    let (files, written, fetched) = apply_manifest(&server, target, &mut keys, &folder, &manifest, wire.version)?;
    Ok(Pulled {
        version: Some(wire.version),
        files,
        written,
        fetched,
        stayed_elsewhere: manifest.stayed,
    })
}

struct Upload<'a> {
    server: &'a Server,
    target: &'a Target,
    connection_id: &'a str,
    fresh: bool,
    pending: Vec<(String, Vec<u8>)>,
    pending_bytes: usize,
    known: HashSet<String>,
    uploaded: usize,
}

impl<'a> Upload<'a> {
    fn new(server: &'a Server, target: &'a Target, connection_id: &'a str, fresh: bool) -> Self {
        Self {
            server,
            target,
            connection_id,
            fresh,
            pending: Vec::new(),
            pending_bytes: 0,
            known: HashSet::new(),
            uploaded: 0,
        }
    }

    fn add(&mut self, hash: String, sealed: Vec<u8>) -> Result<(), Refusal> {
        if !self.known.insert(hash.clone()) {
            return Ok(());
        }
        self.pending_bytes += sealed.len();
        self.pending.push((hash, sealed));
        if self.pending_bytes >= BATCH_BYTES || self.pending.len() >= BATCH_HASHES {
            self.flush()?;
        }
        Ok(())
    }

    fn missing(&self, hashes: &[String]) -> Result<HashSet<String>, Refusal> {
        let mut missing = HashSet::new();
        for batch in hashes.chunks(BATCH_HASHES) {
            let answer: WireMissing = block(self.server.json(Method::POST, &self.target.path("/chunks/missing"), Some(json!({ "hashes": batch }))))
                .map_err(|error| refusal(error, self.fresh))?;
            missing.extend(answer.missing.into_iter().filter(|hash| is_hash(hash)));
        }
        Ok(missing)
    }

    fn flush(&mut self) -> Result<(), Refusal> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let pending = std::mem::take(&mut self.pending);
        self.pending_bytes = 0;
        let hashes: Vec<String> = pending.iter().map(|(hash, _)| hash.clone()).collect();
        let missing = self.missing(&hashes)?;
        let query = format!("?connection_id={}", segment(self.connection_id));
        let uploads: Vec<_> = pending
            .into_iter()
            .filter(|(hash, _)| missing.contains(hash))
            .map(|(hash, sealed)| {
                let server = self.server.clone();
                let path = self.target.path(&format!("/chunks/{hash}{query}"));
                async move { server.put_bytes(&path, sealed).await }
            })
            .collect();
        let count = uploads.len();
        let fresh = self.fresh;
        tauri::async_runtime::block_on(async {
            let mut stream = futures_util::stream::iter(uploads).buffer_unordered(AT_ONCE);
            while let Some(sent) = stream.next().await {
                sent.map_err(|error| refusal(error, fresh))?;
            }
            Ok::<(), Refusal>(())
        })?;
        self.uploaded += count;
        Ok(())
    }
}

fn refusal(error: ServerError, fresh: bool) -> Refusal {
    match error.code.as_str() {
        "key_rotation_needed" if !fresh => Refusal::Rotate,
        "key_rotation_needed" => Refusal::Say("The Project's key changed. Try again.".into()),
        "version_conflict" => Refusal::Say("The thread's folder moved on since this computer last had it. Take in the newer one first.".into()),
        "chunks_missing" => Refusal::Say("Some of the folder's pieces didn't reach the server. Try again.".into()),
        "not_runner" => Refusal::Say("Only the computer running this thread's turn can save its folder.".into()),
        "space_storage_quota_exceeded" => Refusal::Say("This Space has no room left for the thread's folder.".into()),
        "too_large" => Refusal::Say("A piece of the thread's folder was too large for the server.".into()),
        _ => Refusal::Say(error.message),
    }
}

enum Refusal {
    Rotate,
    Say(String),
}

impl From<String> for Refusal {
    fn from(message: String) -> Self {
        Self::Say(message)
    }
}

fn push_once(target: &Target, folder: &Path, turn_nonce: &str, connection_id: &str, fresh: bool) -> Result<Pushed, Refusal> {
    let server = crate::server_api::active()?;
    let keys = ring(&target.project_id, fresh)?;
    let key = keys.newest().ok_or_else(|| "This computer has no key for the Project yet.".to_string())?;
    let mut state = load_state(folder);
    let expected = state.version.unwrap_or(0);
    let (found, stayed) = walk(folder)?;
    let mut upload = Upload::new(&server, target, connection_id, fresh);
    let mut reused: HashMap<String, Source> = HashMap::new();
    let mut files: Vec<(String, LocalFile, u64)> = Vec::with_capacity(found.len());
    let sealed_failed = |error: SealError| error.to_string();
    for file in &found {
        let unchanged = state.files.get(&file.path).filter(|record| {
            record.size == file.size && record.modified == file.modified && record.chunks.iter().all(|chunk| chunk.epoch == key.epoch)
        });
        if let Some(record) = unchanged {
            let mut offset = 0u64;
            for chunk in &record.chunks {
                reused.entry(chunk.sealed.clone()).or_insert_with(|| Source {
                    full: file.full.clone(),
                    offset,
                    len: chunk.len,
                    plain: chunk.plain.clone(),
                    epoch: chunk.epoch,
                });
                offset += chunk.len;
            }
            let record = LocalFile {
                size: file.size,
                modified: file.modified,
                mode: file.mode,
                chunks: record.chunks.clone(),
            };
            files.push((file.path.clone(), record, file.modified));
            continue;
        }
        let mut chunks = Vec::new();
        let mut size = 0u64;
        each_chunk::<Refusal>(&file.full, |offset, data| {
            let plain = hash_of(&data);
            let len = data.len() as u64;
            size += len;
            let known = state.sealed_of.get(&plain).filter(|known| known.epoch == key.epoch).map(|known| known.hash.clone());
            let sealed_hash = match known {
                Some(hash) => {
                    reused.entry(hash.clone()).or_insert_with(|| Source {
                        full: file.full.clone(),
                        offset,
                        len,
                        plain: plain.clone(),
                        epoch: key.epoch,
                    });
                    hash
                }
                None => {
                    let sealed = seal_chunk(&key, &target.project_id, &target.channel_id, &target.thread_id, &data).map_err(sealed_failed)?;
                    let hash = hash_of(&sealed);
                    state.sealed_of.insert(
                        plain.clone(),
                        SealedAs {
                            hash: hash.clone(),
                            epoch: key.epoch,
                        },
                    );
                    upload.add(hash.clone(), sealed)?;
                    hash
                }
            };
            chunks.push(LocalChunk {
                sealed: sealed_hash,
                plain,
                len,
                epoch: key.epoch,
            });
            Ok(())
        })?;
        let record = LocalFile {
            size,
            modified: file.modified,
            mode: file.mode,
            chunks,
        };
        files.push((file.path.clone(), record, file.modified));
    }
    upload.flush()?;
    let unchecked: Vec<String> = reused.keys().filter(|hash| !upload.known.contains(*hash)).cloned().collect();
    let missing = upload.missing(&unchecked)?;
    let mut replaced: HashMap<String, String> = HashMap::new();
    for old in missing {
        let Some(source) = reused.get(&old) else {
            continue;
        };
        let bytes = read_range(&source.full, source.offset, source.len)?;
        if hash_of(&bytes) != source.plain {
            return Err(Refusal::Say("A file changed while Misty was saving the thread's folder. Try again.".into()));
        }
        let sealed = seal_chunk(&key, &target.project_id, &target.channel_id, &target.thread_id, &bytes).map_err(sealed_failed)?;
        let hash = hash_of(&sealed);
        state.sealed_of.insert(
            source.plain.clone(),
            SealedAs {
                hash: hash.clone(),
                epoch: key.epoch,
            },
        );
        upload.add(hash.clone(), sealed)?;
        replaced.insert(old, hash);
    }
    upload.flush()?;
    for (_, record, _) in &mut files {
        for chunk in &mut record.chunks {
            if let Some(hash) = replaced.get(&chunk.sealed) {
                chunk.sealed = hash.clone();
            }
        }
    }
    let manifest = Manifest {
        files: files
            .iter()
            .map(|(path, record, modified)| ManifestFile {
                path: path.clone(),
                size: record.size,
                mode: record.mode,
                mtime: millis(*modified),
                chunks: record.chunks.iter().map(|chunk| chunk.sealed.clone()).collect(),
            })
            .collect(),
        stayed: stayed.clone(),
    };
    let referenced: BTreeSet<&str> = manifest.files.iter().flat_map(|file| file.chunks.iter().map(String::as_str)).collect();
    let plain = serde_json::to_vec(&manifest).map_err(|error| error.to_string())?;
    let version = expected + 1;
    let sealed = seal_manifest(&key, &target.project_id, &target.channel_id, &target.thread_id, version, &plain).map_err(sealed_failed)?;
    let body = json!({
        "version": version,
        "expected": expected,
        "epoch": key.epoch,
        "sealed": STANDARD.encode(sealed),
        "chunks": referenced,
        "turn_nonce": turn_nonce,
        "connection_id": connection_id,
    });
    let stored = block(server.send(Method::PUT, &target.path("/folder"), Some(body)));
    if let Err(error) = stored {
        let _ = save_state(folder, &state);
        return Err(refusal(error, fresh));
    }
    let count = files.len();
    state.files = files.into_iter().map(|(path, record, _)| (path, record)).collect();
    state.version = Some(version);
    save_state(folder, &state)?;
    Ok(Pushed {
        version,
        files: count,
        uploaded: upload.uploaded,
        stayed_local: stayed,
    })
}

fn push_in(target: &Target, folder: &Path, turn_nonce: &str, connection_id: &str) -> Result<Pushed, String> {
    match push_once(target, folder, turn_nonce, connection_id, false) {
        Ok(pushed) => Ok(pushed),
        Err(Refusal::Say(message)) => Err(message),
        Err(Refusal::Rotate) => match push_once(target, folder, turn_nonce, connection_id, true) {
            Ok(pushed) => Ok(pushed),
            Err(Refusal::Say(message)) => Err(message),
            Err(Refusal::Rotate) => Err("The Project's key changed. Try again.".into()),
        },
    }
}

fn push(target: &Target, turn_nonce: &str, connection_id: &str) -> Result<Pushed, String> {
    let folder = target.folder()?;
    push_in(target, &folder, turn_nonce, connection_id)
}

fn versions(target: &Target, before: Option<u64>, limit: Option<u32>) -> Result<Vec<FolderVersion>, String> {
    let server = crate::server_api::active()?;
    let mut query = vec![format!("limit={}", limit.unwrap_or(50).clamp(1, 100))];
    if let Some(before) = before {
        query.push(format!("before={before}"));
    }
    let path = target.path(&format!("/folder/versions?{}", query.join("&")));
    let answer: Value = block(server.json(Method::GET, &path, None)).map_err(|error| error.message)?;
    let listed = answer["versions"].as_array().cloned().unwrap_or_default();
    Ok(listed
        .into_iter()
        .filter_map(|item| {
            Some(FolderVersion {
                version: item["version"].as_u64()?,
                turn_nonce: item["turn_nonce"].as_str().map(str::to_owned),
                created_at: item["created_at"].clone(),
            })
        })
        .collect())
}

fn restore(target: &Target, version: u64, turn_nonce: &str, connection_id: &str) -> Result<Pushed, String> {
    let folder = target.folder()?;
    let server = crate::server_api::active()?;
    let wire: WireFolder = block(server.json(Method::GET, &target.path(&format!("/folder/versions/{version}")), None)).map_err(|error| error.message)?;
    if wire.version != version {
        return Err(damaged());
    }
    let mut keys = Keys::new(&target.project_id, false)?;
    let manifest = open_wire_manifest(&mut keys, target, &wire)?;
    apply_manifest(&server, target, &mut keys, &folder, &manifest, version)?;
    let newest = latest(&server, target)?.map(|folder| folder.version).unwrap_or(0);
    let mut state = load_state(&folder);
    state.version = Some(newest);
    save_state(&folder, &state)?;
    push_in(target, &folder, turn_nonce, connection_id)
}

async fn run<T: Send + 'static>(job: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(job).await.map_err(|error| error.to_string())?
}

fn nonce_of(turn_nonce: &str) -> Result<(), String> {
    safe(turn_nonce).then_some(()).ok_or_else(|| "That turn isn't available.".to_string())
}

fn connection_of(connection_id: &str) -> Result<(), String> {
    (!connection_id.is_empty() && connection_id.len() <= 256 && connection_id.chars().all(|c| c.is_ascii_graphic()))
        .then_some(())
        .ok_or_else(|| "Only the computer running this thread's turn can save its folder.".to_string())
}

#[tauri::command]
pub async fn thread_folder_pull(
    webview: tauri::Webview,
    space_id: String,
    project_id: String,
    channel_id: String,
    thread_id: String,
) -> Result<Pulled, String> {
    super::service::person_window(&webview)?;
    let target = Target::checked(space_id, project_id, channel_id, thread_id)?;
    run(move || {
        let _held = hold(&target.thread_id)?;
        pull(&target)
    })
    .await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn thread_folder_push(
    webview: tauri::Webview,
    space_id: String,
    project_id: String,
    channel_id: String,
    thread_id: String,
    turn_nonce: String,
    connection_id: String,
) -> Result<Pushed, String> {
    super::service::person_window(&webview)?;
    let target = Target::checked(space_id, project_id, channel_id, thread_id)?;
    nonce_of(&turn_nonce)?;
    connection_of(&connection_id)?;
    run(move || {
        let _held = hold(&target.thread_id)?;
        push(&target, &turn_nonce, &connection_id)
    })
    .await
}

#[tauri::command]
pub async fn thread_folder_versions(
    webview: tauri::Webview,
    space_id: String,
    project_id: String,
    channel_id: String,
    thread_id: String,
    before: Option<u64>,
    limit: Option<u32>,
) -> Result<Vec<FolderVersion>, String> {
    super::service::person_window(&webview)?;
    let target = Target::checked(space_id, project_id, channel_id, thread_id)?;
    run(move || versions(&target, before, limit)).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn thread_folder_restore(
    webview: tauri::Webview,
    space_id: String,
    project_id: String,
    channel_id: String,
    thread_id: String,
    version: u64,
    turn_nonce: String,
    connection_id: String,
) -> Result<Pushed, String> {
    super::service::person_window(&webview)?;
    let target = Target::checked(space_id, project_id, channel_id, thread_id)?;
    nonce_of(&turn_nonce)?;
    connection_of(&connection_id)?;
    run(move || {
        let _held = hold(&target.thread_id)?;
        restore(&target, version, &turn_nonce, &connection_id)
    })
    .await
}
