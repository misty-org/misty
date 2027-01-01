use std::collections::{BTreeMap, BTreeSet};

use crate::docs::model::NodeId;
use crate::docs::model::v1::{AnchorHorizontal, AnchorVertical};
use crate::docs::model::v1::{
    BlockNode, Document, DrawingAnchor, Extent, SectionId, Table, TableAnchor, TableFloatPosition,
    TableOverlap, TableXAlign, TableYAlign, WrapDistances, WrapMode,
};
use crate::docs::model::v1::{HorizontalAlign, HorizontalAnchor, HorizontalPosition};
use crate::docs::model::v1::{VerticalAlign, VerticalAnchor, VerticalPosition};

use crate::docs::layout::anchor::{BodyWrapRect, body_section_ids, resolve_body_float_rect};
use crate::docs::layout::block::BlockFragment;
use crate::docs::layout::flow::MeasureFit;
use crate::docs::layout::page::{AnchorContent, AnchorZ, PaginatedLayout, PlacedAnchor};
use crate::docs::layout::paginate::PageConfig;
use crate::docs::layout::text::LineShaper;
use crate::docs::layout::units::{Point, Rect, Size, Twip};
use crate::docs::layout::wrap_side::WrapSides;

const EMU_PER_TWIP: i64 = 635;

const MAX_TBLP_TWIPS: i32 = 31_680;

#[derive(Clone, Copy)]
pub(crate) struct FloatingTable<'a> {
    pub(crate) table: &'a Table,
    pub(crate) position: &'a TableFloatPosition,
    pub(crate) section: SectionId,
    pub(crate) body_index: usize,
}

#[must_use]
pub(crate) fn floating_tables<'a>(
    document: &'a Document,
    fallback_section: SectionId,
) -> Vec<FloatingTable<'a>> {
    let sections = body_section_ids(document, fallback_section);
    document
        .body()
        .iter()
        .zip(sections)
        .enumerate()
        .filter_map(|(body_index, (block, section))| {
            let BlockNode::Table(table) = block else {
                return None;
            };
            let position = table.properties.float_position.as_ref()?;
            Some(FloatingTable {
                table,
                position,
                section,
                body_index,
            })
        })
        .collect()
}

#[must_use]
pub(crate) fn floating_table_ids(document: &Document) -> BTreeSet<NodeId> {
    document
        .body()
        .iter()
        .filter_map(|block| match block {
            BlockNode::Table(table) if table.properties.float_position.is_some() => Some(table.id),
            _ => None,
        })
        .collect()
}

#[must_use]
pub(crate) fn has_floating_table(document: &Document) -> bool {
    document.body().iter().any(|block| {
        matches!(block, BlockNode::Table(table) if table.properties.float_position.is_some())
    })
}

pub(crate) fn lift_floating_rows(galley: &mut Vec<BlockFragment>, document: &Document) {
    if !has_floating_table(document) {
        return;
    }
    let floating = floating_table_ids(document);
    galley.retain(|fragment| match fragment {
        BlockFragment::TableRow { table, .. } => !floating.contains(table),
        BlockFragment::Paragraph { .. } => true,
    });
}

pub(crate) struct ResolvedFloatingTable {
    pub(crate) id: NodeId,
    pub(crate) page_index: usize,
    pub(crate) rect: Rect,
    pub(crate) distances: WrapDistances,
    pub(crate) rows: Vec<BlockFragment>,
}

#[must_use]
pub(crate) fn resolve(
    layout: &PaginatedLayout,
    document: &Document,
    shaper: &dyn LineShaper,
    config: &PageConfig,
    fit: MeasureFit,
) -> Vec<ResolvedFloatingTable> {
    if layout.pages.is_empty() || !has_floating_table(document) {
        return Vec::new();
    }
    let tables = floating_tables(document, config.section);
    if tables.is_empty() {
        return Vec::new();
    }
    let positions = flow_positions(layout, document);
    let mut out: Vec<ResolvedFloatingTable> = Vec::with_capacity(tables.len());
    for floating in tables {
        let (page_index, anchor_box, column) =
            anchor_frame(layout, document, &positions, floating.body_index);
        let rows = flow_rows(
            document,
            shaper,
            floating.body_index,
            column.size.width,
            fit,
        );
        let size = rows_size(&rows);
        let anchor = table_float_anchor(floating.position);
        let mut rect = resolve_body_float_rect(
            document,
            config,
            floating.section,
            anchor_box,
            column,
            &anchor,
            extent_of(size),
        );
        let content = layout.pages[page_index].content_area;
        rect = clamp_to_page(rect, content, layout.pages[page_index].page_size);
        if floating.table.properties.overlap != Some(TableOverlap::Overlap) {
            rect = displace_from_earlier(rect, page_index, &out);
        }
        out.push(ResolvedFloatingTable {
            id: floating.table.id,
            page_index,
            rect,
            distances: anchor.wrap_distances,
            rows,
        });
    }
    out
}

#[must_use]
pub(crate) fn wrap_rects(
    layout: &PaginatedLayout,
    document: &Document,
    shaper: &dyn LineShaper,
    config: &PageConfig,
    fit: MeasureFit,
) -> Vec<BodyWrapRect> {
    resolve(layout, document, shaper, config, fit)
        .into_iter()
        .map(|table| BodyWrapRect {
            page_index: table.page_index,
            source: table.id,
            rect: table.rect,
            distances: table.distances,
            sides: WrapSides::default(),
            contour: None,
        })
        .collect()
}

pub(crate) fn place_floating_tables(
    layout: &mut PaginatedLayout,
    document: &Document,
    shaper: &dyn LineShaper,
    config: &PageConfig,
    fit: MeasureFit,
) {
    let resolved = resolve(layout, document, shaper, config, fit);
    for (index, table) in resolved.into_iter().enumerate() {
        let order = u32::try_from(index).unwrap_or(u32::MAX);
        layout.pages[table.page_index].anchored.push(PlacedAnchor {
            node: Some(table.id),
            content: AnchorContent::Table { rows: table.rows },
            rect: table.rect,
            behind_doc: false,
            z: AnchorZ {
                relative_height: 0,
                order,
            },
            descr: None,
            transform: None,
            shadow: None,
        });
    }
}

#[must_use]
fn table_float_anchor(position: &TableFloatPosition) -> DrawingAnchor {
    let horizontal = AnchorHorizontal {
        relative_from: match position.horz_anchor.unwrap_or(TableAnchor::Text) {
            TableAnchor::Text => HorizontalAnchor::Column,
            TableAnchor::Margin => HorizontalAnchor::Margin,
            TableAnchor::Page => HorizontalAnchor::Page,
        },
        position: match position.x_spec {
            Some(spec) => HorizontalPosition::Align(match spec {
                TableXAlign::Left => HorizontalAlign::Left,
                TableXAlign::Center => HorizontalAlign::Center,
                TableXAlign::Right => HorizontalAlign::Right,
                TableXAlign::Inside => HorizontalAlign::Inside,
                TableXAlign::Outside => HorizontalAlign::Outside,
            }),
            None => HorizontalPosition::Offset(twips_to_emu(position.tbl_px_twips.unwrap_or(0))),
        },
    };
    let vertical = AnchorVertical {
        relative_from: match position.vert_anchor.unwrap_or(TableAnchor::Text) {
            TableAnchor::Text => VerticalAnchor::Paragraph,
            TableAnchor::Margin => VerticalAnchor::Margin,
            TableAnchor::Page => VerticalAnchor::Page,
        },
        position: match position.y_spec {
            Some(spec) => VerticalPosition::Align(match spec {
                TableYAlign::Inline | TableYAlign::Top => VerticalAlign::Top,
                TableYAlign::Center => VerticalAlign::Center,
                TableYAlign::Bottom => VerticalAlign::Bottom,
                TableYAlign::Inside => VerticalAlign::Inside,
                TableYAlign::Outside => VerticalAlign::Outside,
            }),
            None => VerticalPosition::Offset(twips_to_emu(position.tbl_py_twips.unwrap_or(0))),
        },
    };
    DrawingAnchor {
        horizontal,
        vertical,
        wrap: WrapMode::Square,
        wrap_text: None,
        wrap_distances: WrapDistances {
            top_emu: twips_to_emu(position.top_from_text_twips.unwrap_or(0)),
            bottom_emu: twips_to_emu(position.bottom_from_text_twips.unwrap_or(0)),
            start_emu: twips_to_emu(position.left_from_text_twips.unwrap_or(0)),
            end_emu: twips_to_emu(position.right_from_text_twips.unwrap_or(0)),
        },
        wrap_polygon: None,
        behind_doc: false,
        allow_overlap: true,
    }
}

fn flow_positions(
    layout: &PaginatedLayout,
    document: &Document,
) -> BTreeMap<NodeId, (usize, Rect)> {
    let top_level: BTreeSet<NodeId> = document
        .body()
        .iter()
        .filter_map(|block| match block {
            BlockNode::Paragraph(paragraph) => Some(paragraph.id),
            BlockNode::Table(table) => Some(table.id),
            BlockNode::Sdt(_) | BlockNode::AltChunk(_) => None,
        })
        .collect();
    let mut out: BTreeMap<NodeId, (usize, Rect)> = BTreeMap::new();
    for (page_index, page) in layout.pages.iter().enumerate() {
        for placed in &page.placed {
            let id = match &placed.fragment {
                BlockFragment::Paragraph { id, .. } => *id,
                BlockFragment::TableRow { table, .. } => *table,
            };
            if !top_level.contains(&id) {
                continue;
            }
            match out.get_mut(&id) {
                Some((existing_page, rect)) if *existing_page == page_index => {
                    *rect = union(*rect, placed.rect);
                }
                Some(_) => {}
                None => {
                    out.insert(id, (page_index, placed.rect));
                }
            }
        }
    }
    out
}

fn anchor_frame(
    layout: &PaginatedLayout,
    document: &Document,
    positions: &BTreeMap<NodeId, (usize, Rect)>,
    body_index: usize,
) -> (usize, Rect, Rect) {
    let body = document.body();
    let mut found = None;
    for block in body.iter().skip(body_index.saturating_add(1)) {
        if let Some(placed) = block_id(block).and_then(|id| positions.get(&id)) {
            found = Some((placed.0, placed.1.origin.y, placed.1));
            break;
        }
    }
    if found.is_none() {
        for block in body.iter().take(body_index).rev() {
            if let Some(placed) = block_id(block).and_then(|id| positions.get(&id)) {
                found = Some((placed.0, placed.1.bottom(), placed.1));
                break;
            }
        }
    }
    let (page_index, flow_y, neighbour) = match found {
        Some(found) => found,
        None => {
            let content = layout.pages[0].content_area;
            (0, content.origin.y, content)
        }
    };
    let content = layout.pages[page_index].content_area;
    let column = Rect::new(
        Point::new(neighbour.origin.x, content.origin.y),
        Size::new(neighbour.size.width, content.size.height),
    );
    let anchor_box = Rect::new(
        Point::new(column.origin.x, flow_y),
        Size::new(column.size.width, Twip::ZERO),
    );
    (page_index, anchor_box, column)
}

fn block_id(block: &BlockNode) -> Option<NodeId> {
    match block {
        BlockNode::Paragraph(paragraph) => Some(paragraph.id),
        BlockNode::Table(table) => Some(table.id),
        BlockNode::Sdt(_) | BlockNode::AltChunk(_) => None,
    }
}

fn flow_rows(
    document: &Document,
    shaper: &dyn LineShaper,
    body_index: usize,
    width: Twip,
    fit: MeasureFit,
) -> Vec<BlockFragment> {
    let body = document.body();
    let Some(block) = body.get(body_index) else {
        return Vec::new();
    };
    crate::docs::layout::flow::build_galley_for_blocks_inner(
        document,
        shaper,
        core::slice::from_ref(block),
        width.max(Twip(1)),
        None,
        crate::docs::layout::flow::ReviewView::Editing,
        crate::docs::layout::flow::NoteFlow::default(),
        None,
        &crate::docs::layout::fold::FoldSet::EMPTY,
        fit,
    )
}

fn rows_size(rows: &[BlockFragment]) -> Size {
    let mut width = Twip::ZERO;
    let mut height = Twip::ZERO;
    for row in rows {
        height = height + row.height();
        if let BlockFragment::TableRow { cells, .. } = row {
            for cell in cells {
                let right = cell.x + cell.width;
                if right.raw() > width.raw() {
                    width = right;
                }
            }
        }
    }
    Size::new(width.max(Twip(1)), height.max(Twip(1)))
}

fn clamp_to_page(rect: Rect, content: Rect, page: Size) -> Rect {
    let max_x = (page.width.raw() - rect.size.width.raw()).max(0);
    let max_y = (content.bottom().raw() - rect.size.height.raw()).max(content.origin.y.raw());
    Rect::new(
        Point::new(
            Twip(rect.origin.x.raw().clamp(0, max_x)),
            Twip(rect.origin.y.raw().min(max_y).max(0)),
        ),
        rect.size,
    )
}

fn displace_from_earlier(rect: Rect, page_index: usize, placed: &[ResolvedFloatingTable]) -> Rect {
    let mut rect = rect;
    let mut moved = true;
    let mut rounds = 0usize;
    while moved && rounds <= placed.len() {
        moved = false;
        rounds = rounds.saturating_add(1);
        for other in placed.iter().filter(|o| o.page_index == page_index) {
            let intersects = rect.origin.x.raw() < other.rect.right().raw()
                && rect.right().raw() > other.rect.origin.x.raw()
                && rect.origin.y.raw() < other.rect.bottom().raw()
                && rect.bottom().raw() > other.rect.origin.y.raw();
            if intersects {
                rect = Rect::new(Point::new(rect.origin.x, other.rect.bottom()), rect.size);
                moved = true;
            }
        }
    }
    rect
}

fn union(a: Rect, b: Rect) -> Rect {
    let left = a.origin.x.raw().min(b.origin.x.raw());
    let top = a.origin.y.raw().min(b.origin.y.raw());
    let right = a.right().raw().max(b.right().raw());
    let bottom = a.bottom().raw().max(b.bottom().raw());
    Rect::new(
        Point::new(Twip(left), Twip(top)),
        Size::new(Twip(right - left), Twip(bottom - top)),
    )
}

fn extent_of(size: Size) -> Extent {
    Extent {
        width_emu: i64::from(size.width.raw()) * EMU_PER_TWIP,
        height_emu: i64::from(size.height.raw()) * EMU_PER_TWIP,
    }
}

fn twips_to_emu(twips: i32) -> i64 {
    i64::from(twips.clamp(-MAX_TBLP_TWIPS, MAX_TBLP_TWIPS)) * EMU_PER_TWIP
}

#[cfg(test)]
mod tests {
    use super::*;

    fn position() -> TableFloatPosition {
        TableFloatPosition::default()
    }

    #[test]
    fn an_absent_anchor_defaults_to_the_text_frame_like_word() {
        let anchor = table_float_anchor(&position());
        assert_eq!(anchor.horizontal.relative_from, HorizontalAnchor::Column);
        assert_eq!(anchor.vertical.relative_from, VerticalAnchor::Paragraph);
        assert_eq!(anchor.horizontal.position, HorizontalPosition::Offset(0));
        assert_eq!(anchor.vertical.position, VerticalPosition::Offset(0));
        assert_eq!(anchor.wrap, WrapMode::Square);
    }

    #[test]
    fn a_named_alignment_wins_over_an_absolute_offset() {
        let anchor = table_float_anchor(&TableFloatPosition {
            tbl_px_twips: Some(1_440),
            x_spec: Some(TableXAlign::Center),
            tbl_py_twips: Some(720),
            y_spec: Some(TableYAlign::Bottom),
            ..position()
        });
        assert_eq!(
            anchor.horizontal.position,
            HorizontalPosition::Align(HorizontalAlign::Center)
        );
        assert_eq!(
            anchor.vertical.position,
            VerticalPosition::Align(VerticalAlign::Bottom)
        );
    }

    #[test]
    fn offsets_and_from_text_distances_convert_to_emu_exactly() {
        let anchor = table_float_anchor(&TableFloatPosition {
            horz_anchor: Some(TableAnchor::Page),
            vert_anchor: Some(TableAnchor::Margin),
            tbl_px_twips: Some(1_440),
            tbl_py_twips: Some(-720),
            left_from_text_twips: Some(180),
            right_from_text_twips: Some(187),
            top_from_text_twips: Some(90),
            bottom_from_text_twips: Some(72),
            ..position()
        });
        assert_eq!(anchor.horizontal.relative_from, HorizontalAnchor::Page);
        assert_eq!(anchor.vertical.relative_from, VerticalAnchor::Margin);
        assert_eq!(
            anchor.horizontal.position,
            HorizontalPosition::Offset(914_400)
        );
        assert_eq!(anchor.vertical.position, VerticalPosition::Offset(-457_200));
        assert_eq!(anchor.wrap_distances.start_emu, 114_300);
        assert_eq!(anchor.wrap_distances.end_emu, 118_745);
        assert_eq!(anchor.wrap_distances.top_emu, 57_150);
        assert_eq!(anchor.wrap_distances.bottom_emu, 45_720);
    }

    #[test]
    fn an_inline_y_spec_resolves_to_the_top_of_its_frame() {
        let anchor = table_float_anchor(&TableFloatPosition {
            y_spec: Some(TableYAlign::Inline),
            ..position()
        });
        assert_eq!(
            anchor.vertical.position,
            VerticalPosition::Align(VerticalAlign::Top)
        );
    }

    #[test]
    fn an_out_of_range_offset_clamps_to_the_schema_ceiling() {
        let anchor = table_float_anchor(&TableFloatPosition {
            tbl_px_twips: Some(i32::MAX),
            ..position()
        });
        assert_eq!(
            anchor.horizontal.position,
            HorizontalPosition::Offset(i64::from(MAX_TBLP_TWIPS) * EMU_PER_TWIP)
        );
    }
}
