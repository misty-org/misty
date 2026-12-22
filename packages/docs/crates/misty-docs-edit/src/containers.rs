//! This crate's arming of the inline container set (`docs/109` HF-212).
//!
//! # The declaration is not here any more, and that is the fix
//!
//! An inline can contain other inlines, or block content of its own. The complete
//! container set is **six**: `Hyperlink`, `Field`, `Revision`, `Sdt` (inline in
//! inline) and `TextBox`, `Group` (block in inline). Written out ad hoc, each walk
//! implemented three or four of the six and stopped behind a `_ =>` arm — and the
//! matrix over this crate's `lib.rs` said so. Every walk decided the set for
//! itself, silently, which is why one defect kept arriving in a new place: HF-191,
//! HF-194/195, HF-196, HF-209. Four in one day, all the same shape.
//!
//! This module held the declaration when it was first closed, and its own header
//! reported the remaining defect as a row: `misty-docs-wasm` had closed the same
//! class with its own copy of the same six-arm match, so one rule existed twice,
//! and the set is a fact about `misty_docs_model::v1::InlineNode` rather than about
//! editing. It now lives in the crate that defines the type
//! ([`misty_docs_model::v1::inline_descent`]), and what is left here is the two
//! things that are genuinely this crate's: the names it re-exports so every call
//! site in `lib.rs` reads the same as before, and the **arming** of
//! [`misty_docs_model::container_audit`] over this crate's own source.
//!
//! # Complexity
//!
//! Every re-exported function is **O(1)** except `find_in_group_block_stories`
//! and its mutable twin, which are O(children in the group subtree). Nothing here
//! resolves a `NodeId`, so nothing here is a document scan.

pub(crate) use misty_docs_model::v1::{
    InlineDescent, InlineDescentMut, contained_inlines, contained_inlines_mut,
    find_in_group_block_stories, find_in_group_block_stories_mut, inline_descent,
    inline_descent_mut,
};
