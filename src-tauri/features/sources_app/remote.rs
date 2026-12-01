//! Agents' file tools on the places that aren't this computer's own folders, by their address:
//! `s3://bucket/folder/file`, `gdrive://…`, `webdav://nas.local/…`, `computer://Laptop/…`. An agent
//! reaches one only inside a folder the person lent it there, and only reads unless the grant lets
//! it change things; every decision is noted like any other agent file change. Cloud storage takes
//! conditional writes only (`expect.etag`, or nothing there yet) and a delete is a move to the
//! storage's `.trash/`. Another computer's files are read, never changed from here.
use std::path::Path;

use base64::Engine;
use serde_json::{json, Value};
use sources::{bytes, cloud::CloudProvider, Origin, Source, Sources};

use crate::files::agent_authorize::{self, AgentCaller, Entry};

pub(crate) fn is_remote(path: &str) -> bool {
    path.contains("://") && !path.starts_with("file://")
}

fn resolve(uri: &str) -> Result<(Source, String), String> {
    let sources = Sources::get().map_err(|error| error.to_string())?;
    let uri = uri.trim_end_matches('/');
    let found = sources
        .list()
        .map_err(|error| error.to_string())?
        .into_iter()
        .filter(|source| !matches!(source.origin, Origin::Local { .. }))
        .filter_map(|source| {
            let base = source.uri();
            let rest = if uri == base {
                Some(String::new())
            } else {
                uri.strip_prefix(&format!("{base}/")).map(str::to_owned)
            }?;
            Some((base.len(), source, rest))
        })
        .max_by_key(|(length, _, _)| *length);
    match found {
        Some((_, source, rest)) if !rest.split('/').any(|part| part == "..") => Ok((source, rest)),
        Some(_) => Err("Agents name paths without \"..\".".into()),
        None => Err("That address isn't a place Misty reaches. Add it in Files first.".into()),
    }
}

fn allowed(
    caller: &AgentCaller,
    uri: &str,
    write: bool,
    op: &str,
) -> Result<Option<String>, String> {
    let grants = crate::agents::file_grants::live_for(&caller.app, &caller.agent)?;
    let fitting = grants
        .iter()
        .filter(|grant| agent_authorize::inside(Path::new(uri), &grant.root))
        .find(|grant| !write || grant.caps.writes());
    let decided = match fitting {
        Some(grant) => Ok(Some(grant.id.clone())),
        None => Err(
            "That place isn't lent to you. The person lends it from Files with Lend to agent. Nothing was done."
                .to_owned(),
        ),
    };
    agent_authorize::record(
        caller,
        &Entry {
            grant: decided.as_ref().ok().and_then(|grant| grant.as_deref()),
            op,
            path: Path::new(uri),
            result: if decided.is_ok() { "ok" } else { "denied" },
            reason: decided.as_ref().err().map(String::as_str),
            content_hash: None,
            replaced: None,
            bytes: None,
        },
    )?;
    decided
}

fn shown(bytes: &[u8]) -> (String, &'static str) {
    if bytes.iter().take(8192).any(|byte| *byte == 0) || std::str::from_utf8(bytes).is_err() {
        (
            base64::engine::general_purpose::STANDARD.encode(bytes),
            "base64",
        )
    } else {
        (String::from_utf8_lossy(bytes).into_owned(), "utf8")
    }
}

pub(crate) fn call(name: &str, input: &Value) -> Result<Value, String> {
    let caller = agent_authorize::caller().ok_or("Only an agent's tools reach this.")?;
    let uri = input["path"]
        .as_str()
        .or_else(|| input["folder"].as_str())
        .map(str::trim)
        .ok_or("Say path.")?
        .to_owned();
    let write = matches!(name, "files.write" | "files.trash");
    allowed(&caller, &uri, write, name)?;
    let (source, path) = resolve(&uri)?;
    let sources = Sources::get().map_err(|error| error.to_string())?;
    let provider = bytes::provider_for(&source, &sources.dir().join("cache"))
        .map_err(|error| error.to_string())?;
    let input = input.clone();
    let name = name.to_owned();
    tauri::async_runtime::block_on(async move {
        match name.as_str() {
            "files.list" => {
                let items = provider
                    .list(&path)
                    .await
                    .map_err(|error| error.to_string())?;
                let entries: Vec<Value> = items
                    .into_iter()
                    .map(|item| {
                        json!({
                            "path": format!("{}/{}", source.uri(), item.path),
                            "name": item.name,
                            "folder": item.folder,
                            "size": item.size,
                            "etag": item.etag,
                        })
                    })
                    .collect();
                Ok(json!({ "path": uri, "entries": entries }))
            }
            "files.stat" | "files.info" => {
                let item = provider
                    .stat(&path)
                    .await
                    .map_err(|error| error.to_string())?;
                Ok(json!({
                    "path": uri, "kind": if item.folder { "folder" } else { "file" },
                    "size": item.size, "etag": item.etag,
                }))
            }
            "files.read" => {
                let offset = input["offset"].as_u64().unwrap_or(0);
                let length = input["length"]
                    .as_u64()
                    .or_else(|| input["maxBytes"].as_u64())
                    .unwrap_or(64 * 1024)
                    .clamp(1, 1024 * 1024);
                let item = provider
                    .stat(&path)
                    .await
                    .map_err(|error| error.to_string())?;
                let bytes = provider
                    .read_range(&path, offset, length)
                    .await
                    .map_err(|error| error.to_string())?;
                let next = offset + bytes.len() as u64;
                let (text, encoding) = shown(&bytes);
                Ok(json!({
                    "path": uri, "text": text, "encoding": encoding, "offset": offset,
                    "nextOffset": if next >= item.size { Value::Null } else { json!(next) },
                    "eof": next >= item.size, "size": item.size, "etag": item.etag,
                }))
            }
            "files.write" => {
                let Origin::Cloud { .. } = &source.origin else {
                    return Err("Files on another computer are read from here, not changed.".into());
                };
                let cloud =
                    CloudProvider::for_source(&source).map_err(|error| error.to_string())?;
                let content = input["content"].as_str().ok_or("Say content.")?;
                let bytes = if input["encoding"].as_str() == Some("base64") {
                    base64::engine::general_purpose::STANDARD
                        .decode(content)
                        .map_err(|error| format!("That content isn't base64: {error}"))?
                } else {
                    content.as_bytes().to_vec()
                };
                let etag = input["expect"]["etag"].as_str();
                let written = cloud
                    .write_if(&path, bytes, etag)
                    .await
                    .map_err(|error| error.to_string())?;
                agent_authorize::record(
                    &caller,
                    &Entry {
                        grant: None,
                        op: "files.write",
                        path: Path::new(&uri),
                        result: "ok",
                        reason: None,
                        content_hash: written.etag.as_deref(),
                        replaced: None,
                        bytes: Some(written.size),
                    },
                )?;
                let _ = sources::index::index_now(&source);
                Ok(json!({ "path": uri, "size": written.size, "etag": written.etag }))
            }
            "files.trash" => {
                let Origin::Cloud { .. } = &source.origin else {
                    return Err("Files on another computer are read from here, not changed.".into());
                };
                let cloud =
                    CloudProvider::for_source(&source).map_err(|error| error.to_string())?;
                let held = cloud
                    .trash(&path)
                    .await
                    .map_err(|error| error.to_string())?;
                let _ = sources::index::index_now(&source);
                Ok(json!({ "trashed": uri, "heldAt": format!("{}/{held}", source.uri()) }))
            }
            "files.transcript" => {
                let name = sources::store::name_of(&path).to_owned();
                if !sources::media::speaks(&name) {
                    return Err("Only videos and recordings say anything to transcribe.".into());
                }
                let phrases = match super::transcribe::kept(&source.id, &path)? {
                    Some(phrases) => phrases,
                    None => super::transcribe::hear(&source, &path, &name).await?,
                };
                Ok(super::transcribe::as_json(&uri, &phrases))
            }
            other => Err(format!("{other} works on this computer's own files only.")),
        }
    })
}

#[cfg(test)]
#[path = "remote_tests.rs"]
mod tests;
