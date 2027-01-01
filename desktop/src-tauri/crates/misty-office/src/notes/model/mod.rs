// SPDX-License-Identifier: Apache-2.0

pub mod board;
pub mod canvas_file;
pub mod chart;
pub mod diagram_export;
pub mod diagram_import;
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
pub mod page;
pub mod patch;
pub mod pending;
pub mod sync;
pub mod validate;

pub use canvas_file::Error;
pub use doc::{doc_to_json, ensure_roots, new_doc};
pub use validate::{Issue, Report, validate, validate_blocks, validate_json};

pub mod roots {
    pub const CONTENT: &str = "content";
    pub const META: &str = "meta";
    pub const DATABASES: &str = "databases";
    pub const BOARDS: &str = "boards";
    pub const COMMENTS: &str = "comments";
    pub const ASSETS: &str = "assets";
    pub const PEOPLE: &str = "people";
    pub const ICONS: &str = "icons";
    pub const SHEETS: &str = "sheets";
    pub const MAPS: [&str; 7] = [META, DATABASES, BOARDS, COMMENTS, ASSETS, PEOPLE, SHEETS];
}
