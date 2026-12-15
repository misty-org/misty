#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "headless thread folder sync stages and writes files in the thread's own working folder"
)]

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use futures_util::StreamExt as _;
use protocol::ThreadRef;
use serde::Deserialize;
use serde_json::json;
use thread_folder::{
    apply, clear_scratch, each_chunk, fetch_dir, hash_of, is_hash, load_state, matches_state,
    millis, plan, read_range, save_state, walk, Fetched, LocalChunk, LocalFile, Manifest,
    ManifestFile, PendingPush, Source, MOST_CHUNK,
};

use crate::realtime::Realtime;

const BATCH_BYTES: usize = 32 * 1024 * 1024;
const BATCH_HASHES: usize = 512;
const AT_ONCE: usize = 6;

fn segment(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

pub(crate) fn thread_path(thread: &ThreadRef, rest: &str) -> String {
    format!(
        "/spaces/{}/conversations/{}/agent-threads/{}{rest}",
        segment(&thread.space),
        segment(&thread.channel),
        segment(&thread.thread),
    )
}

#[derive(Deserialize)]
struct WireFolder {
    version: u64,
    body: Manifest,
}

#[derive(Deserialize)]
struct WireMissing {
    missing: Vec<String>,
}

pub(crate) async fn pull(
    realtime: &Realtime,
    thread: &ThreadRef,
    folder: &Path,
) -> Result<Option<u64>, String> {
    let Some(raw) = realtime
        .get_optional(&thread_path(thread, "/folder"))
        .await
        .map_err(|error| format!("folder pull GET failed: {error:?}"))?
    else {
        return Ok(None);
    };
    let wire: WireFolder = serde_json::from_value(raw)
        .map_err(|error| format!("invalid thread folder manifest: {error}"))?;

    let mut state = load_state(folder);
    if state.version == Some(wire.version)
        && state.pending_push.is_none()
        && matches_state(folder, &state)
    {
        return Ok(Some(wire.version));
    }

    let planned = plan(folder, &state, &wire.body)?;
    let wanted = planned.fetch.clone();
    let result = async {
        let fetched = fetch_chunks(realtime, thread, folder, &wanted).await?;
        apply(
            folder,
            &mut state,
            &wire.body,
            planned,
            &fetched,
            wire.version,
        )?;
        Ok::<u64, String>(wire.version)
    }
    .await;
    clear_scratch(folder);
    result.map(Some)
}

async fn fetch_chunks(
    realtime: &Realtime,
    thread: &ThreadRef,
    folder: &Path,
    wanted: &BTreeSet<String>,
) -> Result<HashMap<String, Fetched>, String> {
    if wanted.is_empty() {
        return Ok(HashMap::new());
    }
    let dir = fetch_dir(folder)?;
    let mut fetched = HashMap::with_capacity(wanted.len());
    let downloads = wanted.iter().cloned().map(|hash| {
        let path = thread_path(thread, &format!("/chunks/{hash}"));
        async move {
            let got = realtime.get_bytes(&path, MOST_CHUNK).await;
            (hash, got)
        }
    });
    let mut stream = futures_util::stream::iter(downloads).buffer_unordered(AT_ONCE);
    while let Some((hash, got)) = stream.next().await {
        let bytes = got.map_err(|error| format!("chunk {hash} fetch failed: {error:?}"))?;
        if hash_of(&bytes) != hash {
            return Err("downloaded thread folder chunk hash mismatch".into());
        }
        let file = dir.join(format!("{hash}.part"));
        std::fs::write(&file, &bytes)
            .map_err(|error| format!("couldn't write fetched chunk {hash}: {error}"))?;
        fetched.insert(hash, Fetched { file });
    }
    Ok(fetched)
}

struct Uploader<'a> {
    realtime: &'a Realtime,
    thread: &'a ThreadRef,
    connection_id: &'a str,
    pending: Vec<(String, Vec<u8>)>,
    pending_bytes: usize,
    known: HashSet<String>,
}

impl<'a> Uploader<'a> {
    fn new(realtime: &'a Realtime, thread: &'a ThreadRef, connection_id: &'a str) -> Self {
        Self {
            realtime,
            thread,
            connection_id,
            pending: Vec::new(),
            pending_bytes: 0,
            known: HashSet::new(),
        }
    }

    async fn add(&mut self, hash: String, bytes: Vec<u8>) -> Result<(), String> {
        if !self.known.insert(hash.clone()) {
            return Ok(());
        }
        self.pending_bytes += bytes.len();
        self.pending.push((hash, bytes));
        if self.pending_bytes >= BATCH_BYTES || self.pending.len() >= BATCH_HASHES {
            self.flush().await?;
        }
        Ok(())
    }

    async fn missing(&self, hashes: &[String]) -> Result<HashSet<String>, String> {
        let mut missing = HashSet::new();
        for batch in hashes.chunks(BATCH_HASHES) {
            let raw = self
                .realtime
                .post_json(
                    &thread_path(self.thread, "/chunks/missing"),
                    json!({ "hashes": batch }),
                )
                .await
                .map_err(|error| format!("chunks/missing failed: {error:?}"))?;
            let answer: WireMissing = serde_json::from_value(raw)
                .map_err(|error| format!("invalid chunks/missing reply: {error}"))?;
            missing.extend(answer.missing.into_iter().filter(|hash| is_hash(hash)));
        }
        Ok(missing)
    }

    async fn flush(&mut self) -> Result<(), String> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let pending = std::mem::take(&mut self.pending);
        self.pending_bytes = 0;
        let hashes: Vec<String> = pending.iter().map(|(hash, _)| hash.clone()).collect();
        let missing = self.missing(&hashes).await?;
        let query = format!("?connection_id={}", segment(self.connection_id));
        let uploads = pending
            .into_iter()
            .filter(|(hash, _)| missing.contains(hash))
            .map(|(hash, bytes)| {
                let path = thread_path(self.thread, &format!("/chunks/{hash}{query}"));
                let realtime = self.realtime;
                async move { realtime.put_bytes(&path, bytes).await }
            });
        let mut stream = futures_util::stream::iter(uploads).buffer_unordered(AT_ONCE);
        while let Some(sent) = stream.next().await {
            sent.map_err(|error| format!("chunk upload failed: {error:?}"))?;
        }
        Ok(())
    }
}

pub(crate) async fn push(
    realtime: &Realtime,
    thread: &ThreadRef,
    folder: &Path,
    turn_nonce: &str,
    connection_id: &str,
) -> Result<u64, String> {
    let mut state = load_state(folder);
    let expected = state.version.unwrap_or(0);
    let (found, stayed) = walk(folder)?;

    if found.is_empty() && state.files.is_empty() && expected == 0 {
        return Ok(0);
    }

    let mut uploader = Uploader::new(realtime, thread, connection_id);
    let mut reused: HashMap<String, Source> = HashMap::new();
    let mut files: Vec<(String, LocalFile, u64)> = Vec::with_capacity(found.len());

    for file in &found {
        let unchanged = state
            .files
            .get(&file.path)
            .filter(|record| record.size == file.size && record.modified == file.modified);
        if let Some(record) = unchanged {
            let mut offset = 0u64;
            for chunk in &record.chunks {
                reused.entry(chunk.hash.clone()).or_insert_with(|| Source {
                    full: file.full.clone(),
                    offset,
                    len: chunk.len,
                });
                offset += chunk.len;
            }
            files.push((
                file.path.clone(),
                LocalFile {
                    size: file.size,
                    modified: file.modified,
                    mode: file.mode,
                    chunks: record.chunks.clone(),
                },
                file.modified,
            ));
            continue;
        }

        let mut chunks = Vec::new();
        let mut collected: Vec<(String, Vec<u8>)> = Vec::new();
        let mut size = 0u64;
        each_chunk::<String>(&file.full, |_, data| {
            let hash = hash_of(&data);
            let len = data.len() as u64;
            size += len;
            chunks.push(LocalChunk {
                hash: hash.clone(),
                len,
            });
            collected.push((hash, data));
            Ok(())
        })?;
        for (hash, data) in collected {
            uploader.add(hash, data).await?;
        }
        files.push((
            file.path.clone(),
            LocalFile {
                size,
                modified: file.modified,
                mode: file.mode,
                chunks,
            },
            file.modified,
        ));
    }

    uploader.flush().await?;
    let unchecked: Vec<String> = reused
        .keys()
        .filter(|hash| !uploader.known.contains(*hash))
        .cloned()
        .collect();
    if !unchecked.is_empty() {
        let missing = uploader.missing(&unchecked).await?;
        for hash in missing {
            let Some(source) = reused.get(&hash) else {
                continue;
            };
            let bytes = read_range(&source.full, source.offset, source.len)?;
            if hash_of(&bytes) != hash {
                return Err("file changed during headless folder push".into());
            }
            uploader.add(hash, bytes).await?;
        }
        uploader.flush().await?;
    }

    let manifest = Manifest {
        files: files
            .iter()
            .map(|(path, record, modified)| ManifestFile {
                path: path.clone(),
                size: record.size,
                mode: record.mode,
                mtime: millis(*modified),
                chunks: record.chunks.iter().map(|c| c.hash.clone()).collect(),
            })
            .collect(),
        stayed,
    };
    let referenced: BTreeSet<&str> = manifest
        .files
        .iter()
        .flat_map(|file| file.chunks.iter().map(String::as_str))
        .collect();
    let version = expected + 1;
    let body = json!({
        "version": version,
        "expected": expected,
        "body": manifest,
        "chunks": referenced,
        "turn_nonce": turn_nonce,
        "connection_id": connection_id,
    });
    if let Err(error) = realtime
        .put_json(&thread_path(thread, "/folder"), body)
        .await
    {
        state.pending_push = Some(PendingPush {
            turn_nonce: turn_nonce.to_owned(),
            base_version: expected,
        });
        let _ = save_state(folder, &state);
        return Err(format!("folder PUT failed: {error:?}"));
    }
    state.files = files
        .into_iter()
        .map(|(path, record, _)| (path, record))
        .collect();
    state.version = Some(version);
    state.pending_push = None;
    save_state(folder, &state)?;
    Ok(version)
}
