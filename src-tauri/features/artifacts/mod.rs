pub(crate) mod commands;
pub(crate) mod guard;
pub(crate) mod outputs;
pub(crate) mod tools;

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::project_repo::seal::{
    artifact_plain_len, open_artifact, open_artifact_meta, seal_artifact, seal_artifact_meta, KeyRing,
};
use crate::project_repo::vault::EpochKeys;
use crate::server_api::{segment, Server, ServerError};

const PAGE: usize = 200;
const MOST_PAGES: usize = 50;
const MOST_TRIES: usize = 3;
const MAX_NAME_BYTES: usize = 255;

#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct Artifact {
    pub id: String,
    pub space_id: String,
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub current_version: u64,
    pub last_version: u64,
    pub version_count: u64,
    pub agent_id: String,
    pub thread_id: String,
    pub project_id: String,
    pub path: String,
    pub created_by: String,
    pub updated_by: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct Wire {
    pub id: String,
    #[serde(default)]
    pub space_id: String,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub meta: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub current_version: u64,
    #[serde(default)]
    pub last_version: u64,
    #[serde(default)]
    pub version_count: u64,
    #[serde(default)]
    pub agent_id: String,
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub created_by: String,
    #[serde(default)]
    pub updated_by: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Default, Deserialize, Serialize)]
struct Meta {
    name: String,
    #[serde(default)]
    mime: String,
    #[serde(default)]
    path: String,
}

#[derive(Default)]
pub(crate) struct Filter<'a> {
    pub agent_id: Option<&'a str>,
    pub thread_id: Option<&'a str>,
    pub project_id: Option<&'a str>,
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    artifacts: Vec<Wire>,
    #[serde(default)]
    next_cursor: Option<String>,
}

pub(crate) struct Tags<'a> {
    pub agent_id: &'a str,
    pub thread_id: &'a str,
    pub project_id: &'a str,
    pub path: &'a str,
}

#[derive(Clone)]
pub(crate) enum Source {
    File(PathBuf),
    Bytes(Arc<Vec<u8>>),
}

pub(crate) trait KeySource: Send + Sync {
    fn ring(&self, project_id: &str) -> Result<EpochKeys, String>;
}

struct ProjectKeys;

impl KeySource for ProjectKeys {
    fn ring(&self, project_id: &str) -> Result<EpochKeys, String> {
        let synced = crate::project_repo::service::sync_project_keys(project_id);
        crate::project_repo::service::project_key_ring(project_id)
            .map_err(|missing| synced.err().unwrap_or(missing))
    }
}

pub(crate) struct Keys {
    source: Arc<dyn KeySource>,
    held: Mutex<HashMap<String, Arc<EpochKeys>>>,
}

impl Keys {
    pub(crate) fn new(source: Arc<dyn KeySource>) -> Self {
        Self {
            source,
            held: Mutex::new(HashMap::new()),
        }
    }

    pub(crate) fn project() -> Self {
        Self::new(Arc::new(ProjectKeys))
    }

    async fn ring(&self, project_id: &str) -> Result<Arc<EpochKeys>, String> {
        if project_id.is_empty() {
            return Err("This artifact belongs to no Project.".into());
        }
        if let Some(found) = self.held.lock().map_err(|_| "The Project's keys are busy.")?.get(project_id) {
            return Ok(found.clone());
        }
        let source = self.source.clone();
        let asked = project_id.to_owned();
        let ring = tokio::task::spawn_blocking(move || source.ring(&asked))
            .await
            .map_err(|error| error.to_string())??;
        let ring = Arc::new(ring);
        if let Ok(mut held) = self.held.lock() {
            held.insert(project_id.to_owned(), ring.clone());
        }
        Ok(ring)
    }

    fn forget(&self, project_id: &str) {
        if let Ok(mut held) = self.held.lock() {
            held.remove(project_id);
        }
    }
}

fn sealed_error(message: impl std::fmt::Display) -> ServerError {
    ServerError {
        status: 0,
        code: "sealed".into(),
        message: message.to_string(),
    }
}

fn space_path(space: &str, rest: &str) -> String {
    format!("/spaces/{}/artifacts{rest}", segment(space))
}

fn artifact_path(space: &str, id: &str, rest: &str) -> String {
    space_path(space, &format!("/{}{rest}", segment(id)))
}

pub(crate) fn new_id() -> String {
    format!("art_{}", uuid::Uuid::new_v4())
}

pub(crate) fn mime_of(name: &str) -> &'static str {
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    match extension.as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("heic") => "image/heic",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("m4a") => "audio/mp4",
        Some("ogg") => "audio/ogg",
        Some("flac") => "audio/flac",
        Some("mp4") => "video/mp4",
        Some("mov") => "video/quicktime",
        Some("webm") => "video/webm",
        Some("pdf") => "application/pdf",
        Some("md") => "text/markdown",
        Some("txt") => "text/plain",
        Some("csv") => "text/csv",
        Some("json") => "application/json",
        Some("html" | "htm") => "text/html",
        Some("xml") => "application/xml",
        Some("zip") => "application/zip",
        Some("docx") => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("pptx") => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

fn digest(file: &Path) -> Result<(String, u64), String> {
    let mut reader = file_access::fs::File::open(file)
        .map_err(|error| format!("Misty couldn't read {}: {error}", file.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    let mut size = 0u64;
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| format!("Misty couldn't read {}: {error}", file.display()))?;
        if read == 0 {
            break;
        }
        size += read as u64;
        hasher.update(&buffer[..read]);
    }
    Ok((hex::encode(hasher.finalize()), size))
}

pub(crate) fn open_wire(keys: &impl KeyRing, wire: Wire) -> Result<Artifact, String> {
    let sealed = STANDARD
        .decode(wire.meta.as_bytes())
        .map_err(|_| "The artifact's description is damaged.".to_string())?;
    let plain = open_artifact_meta(keys, &wire.project_id, &wire.id, &sealed).map_err(|error| error.to_string())?;
    let meta: Meta = serde_json::from_slice(&plain).map_err(|_| "The artifact's description is damaged.".to_string())?;
    if !good_name(&meta.name) {
        return Err("The artifact's description is damaged.".into());
    }
    let mime = if meta.mime.is_empty() {
        mime_of(&meta.name).to_owned()
    } else {
        meta.mime
    };
    Ok(Artifact {
        size: artifact_plain_len(wire.size),
        id: wire.id,
        space_id: wire.space_id,
        name: meta.name,
        mime,
        current_version: wire.current_version,
        last_version: wire.last_version,
        version_count: wire.version_count,
        agent_id: wire.agent_id,
        thread_id: wire.thread_id,
        project_id: wire.project_id,
        path: meta.path,
        created_by: wire.created_by,
        updated_by: wire.updated_by,
        created_at: wire.created_at,
        updated_at: wire.updated_at,
    })
}

pub(crate) async fn open_one(keys: &Keys, wire: Wire) -> Result<Artifact, String> {
    let ring = keys.ring(&wire.project_id).await?;
    open_wire(&*ring, wire)
}

pub(crate) fn good_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= MAX_NAME_BYTES
        && name != "."
        && name != ".."
        && !name.chars().any(|c| c == '/' || c == '\\' || c.is_control())
}

fn seal_meta(key: &crate::project_repo::seal::ProjectKey, project: &str, id: &str, meta: &Meta) -> Result<String, String> {
    let plain = serde_json::to_vec(meta).map_err(|error| error.to_string())?;
    let sealed = seal_artifact_meta(key, project, id, &plain).map_err(|error| error.to_string())?;
    Ok(STANDARD.encode(sealed))
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, String> {
        let dir = crate::server_api::data_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("artifact-transfers");
        file_access::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        Ok(Self(dir.join(format!("{}.sealed", uuid::Uuid::new_v4().simple()))))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = file_access::fs::remove_file(&self.0);
    }
}

async fn seal_source(
    key: crate::project_repo::seal::ProjectKey,
    project: &str,
    id: &str,
    version: u64,
    source: &Source,
) -> Result<Scratch, String> {
    let scratch = Scratch::new()?;
    let (to, project, id, source) = (scratch.0.clone(), project.to_owned(), id.to_owned(), source.clone());
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let out = file_access::fs::File::create(&to).map_err(|error| error.to_string())?;
        let out = std::io::BufWriter::new(out);
        let sealed = match &source {
            Source::File(path) => {
                let reader = file_access::fs::File::open(path)
                    .map_err(|error| format!("Misty couldn't read {}: {error}", path.display()))?;
                seal_artifact(&key, &project, &id, version, reader, out)
            }
            Source::Bytes(bytes) => seal_artifact(&key, &project, &id, version, bytes.as_slice(), out),
        };
        sealed.map(|_| ()).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())??;
    Ok(scratch)
}

async fn get_wire(server: &Server, space: &str, id: &str) -> Result<Wire, ServerError> {
    server.json(Method::GET, &artifact_path(space, id, ""), None).await
}

async fn list_wires(server: &Server, space: &str, filter: &Filter<'_>) -> Result<Vec<Wire>, ServerError> {
    let mut found = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MOST_PAGES {
        let query = {
            let mut query = url::form_urlencoded::Serializer::new(String::new());
            query.append_pair("limit", &PAGE.to_string());
            for (key, value) in [
                ("agent_id", filter.agent_id),
                ("thread_id", filter.thread_id),
                ("project_id", filter.project_id),
            ] {
                if let Some(value) = value.filter(|value| !value.is_empty()) {
                    query.append_pair(key, value);
                }
            }
            if let Some(cursor) = &cursor {
                query.append_pair("cursor", cursor);
            }
            query.finish()
        };
        let page: Page = server
            .json(Method::GET, &format!("{}?{query}", space_path(space, "")), None)
            .await?;
        found.extend(page.artifacts);
        match page.next_cursor.filter(|next| !next.is_empty()) {
            Some(next) => cursor = Some(next),
            None => break,
        }
    }
    Ok(found)
}

pub(crate) async fn list(
    server: &Server,
    keys: &Keys,
    space: &str,
    filter: &Filter<'_>,
) -> Result<Vec<Artifact>, ServerError> {
    let mut opened = Vec::new();
    for wire in list_wires(server, space, filter).await? {
        if let Ok(artifact) = open_one(keys, wire).await {
            opened.push(artifact);
        }
    }
    Ok(opened)
}

pub(crate) async fn get(server: &Server, keys: &Keys, space: &str, id: &str) -> Result<Artifact, ServerError> {
    let wire = get_wire(server, space, id).await?;
    open_one(keys, wire).await.map_err(sealed_error)
}

async fn upload(server: &Server, space: &str, file: &Path) -> Result<String, String> {
    let (sha, size) = {
        let file = file.to_path_buf();
        tokio::task::spawn_blocking(move || digest(&file))
            .await
            .map_err(|error| error.to_string())??
    };
    let answer: Value = server
        .json(
            Method::POST,
            &space_path(space, "/uploads"),
            Some(json!({ "sha256": sha, "size": size })),
        )
        .await?;
    let upload_id = answer["upload_id"]
        .as_str()
        .filter(|id| !id.is_empty())
        .ok_or("The server didn't start the upload.")?
        .to_owned();
    if answer["present"].as_bool() == Some(true) {
        return Ok(upload_id);
    }
    let mut parts = Vec::new();
    if answer["single"].is_object() {
        server.put_file(&answer["single"], file, 0, size).await?;
    } else if let Some(multipart) = answer["multipart"].as_object() {
        let part_size = multipart
            .get("part_size")
            .and_then(Value::as_u64)
            .filter(|part| *part > 0)
            .ok_or("The server sent an upload Misty can't make.")?;
        for part in multipart
            .get("parts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let number = part["number"]
                .as_u64()
                .filter(|number| *number > 0)
                .ok_or("The server sent an upload Misty can't make.")?;
            let offset = (number - 1) * part_size;
            if offset >= size {
                continue;
            }
            let length = part_size.min(size - offset);
            let target = json!({ "url": part["url"], "method": "PUT" });
            let etag = server
                .put_file(&target, file, offset, length)
                .await?
                .unwrap_or_default();
            parts.push(json!({ "number": number, "etag": etag }));
        }
    } else {
        return Err("The server sent an upload Misty can't make.".into());
    }
    let body = if parts.is_empty() {
        json!({})
    } else {
        json!({ "parts": parts })
    };
    let _: Value = server
        .json(
            Method::POST,
            &space_path(space, &format!("/uploads/{}/complete", segment(&upload_id))),
            Some(body),
        )
        .await?;
    Ok(upload_id)
}

fn retry(error: &ServerError, keys: &Keys, project: &str, attempt: usize) -> bool {
    if attempt + 1 >= MOST_TRIES || error.status != 409 {
        return false;
    }
    match error.code.as_str() {
        "version_conflict" => true,
        "key_rotation_needed" => {
            keys.forget(project);
            true
        }
        _ => false,
    }
}

pub(crate) async fn create(
    server: &Server,
    keys: &Keys,
    space: &str,
    source: &Source,
    name: &str,
    mime: &str,
    tags: &Tags<'_>,
) -> Result<Artifact, String> {
    let project = tags.project_id;
    if project.is_empty() {
        return Err("An artifact belongs to a Project. Pick one to save it in.".into());
    }
    if !good_name(name) {
        return Err("That name can't be used for an artifact.".into());
    }
    let id = new_id();
    let meta = Meta {
        name: name.to_owned(),
        mime: if mime.is_empty() { mime_of(name).to_owned() } else { mime.to_owned() },
        path: tags.path.to_owned(),
    };
    for attempt in 0..MOST_TRIES {
        let ring = keys.ring(project).await?;
        let key = ring
            .newest()
            .ok_or("This computer has no key for the Project yet.")?;
        let sealed = seal_source(key.clone(), project, &id, 1, source).await?;
        let upload_id = upload(server, space, &sealed.0).await?;
        let mut body = json!({
            "id": id,
            "meta": seal_meta(&key, project, &id, &meta)?,
            "upload_id": upload_id,
            "project_id": project,
        });
        for (field, value) in [("agent_id", tags.agent_id), ("thread_id", tags.thread_id)] {
            if !value.is_empty() {
                body[field] = json!(value);
            }
        }
        match server.json::<Wire>(Method::POST, &space_path(space, ""), Some(body)).await {
            Ok(wire) => return open_wire(&*ring, wire),
            Err(error) if retry(&error, keys, project, attempt) => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err("The artifact couldn't be saved. Try again.".into())
}

pub(crate) async fn add_version(
    server: &Server,
    keys: &Keys,
    space: &str,
    id: &str,
    source: &Source,
    agent_id: &str,
    thread_id: &str,
) -> Result<Artifact, String> {
    for attempt in 0..MOST_TRIES {
        let wire = get_wire(server, space, id).await?;
        let project = wire.project_id.clone();
        let ring = keys.ring(&project).await?;
        let key = ring
            .newest()
            .ok_or("This computer has no key for the Project yet.")?;
        let version = wire.last_version.max(wire.current_version) + 1;
        let sealed = seal_source(key, &project, id, version, source).await?;
        let upload_id = upload(server, space, &sealed.0).await?;
        let mut body = json!({ "upload_id": upload_id, "version": version });
        for (field, value) in [("agent_id", agent_id), ("thread_id", thread_id)] {
            if !value.is_empty() {
                body[field] = json!(value);
            }
        }
        match server
            .json::<Wire>(Method::POST, &artifact_path(space, id, "/versions"), Some(body))
            .await
        {
            Ok(wire) => return open_wire(&*ring, wire),
            Err(error) if retry(&error, keys, &project, attempt) => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err("The new version couldn't be saved. Try again.".into())
}

pub(crate) async fn rename(server: &Server, keys: &Keys, space: &str, id: &str, name: &str) -> Result<Artifact, String> {
    let name = name.trim();
    if !good_name(name) {
        return Err("That name can't be used for an artifact.".into());
    }
    for attempt in 0..MOST_TRIES {
        let wire = get_wire(server, space, id).await?;
        let project = wire.project_id.clone();
        let ring = keys.ring(&project).await?;
        let current = open_wire(&*ring, wire)?;
        let key = ring
            .newest()
            .ok_or("This computer has no key for the Project yet.")?;
        let meta = Meta {
            name: name.to_owned(),
            mime: current.mime,
            path: current.path,
        };
        let body = json!({ "meta": seal_meta(&key, &project, id, &meta)? });
        match server.json::<Wire>(Method::PATCH, &artifact_path(space, id, ""), Some(body)).await {
            Ok(wire) => return open_wire(&*ring, wire),
            Err(error) if retry(&error, keys, &project, attempt) => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Err("The artifact couldn't be renamed. Try again.".into())
}

pub(crate) async fn restore(server: &Server, space: &str, id: &str, version: u64) -> Result<(), ServerError> {
    let _: Value = server
        .json(
            Method::POST,
            &artifact_path(space, id, &format!("/versions/{version}/restore")),
            None,
        )
        .await?;
    Ok(())
}

async fn fetch_sealed(
    server: &Server,
    keys: &Keys,
    space: &str,
    id: &str,
    version: Option<u64>,
    most: u64,
) -> Result<(Scratch, Arc<EpochKeys>, String, u64), ServerError> {
    let wire = get_wire(server, space, id).await?;
    let version = version.filter(|version| *version > 0).unwrap_or(wire.current_version);
    let ring = keys.ring(&wire.project_id).await.map_err(sealed_error)?;
    let scratch = Scratch::new().map_err(sealed_error)?;
    let room = most.saturating_add(most / 65536 + 4096);
    server
        .download(&artifact_path(space, id, &format!("/content?version={version}")), &scratch.0, room)
        .await?;
    Ok((scratch, ring, wire.project_id, version))
}

pub(crate) async fn download(
    server: &Server,
    keys: &Keys,
    space: &str,
    id: &str,
    version: Option<u64>,
    to: &Path,
    most: u64,
) -> Result<u64, ServerError> {
    let (sealed, ring, project, version) = fetch_sealed(server, keys, space, id, version, most).await?;
    let (to, id) = (to.to_path_buf(), id.to_owned());
    tokio::task::spawn_blocking(move || -> Result<u64, String> {
        let partial = to.with_extension(format!("{}.part", uuid::Uuid::new_v4().simple()));
        let opened = (|| -> Result<u64, String> {
            let reader = std::io::BufReader::new(file_access::fs::File::open(&sealed.0).map_err(|error| error.to_string())?);
            let mut out = std::io::BufWriter::new(file_access::fs::File::create(&partial).map_err(|error| error.to_string())?);
            open_artifact(&*ring, &project, &id, version, reader, &mut out).map_err(|error| error.to_string())?;
            drop(out);
            let size = file_access::fs::metadata(&partial).map_err(|error| error.to_string())?.len();
            if size > most {
                return Err("That artifact is larger than Misty reads here.".to_string());
            }
            file_access::fs::rename(&partial, &to).map_err(|error| error.to_string())?;
            Ok(size)
        })();
        if opened.is_err() {
            let _ = file_access::fs::remove_file(&partial);
        }
        opened
    })
    .await
    .map_err(sealed_error)?
    .map_err(sealed_error)
}

pub(crate) async fn content(
    server: &Server,
    keys: &Keys,
    space: &str,
    id: &str,
    version: Option<u64>,
    most: u64,
) -> Result<Vec<u8>, ServerError> {
    let (sealed, ring, project, version) = fetch_sealed(server, keys, space, id, version, most).await?;
    let id = id.to_owned();
    tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let reader = std::io::BufReader::new(file_access::fs::File::open(&sealed.0).map_err(|error| error.to_string())?);
        let mut out = Vec::new();
        open_artifact(&*ring, &project, &id, version, reader, &mut out).map_err(|error| error.to_string())?;
        Ok(out)
    })
    .await
    .map_err(sealed_error)?
    .map_err(sealed_error)
}

#[cfg(test)]
pub(crate) mod mod_tests;
