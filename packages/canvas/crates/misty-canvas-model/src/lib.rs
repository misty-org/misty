// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 CasualOffice

//! Misty Canvas document model: Y.Doc layout helpers, `.mistycanvas` files and exports.

pub mod board;
pub mod canvas_file;
pub mod chart;
pub mod diagram_export;
pub mod diagram_import;
pub mod diff;
pub mod doc;
pub mod doc_icons;
pub mod docx;
pub mod export;
pub mod fonts;
pub mod formula;
pub mod html;
pub mod icon_clean;
pub mod icons;
pub mod import;
pub mod links;
pub mod object_diff;
pub mod patch;
pub mod pending;
pub mod restore;
pub mod search;
pub mod sync;
pub mod validate;

pub use canvas_file::{Error, write_canvas_file};
pub use doc::{doc_to_json, ensure_roots, new_doc};
pub use validate::{
    Issue, Report, validate, validate_blocks, validate_json,
};

/// Root names of the shared Y.Doc.
pub mod roots {
    pub const CONTENT: &str = "content";
    pub const META: &str = "meta";
    pub const DATABASES: &str = "databases";
    pub const BOARDS: &str = "boards";
    pub const COMMENTS: &str = "comments";
    pub const ASSETS: &str = "assets";
    /// docs/21 tier 0: who opened the file, `{id → {id, name, detail?, avatar?, lastSeen}}`.
    pub const PEOPLE: &str = "people";
    /// DGM-17: icons people added, written by the server only (`doc_icons`).
    pub const ICONS: &str = "icons";
    /// SHEET-02: Spreadsheet blocks, `{blockId → Y.Map {order, sheets, styles}}`.
    pub const SHEETS: &str = "sheets";
    pub const MAPS: [&str; 7] = [
        META,
        DATABASES,
        BOARDS,
        COMMENTS,
        ASSETS,
        PEOPLE,
        SHEETS,
    ];
}
