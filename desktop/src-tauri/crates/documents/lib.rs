//! Documents prepared for agents: Misty reads the file it was given, and the `misty-agents` worker
//! parses it from the bytes, so no document is ever parsed in Misty itself.

#[path = "src/headless_office.rs"]
pub mod headless_office;
pub mod page;
pub mod read;
pub mod worker;
use std::future::Future;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const MAX_AGENT_DOCUMENT_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

const PROTOCOL: u32 = 6;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedAgentDocument {
    pub document_id: String,
    pub display_name: String,
    pub mime_type: String,
    pub size_bytes: u64,
    pub sections: Vec<PreparedDocumentSection>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedDocumentSection {
    pub kind: String,
    pub locator: String,
    pub text: String,
}

#[derive(Deserialize)]
struct Response {
    #[serde(default)]
    document: Option<PreparedAgentDocument>,
    #[serde(default)]
    error: Option<String>,
}

fn named(path: &Path) -> Result<(String, String), String> {
    let display_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("Invalid document name.")?
        .to_owned();
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("txt")
        .to_ascii_lowercase();
    if extension.len() > 16 || !extension.bytes().all(|c| c.is_ascii_alphanumeric()) {
        return Err("Invalid document extension.".into());
    }
    Ok((display_name, extension))
}

fn request(path: &Path) -> Result<Vec<u8>, String> {
    let (display_name, extension) = named(path)?;
    let file = ::files::fs::File::open(path).map_err(|_| "Selected document is unavailable.")?;
    let metadata = file.metadata().map_err(|_| "Document unavailable.")?;
    if !metadata.is_file() {
        return Err("Choose a regular file.".into());
    }
    if metadata.len() > MAX_AGENT_DOCUMENT_BYTES {
        return Err("Input exceeds this operation's size limit.".into());
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_AGENT_DOCUMENT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not read selected document.")?;
    framed(&display_name, &extension, &bytes)
}

fn framed(display_name: &str, extension: &str, bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.len() as u64 > MAX_AGENT_DOCUMENT_BYTES {
        return Err("Input exceeds this operation's size limit.".into());
    }
    let header = serde_json::to_vec(&serde_json::json!({
        "protocol": PROTOCOL,
        "displayName": display_name,
        "extension": extension,
    }))
    .map_err(|_| "Could not describe the document.")?;
    let mut input = Vec::with_capacity(4 + header.len() + bytes.len());
    input.extend_from_slice(&(header.len() as u32).to_le_bytes());
    input.extend_from_slice(&header);
    input.extend_from_slice(bytes);
    Ok(input)
}

pub async fn prepare_document<F, Fut>(
    path: std::path::PathBuf,
    exchange: F,
) -> Result<PreparedAgentDocument, String>
where
    F: FnOnce(Vec<u8>) -> Fut,
    Fut: Future<Output = Result<Vec<u8>, String>>,
{
    let input = tokio::task::spawn_blocking(move || request(&path))
        .await
        .map_err(|_| "Document preparation stopped.".to_owned())??;
    answer(&exchange(input).await?)
}

/// What a document says, from bytes already read, for the search index.
pub async fn document_text<F, Fut>(
    name: &str,
    bytes: Vec<u8>,
    exchange: F,
) -> Result<String, String>
where
    F: FnOnce(Vec<u8>) -> Fut,
    Fut: Future<Output = Result<Vec<u8>, String>>,
{
    let (display_name, extension) = named(Path::new(name))?;
    let input = framed(&display_name, &extension, &bytes)?;
    drop(bytes);
    let document = answer(&exchange(input).await?)?;
    Ok(document
        .sections
        .into_iter()
        .map(|section| section.text)
        .collect::<Vec<_>>()
        .join("\n"))
}

fn answer(output: &[u8]) -> Result<PreparedAgentDocument, String> {
    let response: Response = serde_json::from_slice(output)
        .map_err(|_| "The document worker returned no document.".to_owned())?;
    match (response.document, response.error) {
        (Some(document), _) => Ok(document),
        (None, Some(error)) => Err(error),
        (None, None) => Err("The document worker returned no document.".to_owned()),
    }
}
