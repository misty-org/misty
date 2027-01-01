use crate::docs::model::v1::BlockNode;
use crate::docs::model::v1::Document;
use crate::docs::model::v1::GroupChild;
use crate::docs::model::v1::HorizontalAnchor;
use crate::docs::model::v1::InlineNode;
use crate::docs::model::v1::PaginatedField;
use crate::docs::model::v1::Table;
use crate::docs::model::v1::VerticalAnchor;

use crate::docs::layout::units::{Twip, emu_to_twip_extent};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Survey {
    pub(crate) scrolled_table: bool,
    pub(crate) over_wide_content: bool,
    pub(crate) page_anchored_drawing: bool,
    pub(crate) note: bool,
    pub(crate) page_field: bool,
}

impl Survey {
    const fn complete(self) -> bool {
        self.scrolled_table
            && self.over_wide_content
            && self.page_anchored_drawing
            && self.note
            && self.page_field
    }
}

pub(crate) fn survey(document: &Document, measure: Twip) -> Survey {
    let mut found = Survey::default();
    visit_blocks(document.body(), measure, true, &mut found);
    found
}

fn visit_blocks(blocks: &[BlockNode], measure: Twip, top_level: bool, found: &mut Survey) {
    for block in blocks {
        if found.complete() {
            return;
        }
        match block {
            BlockNode::Paragraph(paragraph) => visit_inlines(&paragraph.inlines, measure, found),
            BlockNode::Table(table) => {
                if table_is_over_wide(table, measure) {
                    if top_level {
                        found.scrolled_table = true;
                    } else {
                        found.over_wide_content = true;
                    }
                }
                for row in &table.rows {
                    for cell in &row.cells {
                        visit_blocks(&cell.blocks, measure, false, found);
                    }
                }
            }
            BlockNode::Sdt(sdt) => visit_blocks(&sdt.blocks, measure, top_level, found),
            BlockNode::AltChunk(_) => {}
        }
    }
}

fn table_is_over_wide(table: &Table, measure: Twip) -> bool {
    let declared = table
        .properties
        .width
        .and_then(|width| width.dxa_twips())
        .unwrap_or(0);
    let grid: i32 = table
        .grid
        .iter()
        .filter_map(|column| column.width_twips)
        .sum();
    declared > measure.raw() || grid > measure.raw()
}

fn visit_inlines(inlines: &[InlineNode], measure: Twip, found: &mut Survey) {
    for inline in inlines {
        if found.complete() {
            return;
        }
        match inline {
            InlineNode::Drawing(drawing) => {
                if !found.over_wide_content
                    && let Some(extent) = drawing.extent.as_ref()
                    && emu_to_twip_extent(extent.width_emu) > measure
                {
                    found.over_wide_content = true;
                }
            }
            InlineNode::AnchoredDrawing(drawing) => {
                if anchor_is_paper_relative(
                    drawing.anchor.horizontal.relative_from,
                    drawing.anchor.vertical.relative_from,
                ) {
                    found.page_anchored_drawing = true;
                }
            }
            InlineNode::EmbeddedObject(object) => {
                if let Some(anchor) = object.anchor.as_ref()
                    && anchor_is_paper_relative(
                        anchor.horizontal.relative_from,
                        anchor.vertical.relative_from,
                    )
                {
                    found.page_anchored_drawing = true;
                }
            }
            InlineNode::Group(group) => {
                if let Some(anchor) = group.anchor.as_ref()
                    && anchor_is_paper_relative(
                        anchor.horizontal.relative_from,
                        anchor.vertical.relative_from,
                    )
                {
                    found.page_anchored_drawing = true;
                }
                for child in &group.children {
                    if let GroupChild::TextBox(text_box) = child {
                        visit_blocks(&text_box.blocks, measure, false, found);
                    }
                }
            }
            InlineNode::TextBox(text_box) => {
                if let Some(anchor) = text_box.anchor.as_ref()
                    && anchor_is_paper_relative(
                        anchor.horizontal.relative_from,
                        anchor.vertical.relative_from,
                    )
                {
                    found.page_anchored_drawing = true;
                }
                visit_blocks(&text_box.blocks, measure, false, found);
            }
            InlineNode::NoteReference(_) => found.note = true,
            InlineNode::Field(field) => {
                if matches!(
                    PaginatedField::parse(&field.instruction),
                    Some(PaginatedField::PageNumber | PaginatedField::PageCount)
                ) {
                    found.page_field = true;
                }
                visit_inlines(&field.inlines, measure, found);
            }
            InlineNode::Hyperlink(hyperlink) => visit_inlines(&hyperlink.inlines, measure, found),
            InlineNode::Revision(revision) => visit_inlines(&revision.inlines, measure, found),
            InlineNode::Sdt(sdt) => visit_inlines(&sdt.inlines, measure, found),
            _ => {}
        }
    }
}

const fn anchor_is_paper_relative(horizontal: HorizontalAnchor, vertical: VerticalAnchor) -> bool {
    matches!(
        horizontal,
        HorizontalAnchor::Page
            | HorizontalAnchor::Margin
            | HorizontalAnchor::LeftMargin
            | HorizontalAnchor::RightMargin
            | HorizontalAnchor::InsideMargin
            | HorizontalAnchor::OutsideMargin
    ) || matches!(
        vertical,
        VerticalAnchor::Page
            | VerticalAnchor::Margin
            | VerticalAnchor::TopMargin
            | VerticalAnchor::BottomMargin
            | VerticalAnchor::InsideMargin
            | VerticalAnchor::OutsideMargin
    )
}
