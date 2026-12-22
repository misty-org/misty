// SPDX-License-Identifier: Apache-2.0

//! The **Phase-0 schema-v0** transaction engine, exactly as `24-TRANSACTION-SEMANTICS.md`
//! specifies it, quarantined behind this module name (doc 147 §6, ADR-043).
//!
//! # Why this is not the live path
//!
//! Everything here operates on [`misty_docs_model::Document`] — schema v0: paragraphs of
//! marked text runs, with no tables, sections, objects, notes, fields or styles. No product
//! surface opens, renders, edits or saves that model. The document the editor works on is
//! `misty_docs_model::v1::Document`, and its envelope is this crate's **root** module, over
//! the one live operation vocabulary (`misty_docs_edit::Operation`).
//!
//! Three differences follow from that, and none of them is a bug in either half:
//!
//! 1. **Positions here are extended-grapheme offsets**; the live op set is UTF-8
//!    byte-addressed, in the same anchor space as hit-testing (`58` §3, `59`). ADR-043
//!    records the reversal and why.
//! 2. **Application here clones the document and revalidates the whole model per
//!    transaction** (`24`'s atomic pipeline, steps 2 and 5). That is O(document) and is
//!    affordable only because this path is not a keystroke path. The live envelope does
//!    neither — see `107` §4 B1.
//! 3. **Five operations, not 55.** This vocabulary is frozen. New editing capability is
//!    added to `misty-docs-edit`, never here.
//!
//! Reached only from `misty-docs-sdk` and `misty-docs-selection::TextSelection`, whose public
//! APIs are shaped by the v0 model. Both are retired together with this module when `126`'s
//! v1 SDK lands; until then the module name is what keeps the remaining work greppable.

use std::error::Error;

use unicode_segmentation::UnicodeSegmentation;

pub use crate::{RevisionId, TransactionId};
