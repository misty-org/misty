// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

//! `.mistycanvas` zip: `manifest.json`, `document.json`, `ydoc.bin`.

use std::io::{Cursor, Write};

use serde_json::json;
use yrs::updates::decoder::Decode;
use yrs::{Doc, ReadTxn, StateVector, Transact, Update};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::doc::doc_to_json;

pub const FORMAT_VERSION: u32 = 1;
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a valid .mistycanvas zip: {0}")]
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

pub fn encode_state(doc: &Doc) -> Vec<u8> {
    doc.transact()
        .encode_state_as_update_v1(&StateVector::default())
}

pub fn write_canvas_file(doc: &Doc) -> Result<Vec<u8>, Error> {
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
    });
    // FTY-02: a typed file says so, so it reopens the same way in any host.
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
    // SRCH-02: the plain-text projection the host indexes; additive to format 1
    // (older readers skip the entry). Never read back: every save writes it afresh.
    zip.start_file(crate::search::ENTRY, deflate)?;
    let mut sj = crate::search::search_json(&document, crate::search::Options::default());
    if let Some(t) = ftype {
        sj["type"] = json!(t);
    }
    zip.write_all(&serde_json::to_vec(&sj)?)?;
    Ok(zip.finish()?.into_inner())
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
