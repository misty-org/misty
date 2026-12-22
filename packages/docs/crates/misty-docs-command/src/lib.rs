// SPDX-License-Identifier: Apache-2.0

//! The lowerings behind the editor's commands, one module per family:
//!
//!   [`table`] and [`table_tools`], [`format`](mod@format) (character formatting), [`paragraph`], [`lists`],
//!   [`links`] (hyperlinks and
//!   bookmarks), [`fields`], [`objects`] (pictures and shapes), [`notes`],
//!   [`breaks`], [`sections`] (page setup and running content), [`charts`] and
//!   [`references`] (tables of contents, captions and cross-references, with
//!   what they need from layout supplied as [`references::LayoutFacts`]).
//!
//! Every lowering here is pure: it reads the document and returns operations.
//! Nothing in this crate applies an operation or builds a transaction; the
//! callers' one choke point does.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod breaks;
pub mod charts;
pub mod fields;
pub mod format;
pub mod links;
pub mod lists;
pub mod notes;
pub mod objects;
pub mod paragraph;
// Own line (anti-conflict): tables of contents, captions and cross-references.
pub mod references;
pub mod sections;
pub mod table;
// Own line (anti-conflict): style options, text and tables, split, cell shifts, text direction.
pub mod table_tools;
