// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

//! `.ocanvas` zip: `manifest.json`, `document.json`, `ydoc.bin` (docs/04 §2.3).

use std::io::{Cursor, Read, Write};

use serde::Serialize;
use serde_json::{Value, json};
use yrs::updates::decoder::Decode;
use yrs::{Doc, ReadTxn, StateVector, Transact, Update};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::doc::doc_to_json;

pub const FORMAT_VERSION: u32 = 1;
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a valid .ocanvas zip: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("archive rejected: {0}")]
    Limit(&'static str),
    #[error("archive has neither ydoc.bin nor document.json")]
    Empty,
    #[error("ydoc.bin could not be applied")]
    BadUpdate,
    #[error("render failed: {0}")]
    Render(String),
    /// The document breaks the block schema (MOD-01): `path: message` of the first error.
    #[error("document does not match the block schema at {0}")]
    Invalid(String),
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitInfo {
    pub id: String,
    pub authors: Vec<String>,
    /// RFC 3339 timestamp.
    pub at: String,
    /// What this save is (docs/30 §2 c2, ADR-051): `auto`, `named` or `restore`.
    pub kind: CommitKind,
    /// The version's name (named and restore saves), at most 120 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Restore saves: the version that was restored.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restored_from: Option<String>,
}

/// The kind of a save (manifest `commit.kind`, docs/30 §4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CommitKind {
    #[default]
    Auto,
    Named,
    Restore,
}

impl CommitKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Named => "named",
            Self::Restore => "restore",
        }
    }
    /// Unknown or missing kinds read as `auto`.
    pub fn parse(s: Option<&str>) -> Self {
        match s {
            Some("named") => Self::Named,
            Some("restore") => Self::Restore,
            _ => Self::Auto,
        }
    }
}

pub fn encode_state(doc: &Doc) -> Vec<u8> {
    doc.transact()
        .encode_state_as_update_v1(&StateVector::default())
}

pub fn write_canvas_file(doc: &Doc, commit: &CommitInfo) -> Result<Vec<u8>, Error> {
    write_canvas_file_with(doc, commit, None)
}

/// Like [`write_canvas_file`], with in-file history (ADR-055) as `history/` entries.
pub fn write_canvas_file_with(
    doc: &Doc,
    commit: &CommitInfo,
    history: Option<&crate::history::FileHistory>,
) -> Result<Vec<u8>, Error> {
    write_canvas_file_opts(doc, commit, history, crate::search::Options::default())
}

/// Like [`write_canvas_file_with`], with the `search.json` options (SRCH-02, ADR-065).
pub fn write_canvas_file_opts(
    doc: &Doc,
    commit: &CommitInfo,
    history: Option<&crate::history::FileHistory>,
    search: crate::search::Options,
) -> Result<Vec<u8>, Error> {
    write_canvas_file_doc(doc, commit, history, search).map(|(b, _)| b)
}

/// Like [`write_canvas_file_opts`], also giving back the `document.json` it wrote, so a caller
/// that needs it (the link index, LINK-02) does not encode the document twice.
pub fn write_canvas_file_doc(
    doc: &Doc,
    commit: &CommitInfo,
    history: Option<&crate::history::FileHistory>,
    search: crate::search::Options,
) -> Result<(Vec<u8>, Value), Error> {
    let document = doc_to_json(doc);
    let title = document["meta"]["title"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let mut manifest = json!({
        "format": "misty-canvas",
        "version": FORMAT_VERSION,
        "schemaVersion": SCHEMA_VERSION,
        "createdWith": concat!("misty-canvas/", env!("CARGO_PKG_VERSION")),
        "title": title,
        "commit": commit,
    });
    // BSDK-02 (ADR-042): the SDK block types and data versions the document uses; additive,
    // format version 1 unchanged.
    let blocks = crate::ext::requires(&document);
    if !blocks.is_empty() {
        manifest["requires"] = json!({ "blocks": blocks });
    }
    // FTY-02 (docs/05 §2f): a typed file says so, so it reopens the same way in any host.
    let ftype = document["meta"]["app"]
        .as_str()
        .filter(|t| matches!(*t, "spreadsheet" | "whiteboard" | "database"));
    if let Some(t) = ftype {
        manifest["type"] = json!(t);
    }
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("manifest.json", deflate)?;
    zip.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
    zip.start_file("document.json", deflate)?;
    zip.write_all(&serde_json::to_vec(&document)?)?;
    zip.start_file(
        "ydoc.bin",
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
    )?;
    zip.write_all(&encode_state(doc))?;
    // SRCH-02 (ADR-065): the plain-text projection the host indexes; additive to format 1
    // (older readers skip the entry). Never read back: every save writes it afresh.
    zip.start_file(crate::search::ENTRY, deflate)?;
    let mut sj = crate::search::search_json(&document, search);
    if let Some(t) = ftype {
        sj["type"] = json!(t);
    }
    zip.write_all(&serde_json::to_vec(&sj)?)?;
    if let Some(h) = history.filter(|h| !h.entries.is_empty()) {
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, bytes) in h.to_files() {
            let opts = if name == crate::history::INDEX {
                deflate
            } else {
                stored
            };
            zip.start_file(name, opts)?;
            zip.write_all(&bytes)?;
        }
    }
    Ok((zip.finish()?.into_inner(), document))
}

/// Applies a Yjs update, v1 or v2. A v2 update starts with a 0 feature byte, which a v1
/// decoder reads as "no structs" and so silently yields an empty update: those bytes are
/// tried as v2 first (a v1 update holding only deletions falls back to v1).
pub fn apply_update_bytes(doc: &Doc, bytes: &[u8]) -> Result<(), Error> {
    let update = if bytes.first() == Some(&0) && bytes.len() > 2 {
        Update::decode_v2(bytes).or_else(|_| Update::decode_v1(bytes))
    } else {
        Update::decode_v1(bytes).or_else(|_| Update::decode_v2(bytes))
    }
    .map_err(|_| Error::BadUpdate)?;
    crate::sync::apply_update(&mut doc.transact_mut(), update).map_err(|_| Error::BadUpdate)
}
