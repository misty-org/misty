// SPDX-License-Identifier: Apache-2.0

use super::Paragraph;
use super::{BlockNode, GroupChild, InlineNode};

#[derive(Debug)]
pub enum InlineDescent<'a> {
    Inlines(&'a [InlineNode]),
    Blocks(&'a [BlockNode]),
    Group(&'a [GroupChild]),
    Leaf,
}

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

#[derive(Debug)]
pub enum InlineDescentMut<'a> {
    Inlines(&'a mut Vec<InlineNode>),
    Blocks(&'a mut Vec<BlockNode>),
    Group(&'a mut Vec<GroupChild>),
    Leaf,
}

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

#[must_use]
pub fn contained_inlines(inline: &InlineNode) -> Option<&[InlineNode]> {
    match inline_descent(inline) {
        InlineDescent::Inlines(inlines) => Some(inlines),
        InlineDescent::Blocks(_) | InlineDescent::Group(_) | InlineDescent::Leaf => None,
    }
}

#[must_use]
pub fn contained_inlines_mut(inline: &mut InlineNode) -> Option<&mut Vec<InlineNode>> {
    match inline_descent_mut(inline) {
        InlineDescentMut::Inlines(inlines) => Some(inlines),
        InlineDescentMut::Blocks(_) | InlineDescentMut::Group(_) | InlineDescentMut::Leaf => None,
    }
}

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
