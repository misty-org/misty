// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

//! OpenCanvas document model: Y.Doc layout helpers, `.ocanvas` files and exports.

#[cfg(feature = "yrs")]
pub mod automation;
pub mod board;
pub mod chart;
pub mod diagram_export;
pub mod diagram_import;
#[cfg(feature = "yrs")]
pub mod diff;
#[cfg(feature = "yrs")]
pub mod doc;
#[cfg(feature = "yrs")]
pub mod doc_icons;
pub mod docx;
pub mod export;
pub mod ext;
pub mod fonts;
pub mod formula;
#[cfg(feature = "yrs")]
pub mod history;
pub mod html;
pub mod icon_clean;
pub mod icons;
#[cfg(feature = "yrs")]
pub mod import;
#[cfg(feature = "yrs")]
pub mod links;
pub mod live;
#[cfg(feature = "yrs")]
pub mod ocanvas;
#[cfg(feature = "yrs")]
pub mod parts;
#[cfg(feature = "yrs")]
pub mod patch;
#[cfg(feature = "yrs")]
pub mod pending;
#[cfg(feature = "yrs")]
pub mod people;
#[cfg(feature = "yrs")]
pub mod preview;
#[cfg(feature = "yrs")]
pub mod restore;
#[cfg(feature = "yrs")]
pub mod search;
#[cfg(feature = "yrs")]
pub mod sync;
#[cfg(feature = "yrs")]
pub mod templates;
#[cfg(feature = "yrs")]
pub mod validate;

#[cfg(feature = "yrs")]
pub use doc::{doc_to_json, ensure_roots, is_empty, new_doc};
#[cfg(feature = "yrs")]
pub use ocanvas::{CommitInfo, Error, read_ocanvas, write_ocanvas};
#[cfg(feature = "yrs")]
pub use validate::{
    Issue, Report, validate, validate_blocks, validate_blocks_with, validate_json,
    validate_json_with,
};

#[cfg(not(feature = "yrs"))]
pub mod doc_icons {
    pub fn data_url(_v: &serde_json::Value) -> Option<String> {
        None
    }
}

#[cfg(not(feature = "yrs"))]
pub mod patch {
    pub const BLOCK_ID: &str = "blockId";
}

#[cfg(not(feature = "yrs"))]
pub mod import {
    pub fn markdown_to_json(md: &str) -> serde_json::Value {
        serde_json::json!({
            "type": "doc",
            "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": md }] }]
        })
    }
}

#[cfg(not(feature = "yrs"))]
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("render error: {0}")]
    Render(String),
    #[error("{0}")]
    Other(String),
}

/// Root names of the shared Y.Doc (docs/15 §4).
pub mod roots {
    pub const CONTENT: &str = "content";
    pub const META: &str = "meta";
    pub const DATABASES: &str = "databases";
    pub const BOARDS: &str = "boards";
    pub const COMMENTS: &str = "comments";
    pub const ASSETS: &str = "assets";
    /// docs/21 tier 0: who opened the file, `{id → {id, name, detail?, avatar?, lastSeen}}`.
    pub const PEOPLE: &str = "people";
    /// DGM-17 (ADR-057): icons people added, written by the server only (`doc_icons`).
    pub const ICONS: &str = "icons";
    /// BSDK-02 (ADR-040): SDK block data, `{dataId → Y.Map}` with one key per field.
    pub const EXT: &str = "ext";
    /// AUTO-01 (ADR-067): automation rules, `{ruleId → Y.Map}` with one key per rule field.
    pub const AUTOMATIONS: &str = "automations";
    /// SHEET-02 (ADR-080): Spreadsheet blocks, `{blockId → Y.Map {order, sheets, styles}}`.
    pub const SHEETS: &str = "sheets";
    pub const MAPS: [&str; 9] = [
        META,
        DATABASES,
        BOARDS,
        COMMENTS,
        ASSETS,
        PEOPLE,
        EXT,
        AUTOMATIONS,
        SHEETS,
    ];
}
