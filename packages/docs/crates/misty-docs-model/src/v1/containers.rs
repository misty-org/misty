// SPDX-License-Identifier: Apache-2.0

//! What an [`InlineNode`] CONTAINS — the one place in the workspace that knows the
//! inline container set (`docs/109` HF-212).
//!
//! # The class this closes
//!
//! An inline can contain other inlines, or block content of its own. The complete
//! container set is **six**: `Hyperlink`, `Field`, `Revision`, `Sdt` (inline in
//! inline) and `TextBox`, `Group` (block in inline). Written out ad hoc, each walk
//! implemented three or four of the six and stopped behind a `_ =>` arm — and the
//! matrix over `misty-docs-edit` said so: of the functions naming `InlineNode::` in
//! its `lib.rs`, a single-figure minority entered all six and roughly a third
//! carried a catch-all. Every walk decided the set for itself, silently, which is
//! why one defect kept arriving in a new place: HF-191 (25 of 29 inline kinds
//! dropped by the only deep copy), HF-194/195 (`Sdt`/`Revision`, so a text box in a
//! content control is not an editing surface), HF-196 (`Group`, exporting a dangling
//! relationship), HF-209 (an entity reference in a footer). Four in one day, all the
//! same shape.
//!
//! The fix is not another arm. It is one declared set that a walk consults, plus
//! [`crate::container_audit`], which fails the build when a walk over `InlineNode`
//! neither consults this module nor states in one line why it does not.
//!
//! # Why the declaration lives HERE and not in a consumer
//!
//! It was written twice before it was written once: `misty-docs-wasm` closed the
//! class in its own crate (#651) and `misty-docs-edit` closed it in its own (#731),
//! each with its own copy of the same six-arm match. The module header on the second
//! copy said so and reported the move as a row, because the container set is a fact
//! about [`InlineNode`] and belongs in the crate that defines it — `SKILL` §8:
//! *prefer one mechanism over two; when a design needs a parallel path, that is
//! evidence the abstraction is wrong.* Two copies of one rule drift, and a rule that
//! has drifted is worse than no rule, because both copies are still cited as
//! evidence.
//!
//! So this is the declaration, and a consumer imports it rather than restating it:
//! `use misty_docs_model::v1::inline_descent;`, plus an arming of
//! [`crate::container_audit`] over that crate's own source.
//!
//! **Three of the four consumers have moved; `misty-docs-wasm` has not.** This
//! crate, `misty-docs-edit` and `misty-docs-transaction` import this declaration
//! and arm the audit. `misty-docs-wasm/src/lib.rs` still carries its own
//! `inline_descent` (and a *third* spelling in its `contained_inlines_mut`, which
//! writes the four-wrapper match out again rather than going through a mutable
//! descent) with its own guard holding its own copy to the same shape. That is one
//! copy too many and it is stated here rather than implied: the remaining migration
//! is mechanical — delete the copy, import this one — and it is left as a row
//! because that file is 47,000 lines and shared with other lanes.
//!
//! # The axes, and why a walk must pick one
//!
//! Not every walk should descend everything, and the difference is not taste:
//!
//! * **inline axis** ([`InlineDescent::Inlines`]) — children in the SAME paragraph
//!   and the same model-offset space. Anything that measures or addresses byte
//!   offsets within one paragraph follows only this one.
//! * **block-story axis** ([`InlineDescent::Blocks`], [`InlineDescent::Group`]) — a
//!   text box's or a group's own paragraphs. These are *separate stories*: their
//!   paragraphs have ids in the same document-wide space but offsets in a
//!   different space, so a length walk that followed them would report a
//!   paragraph longer than any offset the host can produce, and a caption inside a
//!   text box would be counted twice.
//!
//! So "the choke point" does not mean "descend everything". It means one place
//! that says, per variant, *what descending would be*, with each caller picking
//! the axis its question needs.
//!
//! # Complexity
//!
//! Every function here is **O(1)** except [`find_in_group_block_stories`] and
//! [`find_in_group_block_stories_mut`], which are O(children in the group
//! subtree). Nothing here resolves a `NodeId`, so nothing here is a document
//! scan: these are the primitives that let a per-interaction walk stay O(1) in
//! document size (`docs/107` §4).

use super::{BlockNode, GroupChild, InlineNode};
// Own line (anti-conflict): the paragraph visitors moved down from `misty-docs-review`.
use super::Paragraph;

/// What an [`InlineNode`] contains, by descent axis.
///
/// The match in [`inline_descent`] is **exhaustive with no wildcard arm**: a
/// wildcard is how the next inline kind gets silently treated as a leaf, which is
/// this same defect arriving by omission.
#[derive(Debug)]
pub enum InlineDescent<'a> {
    /// Inline children in the SAME paragraph and the same model-offset space:
    /// `Hyperlink`, `Field`, `Revision`, `Sdt`.
    Inlines(&'a [InlineNode]),
    /// A block story of its own — `TextBox`.
    Blocks(&'a [BlockNode]),
    /// A DrawingML group's children — `Group`. Pictures and shapes are leaves; its
    /// text boxes and nested groups carry block stories.
    Group(&'a [GroupChild]),
    /// Everything else: a leaf, with nothing inside it to visit.
    Leaf,
}

/// The children of one inline node, by descent axis. **O(1)** — it returns
/// borrowed slices and visits nothing.
///
/// `Revision` is a container whatever its kind: a walk looking for *content*
/// decides for itself whether a non-contributing revision counts, but a walk
/// looking for an *id* must descend one regardless, because a tracked deletion's
/// nodes are still in the tree.
#[must_use]
pub fn inline_descent(inline: &InlineNode) -> InlineDescent<'_> {
    match inline {
        InlineNode::Hyperlink(link) => InlineDescent::Inlines(&link.inlines),
        InlineNode::Field(field) => InlineDescent::Inlines(&field.inlines),
        InlineNode::Revision(revision) => InlineDescent::Inlines(&revision.inlines),
        InlineNode::Sdt(sdt) => InlineDescent::Inlines(&sdt.inlines),
        InlineNode::TextBox(text_box) => InlineDescent::Blocks(&text_box.blocks),
        InlineNode::Group(group) => InlineDescent::Group(&group.children),
        InlineNode::Run(_)
        | InlineNode::Tab(_)
        | InlineNode::PositionalTab(_)
        | InlineNode::Break(_)
        | InlineNode::Symbol(_)
        | InlineNode::Drawing(_)
        | InlineNode::AnchoredDrawing(_)
        | InlineNode::EmbeddedObject(_)
        | InlineNode::NoteReference(_)
        | InlineNode::NoteNumberMark(_)
        | InlineNode::Math(_)
        | InlineNode::HorizontalRule(_)
        | InlineNode::NoBreakHyphen(_)
        | InlineNode::SoftHyphen(_)
        | InlineNode::CommentReference(_)
        | InlineNode::CommentRangeStart(_)
        | InlineNode::CommentRangeEnd(_)
        | InlineNode::BookmarkStart(_)
        | InlineNode::BookmarkEnd(_)
        | InlineNode::FieldRangeStart(_)
        | InlineNode::FieldRangeEnd(_)
        | InlineNode::MoveRangeStart(_)
        | InlineNode::MoveRangeEnd(_) => InlineDescent::Leaf,
    }
}

/// [`InlineDescent`] for a walk that MUTATES what it finds.
///
/// Rust cannot share one match across mutability, so this is the one deliberate
/// second spelling of the container set, kept immediately beside the first so the
/// two cannot drift apart unnoticed — and
/// `the_two_faces_of_the_container_set_agree` fails the build if they ever do.
/// Adding a third spelling anywhere else is the defect this module is about.
#[derive(Debug)]
pub enum InlineDescentMut<'a> {
    /// See [`InlineDescent::Inlines`].
    Inlines(&'a mut Vec<InlineNode>),
    /// See [`InlineDescent::Blocks`].
    Blocks(&'a mut Vec<BlockNode>),
    /// See [`InlineDescent::Group`].
    Group(&'a mut Vec<GroupChild>),
    /// See [`InlineDescent::Leaf`].
    Leaf,
}

/// [`inline_descent`] for a walk that MUTATES what it finds. **O(1)**.
#[must_use]
pub fn inline_descent_mut(inline: &mut InlineNode) -> InlineDescentMut<'_> {
    match inline {
        InlineNode::Hyperlink(link) => InlineDescentMut::Inlines(&mut link.inlines),
        InlineNode::Field(field) => InlineDescentMut::Inlines(&mut field.inlines),
        InlineNode::Revision(revision) => InlineDescentMut::Inlines(&mut revision.inlines),
        InlineNode::Sdt(sdt) => InlineDescentMut::Inlines(&mut sdt.inlines),
        InlineNode::TextBox(text_box) => InlineDescentMut::Blocks(&mut text_box.blocks),
        InlineNode::Group(group) => InlineDescentMut::Group(&mut group.children),
        InlineNode::Run(_)
        | InlineNode::Tab(_)
        | InlineNode::PositionalTab(_)
        | InlineNode::Break(_)
        | InlineNode::Symbol(_)
        | InlineNode::Drawing(_)
        | InlineNode::AnchoredDrawing(_)
        | InlineNode::EmbeddedObject(_)
        | InlineNode::NoteReference(_)
        | InlineNode::NoteNumberMark(_)
        | InlineNode::Math(_)
        | InlineNode::HorizontalRule(_)
        | InlineNode::NoBreakHyphen(_)
        | InlineNode::SoftHyphen(_)
        | InlineNode::CommentReference(_)
        | InlineNode::CommentRangeStart(_)
        | InlineNode::CommentRangeEnd(_)
        | InlineNode::BookmarkStart(_)
        | InlineNode::BookmarkEnd(_)
        | InlineNode::FieldRangeStart(_)
        | InlineNode::FieldRangeEnd(_)
        | InlineNode::MoveRangeStart(_)
        | InlineNode::MoveRangeEnd(_) => InlineDescentMut::Leaf,
    }
}

/// The inline children an inline contains IN THE SAME PARAGRAPH, or `None` when it
/// has none. **O(1)**.
///
/// [`InlineDescent::Inlines`] on its own, for the walks that must follow only that
/// axis: anything measuring or addressing offsets within one paragraph. A
/// `TextBox`'s or a `Group`'s paragraphs are separate stories with their own
/// offset spaces, so following them would produce an offset in one paragraph for a
/// node that lives in another.
#[must_use]
pub fn contained_inlines(inline: &InlineNode) -> Option<&[InlineNode]> {
    match inline_descent(inline) {
        InlineDescent::Inlines(inlines) => Some(inlines),
        InlineDescent::Blocks(_) | InlineDescent::Group(_) | InlineDescent::Leaf => None,
    }
}

/// [`contained_inlines`] for a walk that MUTATES what it finds. **O(1)**.
#[must_use]
pub fn contained_inlines_mut(inline: &mut InlineNode) -> Option<&mut Vec<InlineNode>> {
    match inline_descent_mut(inline) {
        InlineDescentMut::Inlines(inlines) => Some(inlines),
        InlineDescentMut::Blocks(_) | InlineDescentMut::Group(_) | InlineDescentMut::Leaf => None,
    }
}

/// The first `Some` that `f` returns over the block stories a group's children
/// own, in paint order — the [`InlineDescent::Group`] axis flattened to the
/// stories inside it. **O(children in the subtree)**; a picture or a shape is a
/// leaf and carries no story.
///
/// For the walks whose question is about *block content*: a picture inside a text
/// box inside a group is inside a paragraph, and nothing but this reaches it.
/// A walk whose question is about the group children THEMSELVES (a shape's
/// geometry, a nested group's transform) takes [`InlineDescent::Group`] raw
/// instead and writes its own four-arm match over `GroupChild`, which the compiler
/// already makes exhaustive.
pub fn find_in_group_block_stories<'a, T>(
    children: &'a [GroupChild],
    f: &mut impl FnMut(&'a [BlockNode]) -> Option<T>,
) -> Option<T> {
    for child in children {
        let found = match child {
            GroupChild::TextBox(text_box) => f(&text_box.blocks),
            GroupChild::Group(nested) => find_in_group_block_stories(&nested.children, f),
            GroupChild::Picture(_) | GroupChild::Shape(_) => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// [`find_in_group_block_stories`] for a walk that MUTATES what it finds.
/// **O(children in the subtree)**.
pub fn find_in_group_block_stories_mut<T>(
    children: &mut [GroupChild],
    f: &mut impl FnMut(&mut Vec<BlockNode>) -> Option<T>,
) -> Option<T> {
    for child in children {
        let found = match child {
            GroupChild::TextBox(text_box) => f(&mut text_box.blocks),
            GroupChild::Group(nested) => find_in_group_block_stories_mut(&mut nested.children, f),
            GroupChild::Picture(_) | GroupChild::Shape(_) => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// Every block story an inline owns, at any container depth — both the `TextBox`
/// and the `Group` axis of [`inline_descent`], plus the inline containers that can
/// hold either. **O(inlines in the subtree)**.
///
/// For the walks that ask "is this node anywhere under this paragraph", where a
/// text box's own paragraphs count.
pub fn inline_block_stories<'a>(
    inlines: &'a [InlineNode],
    visit: &mut impl FnMut(&'a [BlockNode]),
) {
    for inline in inlines {
        match inline_descent(inline) {
            InlineDescent::Inlines(nested) => inline_block_stories(nested, visit),
            InlineDescent::Blocks(blocks) => visit(blocks),
            InlineDescent::Group(children) => group_block_stories(children, visit),
            InlineDescent::Leaf => {}
        }
    }
}

/// Every block story a group's children own, in paint order — the `Group` axis of
/// [`inline_descent`] flattened. **O(children in the subtree)**; a picture or a
/// shape is a leaf.
pub fn group_block_stories<'a>(
    children: &'a [GroupChild],
    visit: &mut impl FnMut(&'a [BlockNode]),
) {
    for child in children {
        match child {
            GroupChild::TextBox(text_box) => visit(&text_box.blocks),
            GroupChild::Group(nested) => group_block_stories(&nested.children, visit),
            GroupChild::Picture(_) | GroupChild::Shape(_) => {}
        }
    }
}

/// Every paragraph in `blocks`, in document order, with the paragraph itself in
/// hand — the traversal `collect_block_text` (`misty-docs-review`) is written on top of.
///
/// This exists because the alternative shape is quadratic. A caller that
/// collects node **ids** and then asks the document about each one pays a linear
/// by-id walk (`find_paragraph_any`, `paragraph_properties`,
/// `surface_block_lists`) **per id**, which on a 1.3M-paragraph document is
/// ~1.7 × 10¹² block visits — the Outline panel measured 1,443 ms at 20,000
/// blocks and 5,565 ms at 40,000 (3.86× for 2× the document: quadratic), and it
/// would not have finished at all on the owner's file. One walk that carries the
/// node is the fix, and it is the only fix: a faster by-id lookup would still be
/// the wrong shape. `docs/116`.
pub fn visit_paragraphs(blocks: &[BlockNode], visit: &mut impl FnMut(&Paragraph)) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                visit(paragraph);
                visit_text_box_paragraphs(&paragraph.inlines, visit);
            }
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        visit_paragraphs(&cell.blocks, visit);
                    }
                }
            }
            BlockNode::Sdt(sdt) => visit_paragraphs(&sdt.blocks, visit),
            BlockNode::AltChunk(_) => {}
        }
    }
}

/// The paragraphs of every block story an inline list owns, at any container
/// depth. **O(inlines in the subtree)**; descent is [`inline_descent`]'s, so the
/// container set is the complete one.
///
/// It descended `TextBox`, `Hyperlink`, `Field` and `Group` and stopped, so a text
/// box inside an inline content control or inside a tracked insertion had no
/// paragraphs as far as every caller of `visit_paragraphs_all_surfaces` (`misty-docs-edit`) was
/// concerned — and those callers are the reference scan (so a caption in such a
/// box was missing from the cross-reference picker and from renumbering), the
/// object map, and endpoint ordering.
pub fn visit_text_box_paragraphs(inlines: &[InlineNode], visit: &mut impl FnMut(&Paragraph)) {
    for inline in inlines {
        match inline_descent(inline) {
            InlineDescent::Inlines(nested) => visit_text_box_paragraphs(nested, visit),
            InlineDescent::Blocks(blocks) => visit_paragraphs(blocks, visit),
            InlineDescent::Group(children) => {
                group_block_stories(children, &mut |blocks| visit_paragraphs(blocks, visit));
            }
            InlineDescent::Leaf => {}
        }
    }
}
