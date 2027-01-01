pub(crate) mod canvas_model;
pub(crate) mod canvas_server;
pub(crate) mod commands;
pub(crate) mod disk_sync;
pub(crate) mod docs_engine;
pub(crate) mod guard;
pub(crate) mod media;
pub(crate) mod media_protocol;
pub(crate) mod outputs;
pub(crate) mod sheets_engine;
pub(crate) mod slides_engine;
pub(crate) mod tools;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::server_api::{segment, Server, ServerError};

const PAGE: usize = 200;
const MOST_PAGES: usize = 50;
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
    pub path: String,
    pub created_by: String,
    pub updated_by: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(flatten)]
    pub kept: Kept,
}

/// Where something is in the Library, and who can see it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Kept {
    pub notebook: bool,
    pub notebook_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub parent_artifact_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub doc_type: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub task_id: String,
    /// The page a file was put inside. It is as private as that page.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub page_id: String,
    pub icon: String,
    pub position: f64,
    /// Its own switch. In a notebook, "on" means it follows the notebook.
    pub shared: bool,
    /// Everyone in the Space can open it.
    pub open: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trashed_at: Option<String>,
}

/// Where something new goes. Left out, it is loose and private.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Place {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub notebook: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub notebook_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub parent_artifact_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub doc_type: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub task_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub thread_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub page_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared: Option<bool>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<f64>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub actor_kind: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub actor_agent_label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub actor_conversation_id: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub(crate) struct Wire {
    pub id: String,
    #[serde(default)]
    pub space_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub mime: String,
    #[serde(default)]
    pub path: String,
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
    #[serde(flatten)]
    pub kept: Kept,
}

#[derive(Default)]
pub(crate) struct Filter<'a> {
    pub agent_id: Option<&'a str>,
    pub thread_id: Option<&'a str>,
    /// What is in Trash instead of what isn't.
    pub trash: bool,
}

#[derive(Deserialize)]
struct Page {
    #[serde(default)]
    artifacts: Vec<Wire>,
    #[serde(default)]
    next_cursor: Option<String>,
}

pub(crate) struct Tags<'a> {
    pub path: &'a str,
    pub place: Place,
}

#[derive(Clone)]
pub(crate) enum Source {
    File(PathBuf),
    Bytes(Arc<Vec<u8>>),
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
        Some("json" | "page" | "notebook" | "canvas") => "application/json",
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
    let mut reader = misty_core::files::fs::File::open(file)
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

pub(crate) fn open_wire(wire: Wire) -> Result<Artifact, String> {
    if !good_name(&wire.name) {
        return Err("The artifact's name is damaged.".into());
    }
    let mime = if wire.mime.is_empty() {
        mime_of(&wire.name).to_owned()
    } else {
        wire.mime
    };
    Ok(Artifact {
        size: wire.size,
        id: wire.id,
        space_id: wire.space_id,
        name: wire.name,
        mime,
        current_version: wire.current_version,
        last_version: wire.last_version,
        version_count: wire.version_count,
        agent_id: wire.agent_id,
        thread_id: wire.thread_id,
        path: wire.path,
        created_by: wire.created_by,
        updated_by: wire.updated_by,
        created_at: wire.created_at,
        updated_at: wire.updated_at,
        kept: wire.kept,
    })
}

fn damaged(message: impl std::fmt::Display) -> ServerError {
    ServerError {
        status: 0,
        code: "damaged".into(),
        message: message.to_string(),
    }
}

pub(crate) fn good_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= MAX_NAME_BYTES
        && name != "."
        && name != ".."
        && !name
            .chars()
            .any(|c| c == '/' || c == '\\' || c.is_control())
}

pub(crate) struct Scratch(pub(crate) PathBuf);

impl Scratch {
    pub(crate) fn new() -> Result<Self, String> {
        let dir = crate::server_api::data_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("artifact-transfers");
        misty_core::files::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        Ok(Self(
            dir.join(format!("{}.part", uuid::Uuid::new_v4().simple())),
        ))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = misty_core::files::fs::remove_file(&self.0);
    }
}

enum Staged {
    Given(PathBuf),
    Written(Scratch),
}

impl Staged {
    fn path(&self) -> &Path {
        match self {
            Self::Given(path) => path,
            Self::Written(scratch) => &scratch.0,
        }
    }
}

async fn staged(source: &Source) -> Result<Staged, String> {
    match source {
        Source::File(path) => Ok(Staged::Given(path.clone())),
        Source::Bytes(bytes) => {
            let scratch = Scratch::new()?;
            let (to, bytes) = (scratch.0.clone(), bytes.clone());
            tokio::task::spawn_blocking(move || {
                misty_core::files::fs::write(&to, bytes.as_slice())
            })
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| format!("Misty couldn't keep the file to upload: {error}"))?;
            Ok(Staged::Written(scratch))
        }
    }
}

async fn get_wire(server: &Server, space: &str, id: &str) -> Result<Wire, ServerError> {
    server
        .json(Method::GET, &artifact_path(space, id, ""), None)
        .await
}

async fn list_wires(
    server: &Server,
    space: &str,
    filter: &Filter<'_>,
) -> Result<Vec<Wire>, ServerError> {
    let mut found = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MOST_PAGES {
        let query = {
            let mut query = url::form_urlencoded::Serializer::new(String::new());
            query.append_pair("limit", &PAGE.to_string());
            for (key, value) in [
                ("agent_id", filter.agent_id),
                ("thread_id", filter.thread_id),
            ] {
                if let Some(value) = value.filter(|value| !value.is_empty()) {
                    query.append_pair(key, value);
                }
            }
            if filter.trash {
                query.append_pair("trash", "1");
            }
            if let Some(cursor) = &cursor {
                query.append_pair("cursor", cursor);
            }
            query.finish()
        };
        let page: Page = server
            .json(
                Method::GET,
                &format!("{}?{query}", space_path(space, "")),
                None,
            )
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
    space: &str,
    filter: &Filter<'_>,
) -> Result<Vec<Artifact>, ServerError> {
    Ok(list_wires(server, space, filter)
        .await?
        .into_iter()
        .filter_map(|wire| open_wire(wire).ok())
        .collect())
}

pub(crate) async fn get(server: &Server, space: &str, id: &str) -> Result<Artifact, ServerError> {
    let wire = get_wire(server, space, id).await?;
    open_wire(wire).map_err(damaged)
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

pub(crate) async fn create(
    server: &Server,
    space: &str,
    source: &Source,
    name: &str,
    mime: &str,
    tags: &Tags<'_>,
) -> Result<Artifact, String> {
    if !good_name(name) {
        return Err("That name can't be used for an artifact.".into());
    }
    let id = new_id();
    let mime = if mime.is_empty() {
        mime_of(name).to_owned()
    } else {
        mime.to_owned()
    };
    let file = staged(source).await?;
    let upload_id = upload(server, space, file.path()).await?;
    let mut body = json!(tags.place);
    body["id"] = json!(id);
    body["name"] = json!(name);
    body["mime"] = json!(mime);
    body["path"] = json!(tags.path);
    body["upload_id"] = json!(upload_id);
    let wire: Wire = server
        .json(Method::POST, &space_path(space, ""), Some(body))
        .await?;
    open_wire(wire)
}

pub(crate) async fn add_version(
    server: &Server,
    space: &str,
    id: &str,
    source: &Source,
    base_version: Option<u64>,
) -> Result<Artifact, String> {
    add_version_with_actor(server, space, id, source, base_version, None, None, None).await
}

pub(crate) async fn add_version_with_actor(
    server: &Server,
    space: &str,
    id: &str,
    source: &Source,
    base_version: Option<u64>,
    actor_kind: Option<&str>,
    actor_agent_label: Option<&str>,
    actor_conversation_id: Option<&str>,
) -> Result<Artifact, String> {
    let file = staged(source).await?;
    let base = match base_version.filter(|version| *version > 0) {
        Some(expected) => expected,
        None => {
            let wire = get_wire(server, space, id).await?;
            wire.last_version.max(wire.current_version)
        }
    };
    let upload_id = upload(server, space, file.path()).await?;
    let version = base + 1;
    let mut body = json!({ "upload_id": upload_id, "version": version });
    if let Some(kind) = actor_kind.filter(|s| !s.is_empty()) {
        body["actor_kind"] = json!(kind);
    }
    if let Some(label) = actor_agent_label.filter(|s| !s.is_empty()) {
        body["actor_agent_label"] = json!(label);
    }
    if let Some(conv) = actor_conversation_id.filter(|s| !s.is_empty()) {
        body["actor_conversation_id"] = json!(conv);
    }
    match server
        .json::<Wire>(
            Method::POST,
            &artifact_path(space, id, "/versions"),
            Some(body),
        )
        .await
    {
        Ok(wire) => open_wire(wire),
        Err(error) if error.status == 409 && error.code == "version_conflict" => Err(
            "Version conflict: this artifact changed since you read it. Fetch the latest version before saving again."
                .into(),
        ),
        Err(error) => Err(error.into()),
    }
}

pub(crate) async fn rename(
    server: &Server,
    space: &str,
    id: &str,
    name: &str,
) -> Result<Artifact, String> {
    let name = name.trim();
    if !good_name(name) {
        return Err("That name can't be used for an artifact.".into());
    }
    let wire: Wire = server
        .json(
            Method::PATCH,
            &artifact_path(space, id, ""),
            Some(json!({ "name": name })),
        )
        .await?;
    open_wire(wire)
}

fn content_path(space: &str, id: &str, version: Option<u64>) -> String {
    match version.filter(|version| *version > 0) {
        Some(version) => artifact_path(space, id, &format!("/content?version={version}")),
        None => artifact_path(space, id, "/content"),
    }
}

pub(crate) async fn download(
    server: &Server,
    space: &str,
    id: &str,
    version: Option<u64>,
    to: &Path,
    most: u64,
) -> Result<u64, ServerError> {
    server
        .download(&content_path(space, id, version), to, most)
        .await
}

pub(crate) async fn content(
    server: &Server,
    space: &str,
    id: &str,
    version: Option<u64>,
    most: u64,
) -> Result<Vec<u8>, ServerError> {
    let most = usize::try_from(most).unwrap_or(usize::MAX);
    server
        .get_bytes(&content_path(space, id, version), most)
        .await
}

#[cfg(test)]
pub(crate) mod mod_tests;
