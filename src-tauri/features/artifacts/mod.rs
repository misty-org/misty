pub(crate) mod tools;

use std::io::Read;
use std::path::Path;

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::server_api::{Server, ServerError};

const PAGE: usize = 200;
const MOST_PAGES: usize = 50;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(crate) struct Artifact {
    pub id: String,
    #[serde(default)]
    pub space_id: String,
    pub name: String,
    #[serde(default)]
    pub mime: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub current_version: u64,
    #[serde(default)]
    pub version_count: u64,
    #[serde(default)]
    pub agent_id: String,
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub created_by: String,
    #[serde(default)]
    pub updated_by: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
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
    artifacts: Vec<Artifact>,
    #[serde(default)]
    next_cursor: Option<String>,
}

pub(crate) struct Tags<'a> {
    pub agent_id: &'a str,
    pub thread_id: &'a str,
    pub project_id: &'a str,
    pub path: &'a str,
}

fn segment(text: &str) -> String {
    percent_encoding::utf8_percent_encode(text, percent_encoding::NON_ALPHANUMERIC).to_string()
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

pub(crate) async fn list(
    server: &Server,
    space: &str,
    filter: &Filter<'_>,
) -> Result<Vec<Artifact>, ServerError> {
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

pub(crate) async fn get(server: &Server, space: &str, id: &str) -> Result<Artifact, ServerError> {
    server
        .json(Method::GET, &artifact_path(space, id, ""), None)
        .await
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
    file: &Path,
    name: &str,
    tags: &Tags<'_>,
) -> Result<Artifact, String> {
    let upload_id = upload(server, space, file).await?;
    let mut body = json!({
        "id": new_id(),
        "name": name,
        "mime": mime_of(name),
        "upload_id": upload_id,
    });
    for (key, value) in [
        ("agent_id", tags.agent_id),
        ("thread_id", tags.thread_id),
        ("project_id", tags.project_id),
        ("path", tags.path),
    ] {
        if !value.is_empty() {
            body[key] = json!(value);
        }
    }
    Ok(server
        .json(Method::POST, &space_path(space, ""), Some(body))
        .await?)
}

pub(crate) async fn add_version(
    server: &Server,
    space: &str,
    id: &str,
    file: &Path,
    agent_id: &str,
    thread_id: &str,
) -> Result<Artifact, String> {
    let upload_id = upload(server, space, file).await?;
    let mut body = json!({ "upload_id": upload_id });
    if !agent_id.is_empty() {
        body["agent_id"] = json!(agent_id);
    }
    if !thread_id.is_empty() {
        body["thread_id"] = json!(thread_id);
    }
    Ok(server
        .json(
            Method::POST,
            &artifact_path(space, id, "/versions"),
            Some(body),
        )
        .await?)
}

pub(crate) async fn restore(
    server: &Server,
    space: &str,
    id: &str,
    version: u64,
) -> Result<Artifact, ServerError> {
    server
        .json(
            Method::POST,
            &artifact_path(space, id, &format!("/versions/{version}/restore")),
            None,
        )
        .await
}

pub(crate) async fn download(
    server: &Server,
    space: &str,
    id: &str,
    version: Option<u64>,
    to: &Path,
    most: u64,
) -> Result<u64, ServerError> {
    let query = version.map_or(String::new(), |version| format!("?version={version}"));
    server
        .download(&artifact_path(space, id, &format!("/content{query}")), to, most)
        .await
}

#[cfg(test)]
mod mod_tests;
