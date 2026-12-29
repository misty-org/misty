use std::io::{Cursor, Read};
#[cfg(test)]
use std::{
    fs,
    path::{Path, PathBuf},
};

use calamine::{open_workbook_auto_from_rs, Reader};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zip::ZipArchive;

use crate::documents::worker::{APIError, APIResult};

mod office;
mod tables;
use office::{prepare_docx_sections, prepare_zip_sections};
use tables::{prepare_csv_sections, prepare_spreadsheet_sections};

pub const MAX_AGENT_DOCUMENT_BYTES: u64 = 50 * 1024 * 1024;
pub const MAX_AGENT_DOCUMENT_PAGES: usize = 200;
const MAX_AGENT_DOCUMENT_TEXT_BYTES: usize = 384 * 1024;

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

pub fn prepare_document(
    bytes: &[u8],
    extension: &str,
    display_name: &str,
) -> APIResult<PreparedAgentDocument> {
    if bytes.len() as u64 > MAX_AGENT_DOCUMENT_BYTES {
        return Err(APIError::Message(format!(
            "Document exceeds the {} MiB agent limit.",
            MAX_AGENT_DOCUMENT_BYTES / (1024 * 1024)
        )));
    }
    let extension = extension.to_ascii_lowercase();
    let mime_type = document_mime(&extension).to_owned();
    let (mut sections, mut truncated) = match extension.as_str() {
        "pdf" => prepare_pdf(bytes)?,
        "docx" => prepare_docx_sections(bytes)?,
        "pptx" => prepare_zip_sections(bytes, "slide")?,
        "xlsx" | "ods" => prepare_spreadsheet_sections(bytes)?,
        "csv" => prepare_csv_sections(bytes)?,
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "tif" | "tiff" => {
            return Err(APIError::Message(
                "unsupported_content: image files do not contain supported native text".to_owned(),
            ))
        }
        _ => prepare_text_sections(bytes)?,
    };
    truncated |= cap_document_text(&mut sections);
    Ok(PreparedAgentDocument {
        document_id: format!("document_{}", Uuid::new_v4().simple()),
        display_name: display_name.to_owned(),
        mime_type,
        size_bytes: bytes.len() as u64,
        sections,
        truncated,
    })
}

#[cfg(test)]
pub(crate) fn prepare_document_sync(path_value: &str) -> APIResult<PreparedAgentDocument> {
    let path = Path::new(path_value);
    let bytes = fs::read(path)
        .map_err(|error| APIError::Message(format!("Could not read document: {error}")))?;
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("document");
    prepare_document(&bytes, extension, name)
}

fn prepare_pdf(bytes: &[u8]) -> APIResult<(Vec<PreparedDocumentSection>, bool)> {
    let pages = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(bytes))
        .map_err(|_| APIError::Message("PDF page extraction failed safely.".to_owned()))?
        .map_err(|error| APIError::Message(format!("Could not extract PDF pages: {error}")))?;
    let truncated = pages.len() > MAX_AGENT_DOCUMENT_PAGES;
    let mut sections = Vec::with_capacity(pages.len().min(MAX_AGENT_DOCUMENT_PAGES));
    for (index, page_text) in pages.into_iter().take(MAX_AGENT_DOCUMENT_PAGES).enumerate() {
        let normalized = normalize_extracted_text(&page_text);
        sections.push(PreparedDocumentSection {
            kind: "page".to_owned(),
            locator: (index + 1).to_string(),
            text: normalized,
        });
    }
    if sections
        .iter()
        .all(|section| section.text.trim().is_empty())
    {
        return Err(APIError::Message(
            "unsupported_content: PDF contains no embedded text".to_owned(),
        ));
    }
    Ok((sections, truncated))
}

fn prepare_text_sections(bytes: &[u8]) -> APIResult<(Vec<PreparedDocumentSection>, bool)> {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().collect();
    let mut sections = Vec::new();
    for (chunk_index, chunk) in lines.chunks(500).take(MAX_AGENT_DOCUMENT_PAGES).enumerate() {
        let start = chunk_index * 500 + 1;
        let end = start + chunk.len().saturating_sub(1);
        sections.push(PreparedDocumentSection {
            kind: "lines".to_owned(),
            locator: format!("{start}-{end}"),
            text: chunk.join("\n"),
        });
    }
    if sections.is_empty() {
        sections.push(PreparedDocumentSection {
            kind: "section".to_owned(),
            locator: "1".to_owned(),
            text: String::new(),
        });
    }
    Ok((sections, lines.len() > 500 * MAX_AGENT_DOCUMENT_PAGES))
}

fn cap_document_text(sections: &mut [PreparedDocumentSection]) -> bool {
    let mut remaining = MAX_AGENT_DOCUMENT_TEXT_BYTES;
    let mut truncated = false;
    for section in sections {
        if section.text.len() <= remaining {
            remaining -= section.text.len();
            continue;
        }
        section.text = truncate_utf8(&section.text, remaining);
        remaining = 0;
        truncated = true;
    }
    truncated
}

fn truncate_utf8(value: &str, limit: usize) -> String {
    if value.len() <= limit {
        return value.to_owned();
    }
    let mut end = limit.min(value.len());
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    value[..end].to_owned()
}

fn normalize_extracted_text(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_owned()
}

fn strip_xml(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut in_tag = false;
    for character in value.chars() {
        match character {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                output.push(' ');
            }
            _ if !in_tag => output.push(character),
            _ => {}
        }
    }
    output
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn natural_entry_number(value: &str) -> u64 {
    value
        .chars()
        .filter(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .unwrap_or(u64::MAX)
}

fn document_mime(extension: &str) -> &'static str {
    match extension {
        "pdf" => "application/pdf",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "csv" => "text/csv",
        "md" => "text/markdown",
        "txt" => "text/plain",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod conversions;
