use crate::docs::edit::RunIds;
use crate::docs::model::NodeId;
use crate::docs::model::v1::{
    BlockNode, GroupChild, InlineNode, Paragraph, ParagraphProperties, Table, TableCell, TableRow,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CloneReport {
    pub bookmarks: u32,
    pub comments: u32,
    pub notes: u32,
    pub field_ranges: u32,
    pub tracked_moves: u32,
}

impl CloneReport {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }

    #[must_use]
    pub fn total(&self) -> u32 {
        self.bookmarks
            .saturating_add(self.comments)
            .saturating_add(self.notes)
            .saturating_add(self.field_ranges)
            .saturating_add(self.tracked_moves)
    }

    #[must_use]
    pub fn kinds(&self) -> Vec<&'static str> {
        [
            (self.bookmarks, "bookmark"),
            (self.comments, "comment"),
            (self.notes, "note"),
            (self.field_ranges, "fieldRange"),
            (self.tracked_moves, "trackedMove"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(_, key)| key)
        .collect()
    }
}

pub fn clone_blocks_with_fresh_ids(
    blocks: &[BlockNode],
    ids: &mut dyn RunIds,
    report: &mut CloneReport,
) -> Option<Vec<BlockNode>> {
    let mut out = Vec::with_capacity(blocks.len());
    for block in blocks {
        out.push(clone_block_with_fresh_ids(block, ids, report)?);
    }
    Some(out)
}

pub fn clone_inline_with_fresh_ids(
    inline: &InlineNode,
    ids: &mut dyn RunIds,
    report: &mut CloneReport,
) -> Option<InlineNode> {
    clone_inlines(core::slice::from_ref(inline), ids, report)?
        .into_iter()
        .next()
}

pub fn clone_block_with_fresh_ids(
    block: &BlockNode,
    ids: &mut dyn RunIds,
    report: &mut CloneReport,
) -> Option<BlockNode> {
    match block {
        BlockNode::Paragraph(paragraph) => {
            let mut cloned = paragraph.clone();
            cloned.id = ids.next()?;
            cloned.inlines = clone_inlines(&paragraph.inlines, ids, report)?;
            Some(BlockNode::Paragraph(cloned))
        }
        BlockNode::Table(table) => {
            Some(BlockNode::Table(Box::new(clone_table(table, ids, report)?)))
        }
        BlockNode::Sdt(sdt) => {
            let mut cloned = sdt.clone();
            cloned.id = ids.next()?;
            cloned.blocks = clone_blocks_with_fresh_ids(&sdt.blocks, ids, report)?;
            Some(BlockNode::Sdt(cloned))
        }
        BlockNode::AltChunk(chunk) => {
            let mut cloned = chunk.clone();
            cloned.id = ids.next()?;
            Some(BlockNode::AltChunk(cloned))
        }
    }
}

fn clone_table(table: &Table, ids: &mut dyn RunIds, report: &mut CloneReport) -> Option<Table> {
    let mut rows = Vec::with_capacity(table.rows.len());
    for row in &table.rows {
        let mut cells = Vec::with_capacity(row.cells.len());
        for cell in &row.cells {
            let mut blocks = clone_blocks_with_fresh_ids(&cell.blocks, ids, report)?;
            if blocks.is_empty() {
                blocks.push(BlockNode::Paragraph(Paragraph {
                    id: ids.next()?,
                    properties: ParagraphProperties::default().into(),
                    inlines: Vec::new(),
                }));
            }
            cells.push(TableCell {
                id: ids.next()?,
                properties: cell.properties.clone(),
                blocks,
            });
        }
        rows.push(TableRow {
            id: ids.next()?,
            properties: row.properties.clone(),
            cells,
        });
    }
    let mut cloned = table.clone();
    cloned.id = ids.next()?;
    cloned.rows = rows;
    Some(cloned)
}

fn clone_inlines(
    inlines: &[InlineNode],
    ids: &mut dyn RunIds,
    report: &mut CloneReport,
) -> Option<Vec<InlineNode>> {
    let mut out = Vec::with_capacity(inlines.len());
    for inline in inlines {
        match inline {
            InlineNode::Run(run) => {
                let mut cloned = run.clone();
                cloned.id = ids.next()?;
                out.push(InlineNode::Run(cloned));
            }
            InlineNode::Tab(tab) => {
                let mut cloned = tab.clone();
                cloned.id = ids.next()?;
                out.push(InlineNode::Tab(cloned));
            }
            InlineNode::Break(node) => {
                let mut cloned = node.clone();
                cloned.id = ids.next()?;
                out.push(InlineNode::Break(cloned));
            }
            InlineNode::Drawing(drawing) => {
                let mut cloned = drawing.clone();
                cloned.id = ids.next()?;
                out.push(InlineNode::Drawing(cloned));
            }
            InlineNode::AnchoredDrawing(drawing) => {
                let mut cloned = drawing.clone();
                cloned.id = ids.next()?;
                out.push(InlineNode::AnchoredDrawing(cloned));
            }
            InlineNode::EmbeddedObject(object) => {
                let mut cloned = object.clone();
                cloned.id = ids.next()?;
                out.push(InlineNode::EmbeddedObject(cloned));
            }
            InlineNode::NoteNumberMark(mark) => {
                let mut cloned = mark.clone();
                cloned.id = ids.next()?;
                out.push(InlineNode::NoteNumberMark(cloned));
            }
            InlineNode::Math(math) => {
                let mut cloned = math.clone();
                cloned.id = ids.next()?;
                out.push(InlineNode::Math(cloned));
            }
            InlineNode::Symbol(symbol) => {
                let mut cloned = symbol.clone();
                cloned.id = ids.next()?;
                out.push(InlineNode::Symbol(cloned));
            }
            InlineNode::HorizontalRule(rule) => {
                let mut cloned = *rule;
                cloned.id = ids.next()?;
                out.push(InlineNode::HorizontalRule(cloned));
            }
            InlineNode::NoBreakHyphen(hyphen) => {
                let mut cloned = hyphen.clone();
                cloned.id = ids.next()?;
                out.push(InlineNode::NoBreakHyphen(cloned));
            }
            InlineNode::SoftHyphen(hyphen) => {
                let mut cloned = hyphen.clone();
                cloned.id = ids.next()?;
                out.push(InlineNode::SoftHyphen(cloned));
            }
            InlineNode::PositionalTab(tab) => {
                let mut cloned = tab.clone();
                cloned.id = ids.next()?;
                out.push(InlineNode::PositionalTab(cloned));
            }

            InlineNode::Hyperlink(link) => {
                let inner = clone_inlines(&link.inlines, ids, report)?;
                if inner.is_empty() {
                    continue;
                }
                let mut cloned = link.clone();
                cloned.id = ids.next()?;
                cloned.inlines = inner;
                out.push(InlineNode::Hyperlink(cloned));
            }
            InlineNode::Field(field) => {
                let mut cloned = field.clone();
                cloned.id = ids.next()?;
                cloned.inlines = clone_inlines(&field.inlines, ids, report)?;
                out.push(InlineNode::Field(cloned));
            }
            InlineNode::Revision(revision) => {
                let inner = clone_inlines(&revision.inlines, ids, report)?;
                if inner.is_empty() {
                    continue;
                }
                let mut cloned = revision.clone();
                cloned.id = ids.next()?;
                cloned.inlines = inner;
                out.push(InlineNode::Revision(cloned));
            }
            InlineNode::Sdt(sdt) => {
                let inner = clone_inlines(&sdt.inlines, ids, report)?;
                if inner.is_empty() {
                    continue;
                }
                let mut cloned = sdt.clone();
                cloned.id = ids.next()?;
                cloned.inlines = inner;
                out.push(InlineNode::Sdt(cloned));
            }
            InlineNode::TextBox(text_box) => {
                let blocks = clone_blocks_with_fresh_ids(&text_box.blocks, ids, report)?;
                let mut cloned = text_box.clone();
                cloned.id = ids.next()?;
                cloned.blocks = blocks;
                out.push(InlineNode::TextBox(cloned));
            }
            InlineNode::Group(group) => {
                let mut cloned = group.clone();
                cloned.id = ids.next()?;
                cloned.children = clone_group_children(&group.children, ids, report)?;
                out.push(InlineNode::Group(cloned));
            }

            InlineNode::BookmarkStart(_) | InlineNode::BookmarkEnd(_) => {
                report.bookmarks = report.bookmarks.saturating_add(1);
            }
            InlineNode::CommentReference(_)
            | InlineNode::CommentRangeStart(_)
            | InlineNode::CommentRangeEnd(_) => {
                report.comments = report.comments.saturating_add(1);
            }
            InlineNode::NoteReference(_) => {
                report.notes = report.notes.saturating_add(1);
            }
            InlineNode::FieldRangeStart(_) | InlineNode::FieldRangeEnd(_) => {
                report.field_ranges = report.field_ranges.saturating_add(1);
            }
            InlineNode::MoveRangeStart(_) | InlineNode::MoveRangeEnd(_) => {
                report.tracked_moves = report.tracked_moves.saturating_add(1);
            }
        }
    }
    Some(out)
}

fn clone_group_children(
    children: &[GroupChild],
    ids: &mut dyn RunIds,
    report: &mut CloneReport,
) -> Option<Vec<GroupChild>> {
    let mut out = Vec::with_capacity(children.len());
    for child in children {
        out.push(match child {
            GroupChild::Picture(picture) => {
                let mut cloned = picture.clone();
                cloned.id = ids.next()?;
                GroupChild::Picture(cloned)
            }
            GroupChild::TextBox(text_box) => {
                let blocks = clone_blocks_with_fresh_ids(&text_box.blocks, ids, report)?;
                let mut cloned = text_box.clone();
                cloned.id = ids.next()?;
                cloned.blocks = blocks;
                GroupChild::TextBox(cloned)
            }
            GroupChild::Shape(shape) => {
                let mut cloned = shape.clone();
                cloned.id = ids.next()?;
                GroupChild::Shape(cloned)
            }
            GroupChild::Group(nested) => {
                let mut cloned = nested.clone();
                cloned.id = ids.next()?;
                cloned.children = clone_group_children(&nested.children, ids, report)?;
                GroupChild::Group(cloned)
            }
        });
    }
    Some(out)
}

#[must_use]
pub fn node_ids_of_inline(inline: &InlineNode) -> Vec<NodeId> {
    let mut out = Vec::new();
    collect_inline_ids(core::slice::from_ref(inline), &mut out);
    out
}

fn collect_block_ids(blocks: &[BlockNode], out: &mut Vec<NodeId>) {
    for block in blocks {
        match block {
            BlockNode::Paragraph(paragraph) => {
                out.push(paragraph.id);
                collect_inline_ids(&paragraph.inlines, out);
            }
            BlockNode::Table(table) => {
                out.push(table.id);
                for row in &table.rows {
                    out.push(row.id);
                    for cell in &row.cells {
                        out.push(cell.id);
                        collect_block_ids(&cell.blocks, out);
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                out.push(sdt.id);
                collect_block_ids(&sdt.blocks, out);
            }
            BlockNode::AltChunk(chunk) => out.push(chunk.id),
        }
    }
}

fn collect_inline_ids(inlines: &[InlineNode], out: &mut Vec<NodeId>) {
    for inline in inlines {
        out.push(inline.id());
        match inline {
            InlineNode::Hyperlink(link) => collect_inline_ids(&link.inlines, out),
            InlineNode::Field(field) => collect_inline_ids(&field.inlines, out),
            InlineNode::Revision(revision) => collect_inline_ids(&revision.inlines, out),
            InlineNode::Sdt(sdt) => collect_inline_ids(&sdt.inlines, out),
            InlineNode::TextBox(text_box) => collect_block_ids(&text_box.blocks, out),
            InlineNode::Group(group) => collect_group_ids(&group.children, out),
            _ => {}
        }
    }
}

fn collect_group_ids(children: &[GroupChild], out: &mut Vec<NodeId>) {
    for child in children {
        match child {
            GroupChild::Picture(picture) => out.push(picture.id),
            GroupChild::TextBox(text_box) => {
                out.push(text_box.id);
                collect_block_ids(&text_box.blocks, out);
            }
            GroupChild::Shape(shape) => out.push(shape.id),
            GroupChild::Group(nested) => {
                out.push(nested.id);
                collect_group_ids(&nested.children, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rebuild_functions_carry_no_catch_all_arm() {
        let source = include_str!("clone.rs").replace("\r\n", "\n");
        let tests_at = source
            .find("\n#[cfg(test)]\nmod tests {")
            .expect("the test module marker");
        let production = &source[..tests_at];

        let exempt_from = production
            .find("fn collect_inline_ids(")
            .expect("the read-only inline traversal");
        let exempt_to = production[exempt_from..]
            .find("\nfn collect_group_ids(")
            .map(|offset| exempt_from + offset)
            .expect("the traversal's end");
        let mut rebuild = String::with_capacity(production.len());
        rebuild.push_str(&production[..exempt_from]);
        rebuild.push_str(&production[exempt_to..]);
        let code: String = rebuild
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");

        for arm in ["_ =>", "_=>", ".. =>"] {
            assert!(
                !code.contains(arm),
                "`{arm}` in a rebuild function is how 25 inline kinds came to be \
                 dropped silently; name every variant instead"
            );
        }
    }

    #[test]
    fn the_report_names_only_the_families_that_lost_something() {
        let mut report = CloneReport::default();
        assert!(report.is_empty());
        assert!(report.kinds().is_empty());
        report.comments = 2;
        report.bookmarks = 1;
        assert!(!report.is_empty());
        assert_eq!(report.total(), 3);
        assert_eq!(report.kinds(), vec!["bookmark", "comment"]);
    }
}
