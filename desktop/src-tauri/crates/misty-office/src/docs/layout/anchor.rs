use crate::docs::model::NodeId;
use crate::docs::model::v1::DashStyle;
use crate::docs::model::v1::FillRule;
use crate::docs::model::v1::{
    BlockNode, Document, DrawingAnchor, Extent, GroupChild, GroupShape, HorizontalAlign,
    HorizontalAnchor, HorizontalPosition, InlineNode, ReviewProjection, Rgba, SectionBoundary,
    SectionId, ShapeGeometry, ShapeStroke, VerticalAlign, VerticalAnchor, VerticalPosition,
    WordprocessingGroup, WrapDistances, WrapMode,
};
use crate::docs::model::v1::{
    CustomGeometry, GeometryProgram, GroupTextBox, ResolvedCommand, ResolvedGeometry,
    ResolvedPoint, preset_shape,
};
use crate::docs::model::v1::{Fill, ShapeAdjustment};

use crate::docs::layout::block::BlockFragment;
use crate::docs::layout::display::PathCommand;
use crate::docs::layout::display::ShapeTransform;
use crate::docs::layout::flow::FlowedTextBox;
use crate::docs::layout::flow::flow_anchored_text_box;
use crate::docs::layout::page::{
    AnchorContent, AnchorPath, AnchorStroke, AnchorZ, PaginatedLayout, PlacedAnchor, PlacedFragment,
};
use crate::docs::layout::page::{QUARTER_TURN, TextOrientation};
use crate::docs::layout::paginate::PageConfig;
use crate::docs::layout::text::{LineShaper, TextBoxStroke};
use crate::docs::layout::units::{
    Point, Rect, Size, Twip, emu_to_twip_extent, emu_to_twip_offset, emu_to_twip_rounded,
    twip_rounded,
};
use crate::docs::layout::wrap_side::{WrapSides, wrap_sides};
use crate::docs::model::v1::{Definitions, StyleColor};
use crate::docs::model::v1::{TextBoxBodyProperties, TextBoxInsets};

pub fn place_floats(
    layout: &mut PaginatedLayout,
    document: &Document,
    shaper: &dyn LineShaper,
    config: &PageConfig,
) {
    if layout.pages.is_empty() {
        return;
    }
    let mut ctx = FloatCtx {
        document,
        shaper,
        config,
        order: 0,
    };
    let body_sections = body_section_ids(document, config.section);
    for (block, section) in document.body().iter().zip(body_sections) {
        if !block_is_placed(layout, block) {
            continue;
        }
        collect_block(layout, &mut ctx, block, None, PageScope::Body, section);
    }
    let page_count = layout.pages.len();
    for page_index in 0..page_count {
        let section = layout.pages[page_index].section;
        for band in [PageScope::Header, PageScope::Footer] {
            let fragments = band_fragments(&layout.pages[page_index], band);
            for block in fragments {
                collect_band_block(layout, &mut ctx, &block, page_index, band, section);
            }
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct BodyWrapRect {
    pub(crate) page_index: usize,
    pub(crate) source: NodeId,
    pub(crate) rect: Rect,
    pub(crate) distances: WrapDistances,
    pub(crate) sides: WrapSides,
    pub(crate) contour: Option<Vec<crate::docs::layout::wrap_contour::ContourBand>>,
}

pub(crate) fn body_wrap_rects(
    layout: &PaginatedLayout,
    document: &Document,
    shaper: &dyn LineShaper,
    config: &PageConfig,
    fit: crate::docs::layout::flow::MeasureFit,
) -> Vec<BodyWrapRect> {
    let ctx = FloatCtx {
        document,
        shaper,
        config,
        order: 0,
    };
    let sections = body_section_ids(document, config.section);
    let mut out = Vec::new();
    for (block, section) in document.body().iter().zip(sections) {
        let BlockNode::Paragraph(paragraph) = block else {
            continue;
        };
        if !block_is_placed(layout, block) {
            continue;
        }
        collect_body_wrap_inlines(
            layout,
            &ctx,
            paragraph.id,
            section,
            &paragraph.inlines,
            &mut out,
        );
    }
    out.extend(crate::docs::layout::table_float::wrap_rects(
        layout, document, shaper, config, fit,
    ));
    out
}

fn collect_body_wrap_inlines(
    layout: &PaginatedLayout,
    ctx: &FloatCtx<'_>,
    paragraph: NodeId,
    section: SectionId,
    inlines: &[InlineNode],
    out: &mut Vec<BodyWrapRect>,
) {
    for inline in inlines {
        match inline {
            InlineNode::AnchoredDrawing(drawing) => {
                push_body_wrap_rect(
                    layout,
                    ctx,
                    paragraph,
                    section,
                    drawing.anchor.clone(),
                    drawing.extent,
                    None,
                    out,
                );
            }
            InlineNode::TextBox(text_box) if text_box.anchor.is_some() => {
                let anchor = text_box.anchor.clone().expect("guarded");
                let extent = text_box.extent.unwrap_or(Extent {
                    width_emu: 0,
                    height_emu: 0,
                });
                let refs = target(layout, ctx, Some(paragraph), PageScope::Body, section, None).1;
                let authored = resolve_anchor_rect(&anchor, extent, &refs);
                let flowed = flow_anchored_text_box(
                    ctx.document,
                    &text_box.blocks,
                    ctx.shaper,
                    authored.size,
                    &text_box.body_properties,
                );
                push_body_wrap_rect(
                    layout,
                    ctx,
                    paragraph,
                    section,
                    anchor,
                    extent,
                    Some(flowed.size),
                    out,
                );
            }
            InlineNode::Group(group) => {
                if let Some(anchor) = group.anchor.clone() {
                    push_body_wrap_rect(
                        layout,
                        ctx,
                        paragraph,
                        section,
                        anchor,
                        group.extent,
                        None,
                        out,
                    );
                }
            }
            InlineNode::EmbeddedObject(object) => {
                if let Some(anchor) = object.anchor.clone() {
                    push_body_wrap_rect(
                        layout,
                        ctx,
                        paragraph,
                        section,
                        anchor,
                        object.extent,
                        None,
                        out,
                    );
                }
            }
            InlineNode::Hyperlink(link) => {
                collect_body_wrap_inlines(layout, ctx, paragraph, section, &link.inlines, out)
            }
            InlineNode::Field(field) => {
                collect_body_wrap_inlines(layout, ctx, paragraph, section, &field.inlines, out)
            }
            InlineNode::Revision(revision)
                if revision
                    .kind
                    .contributes_to(ReviewProjection::FinalWithMarkup) =>
            {
                collect_body_wrap_inlines(layout, ctx, paragraph, section, &revision.inlines, out)
            }
            InlineNode::Revision(_) => {}
            InlineNode::Sdt(sdt) => {
                collect_body_wrap_inlines(layout, ctx, paragraph, section, &sdt.inlines, out)
            }
            _ => {}
        }
    }
}

#[must_use]
pub(crate) fn document_has_anchored_object(document: &Document) -> bool {
    let definitions = document.definitions();
    crate::docs::layout::table_float::has_floating_table(document)
        || document.body().iter().any(block_has_anchor)
        || definitions
            .headers
            .iter()
            .any(|(_, part)| part.blocks.iter().any(block_has_anchor))
        || definitions
            .footers
            .iter()
            .any(|(_, part)| part.blocks.iter().any(block_has_anchor))
}

fn block_has_anchor(block: &BlockNode) -> bool {
    match block {
        BlockNode::Paragraph(paragraph) => inlines_have_anchor(&paragraph.inlines),
        BlockNode::Table(table) => table.rows.iter().any(|row| {
            row.cells
                .iter()
                .any(|cell| cell.blocks.iter().any(block_has_anchor))
        }),
        BlockNode::Sdt(sdt) => sdt.blocks.iter().any(block_has_anchor),
        BlockNode::AltChunk(_) => false,
    }
}

fn inlines_have_anchor(inlines: &[InlineNode]) -> bool {
    inlines.iter().any(|inline| match inline {
        InlineNode::AnchoredDrawing(_) => true,
        InlineNode::TextBox(text_box) => text_box.anchor.is_some(),
        InlineNode::Group(group) => group.anchor.is_some(),
        InlineNode::EmbeddedObject(object) => object.anchor.is_some(),
        InlineNode::Hyperlink(link) => inlines_have_anchor(&link.inlines),
        InlineNode::Field(field) => inlines_have_anchor(&field.inlines),
        InlineNode::Revision(revision) => inlines_have_anchor(&revision.inlines),
        InlineNode::Sdt(sdt) => inlines_have_anchor(&sdt.inlines),
        _ => false,
    })
}

fn block_is_placed(layout: &PaginatedLayout, block: &BlockNode) -> bool {
    let BlockNode::Paragraph(paragraph) = block else {
        return true;
    };
    if !inlines_have_anchor(&paragraph.inlines) {
        return true;
    }
    layout.pages.iter().any(|page| {
        page.placed.iter().any(|placed| {
            find_paragraph_rect(
                &placed.fragment,
                placed.rect.origin,
                placed.rect.size.width,
                paragraph.id,
            )
            .is_some()
        })
    })
}

#[allow(clippy::too_many_arguments)]
fn push_body_wrap_rect(
    layout: &PaginatedLayout,
    ctx: &FloatCtx<'_>,
    paragraph: NodeId,
    section: SectionId,
    anchor: DrawingAnchor,
    extent: Extent,
    flowed_size: Option<Size>,
    out: &mut Vec<BodyWrapRect>,
) {
    if anchor.behind_doc
        || !matches!(
            anchor.wrap,
            WrapMode::Square | WrapMode::Tight | WrapMode::Through
        )
    {
        return;
    }
    let (page_index, refs) = target(layout, ctx, Some(paragraph), PageScope::Body, section, None);
    let mut rect = resolve_anchor_rect(&anchor, extent, &refs);
    if let Some(size) = flowed_size {
        rect.size = size;
    }
    out.push(BodyWrapRect {
        page_index,
        source: paragraph,
        rect,
        distances: anchor.wrap_distances,
        sides: wrap_sides(&anchor),
        contour: crate::docs::layout::wrap_contour::anchor_contour(&anchor, rect),
    });
}

#[must_use]
pub(crate) fn header_float_reserve_for_section(
    document: &Document,
    shaper: &dyn LineShaper,
    config: &PageConfig,
    section: &SectionBoundary,
) -> Twip {
    let defs = document.definitions();
    let ctx = FloatCtx {
        document,
        shaper,
        config,
        order: 0,
    };
    let geometry = AnchorGeometry::from_config(config);
    let refs = AnchorRefs::new(geometry, config.header_band(), geometry.margin_box());
    let mut bottom = Twip::ZERO;
    for reference in &section.headers {
        if let Some(hf) = defs.headers.get(&reference.reference) {
            for block in &hf.blocks {
                float_extent_block(&ctx, block, &refs, &mut bottom);
            }
        }
    }
    Twip((bottom.raw() - config.header_distance.raw()).max(0))
}

fn float_extent_block(ctx: &FloatCtx<'_>, block: &BlockNode, refs: &AnchorRefs, bottom: &mut Twip) {
    match block {
        BlockNode::Paragraph(para) => float_extent_inlines(ctx, &para.inlines, refs, bottom),
        BlockNode::Table(table) => {
            for row in &table.rows {
                for cell in &row.cells {
                    for nested in &cell.blocks {
                        float_extent_block(ctx, nested, refs, bottom);
                    }
                }
            }
        }
        BlockNode::Sdt(sdt) => {
            for nested in &sdt.blocks {
                float_extent_block(ctx, nested, refs, bottom);
            }
        }
        BlockNode::AltChunk(_) => {}
    }
}

fn float_extent_inlines(
    ctx: &FloatCtx<'_>,
    inlines: &[InlineNode],
    refs: &AnchorRefs,
    bottom: &mut Twip,
) {
    for inline in inlines {
        match inline {
            InlineNode::AnchoredDrawing(drawing) => {
                let rect = resolve_anchor_rect(&drawing.anchor, drawing.extent, refs);
                let background = drawing.anchor.behind_doc
                    && rect.bottom().raw() > ctx.config.page_size.height.raw() / 2;
                if !background {
                    *bottom = (*bottom).max(rect.bottom());
                }
            }
            InlineNode::EmbeddedObject(object) => {
                if let Some(anchor) = &object.anchor {
                    let rect = resolve_anchor_rect(anchor, object.extent, refs);
                    *bottom = (*bottom).max(rect.bottom());
                }
            }
            InlineNode::TextBox(text_box) if text_box.anchor.is_some() => {
                let anchor = text_box.anchor.clone().expect("guarded");
                let extent = text_box.extent.unwrap_or(Extent {
                    width_emu: 0,
                    height_emu: 0,
                });
                let rect = resolve_anchor_rect(&anchor, extent, refs);
                let flowed = flow_anchored_text_box(
                    ctx.document,
                    &text_box.blocks,
                    ctx.shaper,
                    rect.size,
                    &text_box.body_properties,
                );
                let mut painted = rect.origin.y + flowed.size.height;
                if !flowed.content_layout.clip_vertical {
                    let content_h = flowed
                        .blocks
                        .iter()
                        .map(BlockFragment::height)
                        .fold(Twip::ZERO, |a, h| a + h);
                    painted =
                        painted.max(rect.origin.y + flowed.content_layout.origin.y + content_h);
                }
                *bottom = (*bottom).max(painted);
            }
            InlineNode::Group(group) => {
                if let Some(anchor) = group.anchor.clone() {
                    let origin = resolve_anchor_rect(&anchor, group.extent, refs).origin;
                    let mapper = GroupMapper::root(group);
                    group_extent_children(group, origin, &mapper, bottom);
                }
            }
            InlineNode::Hyperlink(link) => float_extent_inlines(ctx, &link.inlines, refs, bottom),
            InlineNode::Field(field) => float_extent_inlines(ctx, &field.inlines, refs, bottom),
            InlineNode::Revision(revision)
                if revision
                    .kind
                    .contributes_to(ReviewProjection::FinalWithMarkup) =>
            {
                float_extent_inlines(ctx, &revision.inlines, refs, bottom);
            }
            InlineNode::Revision(_) => {}
            InlineNode::Sdt(sdt) => float_extent_inlines(ctx, &sdt.inlines, refs, bottom),
            _ => {}
        }
    }
}

fn group_extent_children(
    group: &WordprocessingGroup,
    origin: Point,
    mapper: &GroupMapper,
    bottom: &mut Twip,
) {
    for child in &group.children {
        match child {
            GroupChild::Picture(p) => {
                *bottom = (*bottom).max(mapper.child_rect(origin, p.offset, p.extent).bottom());
            }
            GroupChild::TextBox(t) => {
                *bottom = (*bottom).max(mapper.child_rect(origin, t.offset, t.extent).bottom());
            }
            GroupChild::Shape(s) => {
                *bottom = (*bottom).max(mapper.child_rect(origin, s.offset, s.extent).bottom());
            }
            GroupChild::Group(nested) => {
                let nested_mapper = mapper.compose(nested);
                group_extent_children(nested, origin, &nested_mapper, bottom);
            }
        }
    }
}

struct FloatCtx<'a> {
    document: &'a Document,
    shaper: &'a dyn LineShaper,
    config: &'a PageConfig,
    order: u32,
}

impl FloatCtx<'_> {
    fn next_order(&mut self) -> u32 {
        let order = self.order;
        self.order = self.order.saturating_add(1);
        order
    }

    fn geometry(&self, section: SectionId) -> AnchorGeometry {
        anchor_geometry(self.document, self.config, section)
    }
}

fn anchor_geometry(document: &Document, config: &PageConfig, section: SectionId) -> AnchorGeometry {
    document
        .definitions()
        .sections
        .iter()
        .find(|boundary| boundary.id == section)
        .map_or_else(
            || AnchorGeometry::from_config(config),
            AnchorGeometry::from_section,
        )
}

#[must_use]
pub(crate) fn resolve_body_float_rect(
    document: &Document,
    config: &PageConfig,
    section: SectionId,
    anchor_box: Rect,
    column: Rect,
    anchor: &DrawingAnchor,
    extent: Extent,
) -> Rect {
    let refs = AnchorRefs::new(
        anchor_geometry(document, config, section),
        anchor_box,
        column,
    );
    resolve_anchor_rect(anchor, extent, &refs)
}

#[derive(Clone, Copy)]
enum PageScope {
    Body,
    Header,
    Footer,
}

pub(crate) fn body_section_ids(document: &Document, fallback: SectionId) -> Vec<SectionId> {
    let body = document.body();
    let sections = &document.definitions().sections;
    let Some(final_section) = sections.last() else {
        return vec![fallback; body.len()];
    };
    let mut result = vec![final_section.id; body.len()];
    let mut start = 0usize;
    for (index, block) in body.iter().enumerate() {
        let BlockNode::Paragraph(paragraph) = block else {
            continue;
        };
        let Some(section_break) = paragraph.properties.section_break else {
            continue;
        };
        let boundary = sections
            .iter()
            .find(|section| section.id == section_break)
            .unwrap_or(&sections[0]);
        result[start..=index].fill(boundary.id);
        start = index.saturating_add(1);
    }
    result
}

fn band_fragments(page: &crate::docs::layout::page::Page, band: PageScope) -> Vec<PlacedFragment> {
    match band {
        PageScope::Header => page.header.clone(),
        PageScope::Footer => page.footer.clone(),
        PageScope::Body => Vec::new(),
    }
}

fn collect_block(
    layout: &mut PaginatedLayout,
    ctx: &mut FloatCtx<'_>,
    block: &BlockNode,
    _reserved: Option<NodeId>,
    scope: PageScope,
    section: SectionId,
) {
    match block {
        BlockNode::Paragraph(para) => {
            collect_inlines(
                layout,
                ctx,
                &para.inlines,
                Some(para.id),
                scope,
                section,
                None,
            );
        }
        BlockNode::Table(table) => {
            for row in &table.rows {
                for cell in &row.cells {
                    for nested in &cell.blocks {
                        collect_block(layout, ctx, nested, None, scope, section);
                    }
                }
            }
        }
        BlockNode::Sdt(sdt) => {
            for nested in &sdt.blocks {
                collect_block(layout, ctx, nested, None, scope, section);
            }
        }
        BlockNode::AltChunk(_) => {}
    }
}

fn collect_inlines(
    layout: &mut PaginatedLayout,
    ctx: &mut FloatCtx<'_>,
    inlines: &[InlineNode],
    paragraph: Option<NodeId>,
    scope: PageScope,
    section: SectionId,
    known_target: Option<(usize, Rect)>,
) {
    for inline in inlines {
        match inline {
            InlineNode::AnchoredDrawing(drawing) => {
                let Some(media) = ctx.document.definitions().media.get(&drawing.media) else {
                    continue;
                };
                let media = media.part_name.clone();
                let z = AnchorZ {
                    relative_height: drawing.relative_height.unwrap_or(0),
                    order: ctx.next_order(),
                };
                let (page_index, refs) =
                    target(layout, ctx, paragraph, scope, section, known_target);
                let rect = resolve_anchor_rect(&drawing.anchor, drawing.extent, &refs);
                push(
                    layout,
                    page_index,
                    PlacedAnchor {
                        node: Some(drawing.id),
                        content: AnchorContent::Image {
                            media,
                            crop: drawing.crop,
                            border: shape_stroke(drawing.border),
                            opacity: drawing.opacity,
                        },
                        rect,
                        behind_doc: drawing.anchor.behind_doc,
                        z,
                        descr: drawing.descr.clone(),
                        transform: shape_transform(
                            rect,
                            drawing.flip_h,
                            drawing.flip_v,
                            drawing.rotation,
                        ),
                        shadow: None,
                    },
                );
            }
            InlineNode::EmbeddedObject(object) if object.anchor.is_some() => {
                let anchor = object.anchor.clone().expect("guarded");
                let z = AnchorZ {
                    relative_height: object.relative_height.unwrap_or(0),
                    order: ctx.next_order(),
                };
                let (page_index, refs) =
                    target(layout, ctx, paragraph, scope, section, known_target);
                let rect = resolve_anchor_rect(&anchor, object.extent, &refs);
                let primitives = crate::docs::layout::flow::floating_chart_primitives(
                    ctx.document,
                    object,
                    ctx.shaper,
                )
                .unwrap_or_default();
                push(
                    layout,
                    page_index,
                    PlacedAnchor {
                        node: Some(object.id),
                        content: AnchorContent::Chart { primitives },
                        rect,
                        behind_doc: anchor.behind_doc,
                        z,
                        descr: None,
                        transform: None,
                        shadow: None,
                    },
                );
            }
            InlineNode::TextBox(text_box) if text_box.anchor.is_some() => {
                let anchor = text_box.anchor.clone().expect("guarded");
                let extent = text_box.extent.unwrap_or(Extent {
                    width_emu: 0,
                    height_emu: 0,
                });
                let z = AnchorZ {
                    relative_height: text_box.relative_height.unwrap_or(0),
                    order: ctx.next_order(),
                };
                let (page_index, refs) =
                    target(layout, ctx, paragraph, scope, section, known_target);
                let mut rect = resolve_anchor_rect(&anchor, extent, &refs);
                let (flowed, size, orientation) = flow_turned_text_box(
                    ctx.document,
                    &text_box.blocks,
                    ctx.shaper,
                    rect.size,
                    &text_box.body_properties,
                    0,
                );
                rect.size = size;
                push(
                    layout,
                    page_index,
                    PlacedAnchor {
                        node: Some(text_box.id),
                        content: AnchorContent::TextBox {
                            blocks: flowed.blocks,
                            fill: text_box.fill.clone(),
                            border: text_box.border.map(text_box_stroke),
                            content_layout: flowed.content_layout,
                            backdrop: None,
                            orientation,
                        },
                        rect,
                        behind_doc: anchor.behind_doc,
                        z,
                        descr: None,
                        transform: None,
                        shadow: text_box.shadow,
                    },
                );
            }
            InlineNode::Group(group) => {
                let Some(anchor) = group.anchor.clone() else {
                    continue;
                };
                let (page_index, refs) =
                    target(layout, ctx, paragraph, scope, section, known_target);
                let group_box = resolve_anchor_rect(&anchor, group.extent, &refs);
                let origin = group_box.origin;
                let relative_height = group.relative_height.unwrap_or(0);
                let behind_doc = anchor.behind_doc;
                let mapper = GroupMapper::root(group);
                let pose = GroupPose::about(
                    rect_center(group_box),
                    group.transform.rotation.unwrap_or(0),
                    group.transform.flip_h,
                    group.transform.flip_v,
                );
                place_group_children(
                    layout,
                    ctx,
                    group,
                    page_index,
                    origin,
                    &mapper,
                    pose,
                    relative_height,
                    behind_doc,
                );
            }
            InlineNode::Hyperlink(link) => {
                collect_inlines(
                    layout,
                    ctx,
                    &link.inlines,
                    paragraph,
                    scope,
                    section,
                    known_target,
                );
            }
            InlineNode::Field(field) => {
                collect_inlines(
                    layout,
                    ctx,
                    &field.inlines,
                    paragraph,
                    scope,
                    section,
                    known_target,
                );
            }
            InlineNode::Revision(revision)
                if revision
                    .kind
                    .contributes_to(ReviewProjection::FinalWithMarkup) =>
            {
                collect_inlines(
                    layout,
                    ctx,
                    &revision.inlines,
                    paragraph,
                    scope,
                    section,
                    known_target,
                );
            }
            InlineNode::Revision(_) => {}
            InlineNode::Sdt(sdt) => {
                collect_inlines(
                    layout,
                    ctx,
                    &sdt.inlines,
                    paragraph,
                    scope,
                    section,
                    known_target,
                );
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn place_group_children(
    layout: &mut PaginatedLayout,
    ctx: &mut FloatCtx<'_>,
    group: &WordprocessingGroup,
    page_index: usize,
    origin: Point,
    mapper: &GroupMapper,
    pose: GroupPose,
    relative_height: u32,
    behind_doc: bool,
) {
    for child in &group.children {
        match child {
            GroupChild::Picture(picture) => {
                let Some(media) = ctx.document.definitions().media.get(&picture.media) else {
                    continue;
                };
                let media = media.part_name.clone();
                let rect =
                    pose.reposition(mapper.child_rect(origin, picture.offset, picture.extent));
                let (rotation, flip_h, flip_v) =
                    pose.compose_child(picture.rotation, picture.flip_h, picture.flip_v);
                let z = AnchorZ {
                    relative_height,
                    order: ctx.next_order(),
                };
                push(
                    layout,
                    page_index,
                    PlacedAnchor {
                        node: Some(picture.id),
                        content: AnchorContent::Image {
                            media,
                            crop: picture.crop,
                            border: shape_stroke(picture.border),
                            opacity: picture.opacity,
                        },
                        rect,
                        behind_doc,
                        z,
                        descr: picture.descr.clone(),
                        transform: shape_transform(rect, flip_h, flip_v, rotation),
                        shadow: None,
                    },
                );
            }
            GroupChild::TextBox(text_box) => {
                let mut rect =
                    pose.reposition(mapper.child_rect(origin, text_box.offset, text_box.extent));
                let placed_size = rect.size;
                let (rotation, flip_h, flip_v) =
                    pose.compose_child(text_box.rotation, text_box.flip_h, text_box.flip_v);
                let body_properties = TextBoxBodyProperties {
                    insets: text_rect_insets(
                        GeometryRef::of_text_box(text_box, text_box.extent),
                        rect.size,
                        text_box.body_properties.insets,
                    ),
                    ..text_box.body_properties
                };
                let (flowed, size, orientation) = flow_turned_text_box(
                    ctx.document,
                    &text_box.blocks,
                    ctx.shaper,
                    rect.size,
                    &body_properties,
                    rotation.unwrap_or(0),
                );
                rect.size = size;
                let z = AnchorZ {
                    relative_height,
                    order: ctx.next_order(),
                };
                let backdrop = text_box_backdrop(
                    text_box,
                    grown_extent(text_box.extent, placed_size, rect.size),
                    rect,
                );
                push(
                    layout,
                    page_index,
                    PlacedAnchor {
                        node: Some(text_box.id),
                        content: AnchorContent::TextBox {
                            blocks: flowed.blocks,
                            fill: backdrop.is_none().then(|| text_box.fill.clone()).flatten(),
                            border: backdrop
                                .is_none()
                                .then(|| text_box.border.map(text_box_stroke))
                                .flatten(),
                            content_layout: flowed.content_layout,
                            backdrop,
                            orientation,
                        },
                        rect,
                        behind_doc,
                        z,
                        descr: None,
                        transform: shape_transform(rect, flip_h, flip_v, rotation),
                        shadow: text_box.shadow,
                    },
                );
            }
            GroupChild::Shape(shape) => {
                let rect = pose.reposition(mapper.child_rect(origin, shape.offset, shape.extent));
                let (rotation, flip_h, flip_v) =
                    pose.compose_child(shape.rotation, shape.flip_h, shape.flip_v);
                let z = AnchorZ {
                    relative_height,
                    order: ctx.next_order(),
                };
                let (fill, stroke) = themed_appearance(shape, ctx.document.definitions());
                let content =
                    geometry_content(GeometryRef::of_shape(shape), rect, fill.as_ref(), stroke);
                push(
                    layout,
                    page_index,
                    PlacedAnchor {
                        node: Some(shape.id),
                        content,
                        rect,
                        behind_doc,
                        z,
                        descr: None,
                        transform: shape_transform(rect, flip_h, flip_v, rotation),
                        shadow: shape.shadow,
                    },
                );
            }
            GroupChild::Group(nested) => {
                let nested_mapper = mapper.compose(nested);
                let nested_box =
                    mapper.child_rect(origin, nested.transform.offset, nested.transform.extent);
                let nested_pose = pose.after(GroupPose::about(
                    rect_center(nested_box),
                    nested.transform.rotation.unwrap_or(0),
                    nested.transform.flip_h,
                    nested.transform.flip_v,
                ));
                place_group_children(
                    layout,
                    ctx,
                    nested,
                    page_index,
                    origin,
                    &nested_mapper,
                    nested_pose,
                    relative_height,
                    behind_doc,
                );
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct GeometryRef<'a> {
    geometry: ShapeGeometry,
    preset: Option<&'a str>,
    adjustments: &'a [ShapeAdjustment],
    custom: Option<&'a CustomGeometry>,
    extent: Extent,
}

impl<'a> GeometryRef<'a> {
    pub(crate) fn of_shape(shape: &'a GroupShape) -> Self {
        Self {
            geometry: shape.geometry,
            preset: shape.preset.as_deref(),
            adjustments: &shape.adjustments,
            custom: shape.path.as_ref(),
            extent: shape.extent,
        }
    }

    pub(crate) fn of_text_box(text_box: &'a GroupTextBox, extent: Extent) -> Self {
        Self {
            geometry: text_box.geometry,
            preset: text_box.preset.as_deref(),
            adjustments: &text_box.adjustments,
            custom: None,
            extent,
        }
    }

    fn is_plain_box(&self) -> bool {
        self.custom.is_none()
            && match self.geometry {
                ShapeGeometry::Rectangle => true,
                ShapeGeometry::Other => self.preset.and_then(preset_shape).is_none(),
                _ => false,
            }
    }
}

pub(crate) fn geometry_content(
    shape: GeometryRef<'_>,
    rect: Rect,
    fill: Option<&Fill>,
    stroke: Option<ShapeStroke>,
) -> AnchorContent {
    let rectangle = || AnchorContent::Rectangle {
        fill: fill.cloned(),
        stroke: shape_stroke(stroke),
    };
    #[allow(clippy::cast_precision_loss)]
    let (width, height) = (
        shape.extent.width_emu as f64,
        shape.extent.height_emu as f64,
    );
    let resolved = if let Some(custom) = shape.custom {
        GeometryProgram::compile(shape.adjustments, custom)
            .ok()
            .and_then(|program| program.evaluate(width, height, &[]))
    } else {
        match shape.geometry {
            ShapeGeometry::Rectangle => return rectangle(),
            ShapeGeometry::Ellipse => {
                return AnchorContent::Ellipse {
                    fill: fill.cloned(),
                    stroke: shape_stroke(stroke),
                };
            }
            ShapeGeometry::Line => {
                return AnchorContent::Line {
                    from: rect.origin,
                    to: Point::new(rect.right(), rect.bottom()),
                    stroke: shape_stroke(stroke).unwrap_or(AnchorStroke {
                        color: fill.map_or([0, 0, 0, 255], |fill| rgba(fill.flat_color())),
                        width: Twip::ZERO,
                        dash: DashStyle::Solid,
                    }),
                    head_end: stroke.and_then(|s| s.head_end),
                    tail_end: stroke.and_then(|s| s.tail_end),
                };
            }
            _ => {}
        }
        shape
            .geometry
            .preset_token()
            .or(shape.preset)
            .and_then(preset_shape)
            .and_then(|preset| preset.program().evaluate(width, height, shape.adjustments))
    };
    let Some(resolved) = resolved else {
        return rectangle();
    };
    let fill_rule = shape
        .custom
        .map_or(FillRule::NonZero, |custom| custom.fill_rule);
    AnchorContent::Path {
        paths: anchor_paths(&resolved, shape.extent, rect, fill_rule),
        fill: fill.cloned(),
        stroke: shape_stroke(stroke),
        head_end: stroke.and_then(|s| s.head_end),
        tail_end: stroke.and_then(|s| s.tail_end),
    }
}

fn text_rect_insets(
    geometry: GeometryRef<'_>,
    frame: Size,
    insets: TextBoxInsets,
) -> TextBoxInsets {
    if geometry.is_plain_box() {
        return insets;
    }
    #[allow(clippy::cast_precision_loss)]
    let (width, height) = (
        geometry.extent.width_emu as f64,
        geometry.extent.height_emu as f64,
    );
    if width <= 0.0 || height <= 0.0 {
        return insets;
    }
    let resolved = match geometry.custom {
        Some(custom) => GeometryProgram::compile(geometry.adjustments, custom)
            .ok()
            .and_then(|program| program.evaluate(width, height, &[])),
        None => geometry
            .geometry
            .preset_token()
            .or(geometry.preset)
            .and_then(preset_shape)
            .and_then(|preset| {
                preset
                    .program()
                    .evaluate(width, height, geometry.adjustments)
            }),
    };
    let Some(text) = resolved.map(|resolved| resolved.text_rect) else {
        return insets;
    };
    #[allow(clippy::cast_possible_truncation)]
    let margin = |own: f64, extent: f64, painted: Twip| -> i32 {
        let fraction = (own / extent).clamp(0.0, 1.0);
        (fraction * f64::from(painted.raw()) * crate::docs::layout::units::EMU_PER_TWIP as f64)
            .round()
            .clamp(0.0, f64::from(i32::MAX)) as i32
    };
    TextBoxInsets {
        left_emu: insets
            .left_emu
            .saturating_add(margin(text.left, width, frame.width)),
        top_emu: insets
            .top_emu
            .saturating_add(margin(text.top, height, frame.height)),
        right_emu: insets
            .right_emu
            .saturating_add(margin(width - text.right, width, frame.width)),
        bottom_emu: insets.bottom_emu.saturating_add(margin(
            height - text.bottom,
            height,
            frame.height,
        )),
    }
}

fn anchor_paths(
    resolved: &ResolvedGeometry,
    extent: Extent,
    rect: Rect,
    fill_rule: FillRule,
) -> Vec<AnchorPath> {
    #[allow(clippy::cast_precision_loss)]
    let scale = |painted: Twip, own: i64| {
        if own > 0 {
            f64::from(painted.raw()) / own as f64
        } else {
            1.0 / crate::docs::layout::units::EMU_PER_TWIP as f64
        }
    };
    let (sx, sy) = (
        scale(rect.size.width, extent.width_emu),
        scale(rect.size.height, extent.height_emu),
    );
    let (ox, oy) = (
        f64::from(rect.origin.x.raw()),
        f64::from(rect.origin.y.raw()),
    );
    let at = |point: ResolvedPoint| {
        Point::new(
            twip_rounded(ox + point.x * sx),
            twip_rounded(oy + point.y * sy),
        )
    };
    resolved
        .paths
        .iter()
        .map(|path| AnchorPath {
            commands: path
                .commands
                .iter()
                .map(|command| match *command {
                    ResolvedCommand::MoveTo(point) => PathCommand::MoveTo { point: at(point) },
                    ResolvedCommand::LineTo(point) => PathCommand::LineTo { point: at(point) },
                    ResolvedCommand::QuadTo { control, point } => PathCommand::QuadTo {
                        control: at(control),
                        point: at(point),
                    },
                    ResolvedCommand::CubicTo {
                        control1,
                        control2,
                        point,
                    } => PathCommand::CubicTo {
                        control1: at(control1),
                        control2: at(control2),
                        point: at(point),
                    },
                    ResolvedCommand::Close => PathCommand::Close,
                })
                .collect(),
            fill: path.fill,
            stroke: path.stroke,
            fill_rule,
        })
        .collect()
}

fn text_box_backdrop(
    text_box: &GroupTextBox,
    extent: Extent,
    rect: Rect,
) -> Option<Box<AnchorContent>> {
    let geometry = GeometryRef::of_text_box(text_box, extent);
    if geometry.is_plain_box() {
        return None;
    }
    Some(Box::new(geometry_content(
        geometry,
        rect,
        text_box.fill.as_ref(),
        text_box.border,
    )))
}

fn flow_turned_text_box(
    document: &Document,
    blocks: &[BlockNode],
    shaper: &dyn LineShaper,
    frame: Size,
    properties: &TextBoxBodyProperties,
    shape_rotation: i32,
) -> (FlowedTextBox, Size, TextOrientation) {
    let turns = properties.vertical_text.quarter_turns();
    let exchanged = turns % 2 == 1;
    let rotation = i64::from(shape_rotation)
        + i64::from(properties.text_rotation)
        + i64::from(turns) * i64::from(QUARTER_TURN);
    if !exchanged {
        let flowed = flow_anchored_text_box(document, blocks, shaper, frame, properties);
        let size = flowed.size;
        return (flowed, size, TextOrientation::new(rotation, false));
    }
    let insets = properties.insets;
    let turned = if turns == 1 {
        TextBoxInsets {
            left_emu: insets.top_emu,
            top_emu: insets.right_emu,
            right_emu: insets.bottom_emu,
            bottom_emu: insets.left_emu,
        }
    } else {
        TextBoxInsets {
            left_emu: insets.bottom_emu,
            top_emu: insets.left_emu,
            right_emu: insets.top_emu,
            bottom_emu: insets.right_emu,
        }
    };
    let content_properties = TextBoxBodyProperties {
        insets: turned,
        ..*properties
    };
    let flowed = flow_anchored_text_box(
        document,
        blocks,
        shaper,
        Size::new(frame.height, frame.width),
        &content_properties,
    );
    let size = Size::new(flowed.size.height, flowed.size.width);
    (flowed, size, TextOrientation::new(rotation, true))
}

fn grown_extent(extent: Extent, placed: Size, grown: Size) -> Extent {
    let grow = |own: i64, before: Twip, after: Twip| {
        if before.raw() > 0 && after != before {
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
            {
                (own as f64 * f64::from(after.raw()) / f64::from(before.raw())).round() as i64
            }
        } else {
            own
        }
    };
    Extent {
        width_emu: grow(extent.width_emu, placed.width, grown.width),
        height_emu: grow(extent.height_emu, placed.height, grown.height),
    }
}

fn collect_band_block(
    layout: &mut PaginatedLayout,
    ctx: &mut FloatCtx<'_>,
    placed: &PlacedFragment,
    page_index: usize,
    band: PageScope,
    section: SectionId,
) {
    let mut paragraphs = Vec::new();
    collect_paragraph_rects(
        &placed.fragment,
        placed.rect.origin,
        placed.rect.size.width,
        &mut paragraphs,
    );
    for (id, rect) in paragraphs {
        if let Some(BlockNode::Paragraph(para)) = find_paragraph(ctx.document, id, band) {
            collect_inlines(
                layout,
                ctx,
                &para.inlines,
                Some(para.id),
                band,
                section,
                Some((page_index, rect)),
            );
        }
    }
}

fn find_paragraph(document: &Document, id: NodeId, band: PageScope) -> Option<&BlockNode> {
    let defs = document.definitions();
    let stores: Box<dyn Iterator<Item = &BlockNode>> = match band {
        PageScope::Header => Box::new(defs.headers.iter().flat_map(|(_, hf)| &hf.blocks)),
        PageScope::Footer => Box::new(defs.footers.iter().flat_map(|(_, hf)| &hf.blocks)),
        PageScope::Body => return None,
    };
    for block in stores {
        if let Some(found) = find_block_paragraph(block, id) {
            return Some(found);
        }
    }
    None
}

fn find_block_paragraph(block: &BlockNode, id: NodeId) -> Option<&BlockNode> {
    match block {
        BlockNode::Paragraph(para) if para.id == id => Some(block),
        BlockNode::Table(table) => table
            .rows
            .iter()
            .flat_map(|row| &row.cells)
            .flat_map(|cell| &cell.blocks)
            .find_map(|nested| find_block_paragraph(nested, id)),
        BlockNode::Sdt(sdt) => sdt
            .blocks
            .iter()
            .find_map(|nested| find_block_paragraph(nested, id)),
        _ => None,
    }
}

fn target(
    layout: &PaginatedLayout,
    ctx: &FloatCtx<'_>,
    paragraph: Option<NodeId>,
    scope: PageScope,
    section: SectionId,
    known_target: Option<(usize, Rect)>,
) -> (usize, AnchorRefs) {
    let geometry = ctx.geometry(section);
    if let Some((page_index, paragraph_box)) = known_target {
        let column_box = geometry.margin_box();
        return (
            page_index,
            AnchorRefs::new(geometry, paragraph_box, column_box),
        );
    }
    let (page_index, paragraph_box, column_box) =
        locate(layout, paragraph, geometry.margin_box(), scope);
    (
        page_index,
        AnchorRefs::new(geometry, paragraph_box, column_box),
    )
}

fn push(layout: &mut PaginatedLayout, page_index: usize, anchor: PlacedAnchor) {
    layout.pages[page_index].anchored.push(anchor);
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct GroupPose {
    rotation: i32,
    flip_h: bool,
    flip_v: bool,
    tx: f64,
    ty: f64,
}

impl GroupPose {
    const IDENTITY: Self = Self {
        rotation: 0,
        flip_h: false,
        flip_v: false,
        tx: 0.0,
        ty: 0.0,
    };

    fn is_identity(self) -> bool {
        self.rotation == 0 && !self.flip_h && !self.flip_v && self.tx == 0.0 && self.ty == 0.0
    }

    fn about(center: Point, rotation: i32, flip_h: bool, flip_v: bool) -> Self {
        let bare = Self {
            rotation,
            flip_h,
            flip_v,
            tx: 0.0,
            ty: 0.0,
        };
        if bare.rotation == 0 && !flip_h && !flip_v {
            return Self::IDENTITY;
        }
        let cx = f64::from(center.x.raw());
        let cy = f64::from(center.y.raw());
        let (lx, ly) = bare.apply_linear(cx, cy);
        Self {
            tx: cx - lx,
            ty: cy - ly,
            ..bare
        }
    }

    fn after(self, inner: Self) -> Self {
        if inner.is_identity() {
            return self;
        }
        if self.is_identity() {
            return inner;
        }
        let (rotation, flip_h, flip_v) = compose_linear(
            (self.rotation, self.flip_h, self.flip_v),
            (inner.rotation, inner.flip_h, inner.flip_v),
        );
        let (ix, iy) = self.apply_linear(inner.tx, inner.ty);
        Self {
            rotation,
            flip_h,
            flip_v,
            tx: ix + self.tx,
            ty: iy + self.ty,
        }
    }

    fn apply_linear(self, x: f64, y: f64) -> (f64, f64) {
        let x = if self.flip_h { -x } else { x };
        let y = if self.flip_v { -y } else { y };
        if self.rotation == 0 {
            return (x, y);
        }
        let radians = f64::from(self.rotation) / 60_000.0 * core::f64::consts::PI / 180.0;
        let (sin, cos) = radians.sin_cos();
        (cos * x - sin * y, sin * x + cos * y)
    }

    fn apply(self, point: Point) -> Point {
        let (x, y) = self.apply_linear(f64::from(point.x.raw()), f64::from(point.y.raw()));
        Point::new(twip_rounded(x + self.tx), twip_rounded(y + self.ty))
    }

    fn reposition(self, rect: Rect) -> Rect {
        if self.is_identity() {
            return rect;
        }
        let moved = self.apply(rect_center(rect));
        Rect::new(
            Point::new(
                Twip(moved.x.raw() - rect.size.width.raw() / 2),
                Twip(moved.y.raw() - rect.size.height.raw() / 2),
            ),
            rect.size,
        )
    }

    fn compose_child(
        self,
        rotation: Option<i32>,
        flip_h: bool,
        flip_v: bool,
    ) -> (Option<i32>, bool, bool) {
        if self.is_identity() {
            return (rotation, flip_h, flip_v);
        }
        let (rot, fh, fv) = compose_linear(
            (self.rotation, self.flip_h, self.flip_v),
            (rotation.unwrap_or(0), flip_h, flip_v),
        );
        (Some(rot), fh, fv)
    }
}

fn compose_linear(outer: (i32, bool, bool), inner: (i32, bool, bool)) -> (i32, bool, bool) {
    let (outer_rot, outer_fh, outer_fv) = outer;
    let (inner_rot, inner_fh, inner_fv) = inner;
    let inner_rot = if outer_fh == outer_fv {
        inner_rot
    } else {
        inner_rot.saturating_neg()
    };
    (
        outer_rot.saturating_add(inner_rot),
        outer_fh ^ inner_fh,
        outer_fv ^ inner_fv,
    )
}

fn rect_center(rect: Rect) -> Point {
    Point::new(
        Twip(rect.origin.x.raw() + rect.size.width.raw() / 2),
        Twip(rect.origin.y.raw() + rect.size.height.raw() / 2),
    )
}

#[derive(Clone, Copy)]
struct GroupMapper {
    scale_x: f64,
    scale_y: f64,
    tx: f64,
    ty: f64,
}

impl GroupMapper {
    fn root(group: &WordprocessingGroup) -> Self {
        Self::from_transform(&group.transform)
    }

    fn from_transform(t: &crate::docs::model::v1::GroupTransform) -> Self {
        let scale_x = ratio(t.extent.width_emu, t.child_extent.width_emu);
        let scale_y = ratio(t.extent.height_emu, t.child_extent.height_emu);
        Self {
            scale_x,
            scale_y,
            tx: t.offset.x_emu as f64 - t.child_offset.x_emu as f64 * scale_x,
            ty: t.offset.y_emu as f64 - t.child_offset.y_emu as f64 * scale_y,
        }
    }

    fn compose(&self, nested: &WordprocessingGroup) -> Self {
        let inner = Self::from_transform(&nested.transform);
        Self {
            scale_x: self.scale_x * inner.scale_x,
            scale_y: self.scale_y * inner.scale_y,
            tx: self.scale_x * inner.tx + self.tx,
            ty: self.scale_y * inner.ty + self.ty,
        }
    }

    fn child_rect(
        &self,
        origin: Point,
        offset: crate::docs::model::v1::PointEmu,
        extent: Extent,
    ) -> Rect {
        let x = self.scale_x * offset.x_emu as f64 + self.tx;
        let y = self.scale_y * offset.y_emu as f64 + self.ty;
        let w = self.scale_x * extent.width_emu as f64;
        let h = self.scale_y * extent.height_emu as f64;
        Rect::new(
            Point::new(
                origin.x + emu_to_twip_rounded(x),
                origin.y + emu_to_twip_rounded(y),
            ),
            Size::new(emu_to_twip_rounded(w), emu_to_twip_rounded(h)),
        )
    }
}

pub(crate) fn themed_appearance(
    shape: &GroupShape,
    definitions: &Definitions,
) -> (Option<Fill>, Option<ShapeStroke>) {
    let mut fill = shape.fill.clone();
    let mut stroke = shape.stroke;
    let Some(reference) = definitions.shape_styles.get(&shape.id) else {
        return (fill, stroke);
    };
    let Some(scheme) = definitions.format_scheme.as_ref() else {
        return (fill, stroke);
    };
    if fill.is_none()
        && let Some(idx) = reference.fill_idx
        && let Some(style) = scheme.fill_style(idx)
    {
        let color = match style.color {
            StyleColor::Fixed(color) => Some(color),
            StyleColor::Placeholder => reference.fill_color,
        };
        fill = color.map(Fill::Solid);
    }
    if stroke.is_none()
        && let Some(idx) = reference.line_idx
        && let Some(style) = scheme.line_style(idx)
    {
        let color = match style.color {
            StyleColor::Fixed(color) => Some(color),
            StyleColor::Placeholder => reference.line_color,
        };
        stroke = color.map(|color| ShapeStroke {
            color,
            width_emu: style.width_emu,
            dash: style.dash,
            head_end: None,
            tail_end: None,
        });
    }
    (fill, stroke)
}

fn ratio(numerator: i64, denominator: i64) -> f64 {
    if denominator == 0 {
        1.0
    } else {
        numerator as f64 / denominator as f64
    }
}

fn rgba(c: Rgba) -> [u8; 4] {
    [c.r, c.g, c.b, c.a]
}

fn shape_transform(
    rect: Rect,
    flip_h: bool,
    flip_v: bool,
    rotation: Option<i32>,
) -> Option<ShapeTransform> {
    let rotation = rotation.unwrap_or(0);
    if rotation == 0 && !flip_h && !flip_v {
        return None;
    }
    Some(ShapeTransform {
        rotation,
        flip_h,
        flip_v,
        center: Point::new(
            Twip(rect.origin.x.raw() + rect.size.width.raw() / 2),
            Twip(rect.origin.y.raw() + rect.size.height.raw() / 2),
        ),
    })
}

fn shape_stroke(stroke: Option<ShapeStroke>) -> Option<AnchorStroke> {
    stroke.map(|s| AnchorStroke {
        color: rgba(s.color),
        width: emu_to_twip_extent(s.width_emu),
        dash: s.dash.unwrap_or(DashStyle::Solid),
    })
}

fn text_box_stroke(stroke: ShapeStroke) -> TextBoxStroke {
    TextBoxStroke {
        color: rgba(stroke.color),
        width: emu_to_twip_extent(stroke.width_emu),
    }
}

fn locate(
    layout: &PaginatedLayout,
    paragraph: Option<NodeId>,
    fallback: Rect,
    _scope: PageScope,
) -> (usize, Rect, Rect) {
    if let Some(id) = paragraph {
        for (index, page) in layout.pages.iter().enumerate() {
            for placed in &page.placed {
                if let Some(rect) = find_paragraph_rect(
                    &placed.fragment,
                    placed.rect.origin,
                    placed.rect.size.width,
                    id,
                ) {
                    let column = Rect::new(
                        Point::new(placed.rect.origin.x, fallback.origin.y),
                        Size::new(placed.rect.size.width, fallback.size.height),
                    );
                    return (index, rect, column);
                }
            }
        }
    }
    (0, fallback, fallback)
}

#[must_use]
pub fn paragraph_anchor_box(layout: &PaginatedLayout, paragraph: NodeId) -> Option<(usize, Rect)> {
    for (index, page) in layout.pages.iter().enumerate() {
        for placed in &page.placed {
            if let Some(rect) = find_paragraph_rect(
                &placed.fragment,
                placed.rect.origin,
                placed.rect.size.width,
                paragraph,
            ) {
                return Some((index, rect));
            }
        }
    }
    None
}

fn find_paragraph_rect(
    fragment: &BlockFragment,
    origin: Point,
    width: Twip,
    target: NodeId,
) -> Option<Rect> {
    let mut found = None;
    walk_paragraph_rects(fragment, origin, width, &mut |id, rect| {
        if id == target {
            found = Some(rect);
            true
        } else {
            false
        }
    });
    found
}

fn collect_paragraph_rects(
    fragment: &BlockFragment,
    origin: Point,
    width: Twip,
    out: &mut Vec<(NodeId, Rect)>,
) {
    walk_paragraph_rects(fragment, origin, width, &mut |id, rect| {
        out.push((id, rect));
        false
    });
}

fn walk_paragraph_rects(
    fragment: &BlockFragment,
    origin: Point,
    width: Twip,
    visit: &mut impl FnMut(NodeId, Rect) -> bool,
) -> bool {
    match fragment {
        BlockFragment::Paragraph { id, .. } => {
            visit(*id, Rect::new(origin, Size::new(width, fragment.height())))
        }
        BlockFragment::TableRow { cells, .. } => {
            let row_height = fragment.height();
            for cell in cells {
                if let Some(turned) = cell.turned_content(Point::new(
                    origin.x + cell.x,
                    origin.y + cell.cell_spacing.top,
                )) {
                    for block in &cell.blocks {
                        if let BlockFragment::Paragraph { id, .. } = block
                            && visit(*id, turned.frame)
                        {
                            return true;
                        }
                    }
                    continue;
                }
                let content_origin = Point::new(
                    origin.x + cell.x + cell.margins.start,
                    origin.y
                        + cell.cell_spacing.top
                        + cell.content_y_offset(cell.box_height(row_height)),
                );
                let content_width = Twip(
                    (cell.width.raw() - cell.margins.start.raw() - cell.margins.end.raw()).max(1),
                );
                let mut y = content_origin.y;
                for block in &cell.blocks {
                    if walk_paragraph_rects(
                        block,
                        Point::new(content_origin.x, y),
                        content_width,
                        visit,
                    ) {
                        return true;
                    }
                    y = y + block.height();
                }
            }
            false
        }
    }
}

#[derive(Clone, Copy)]
struct AnchorGeometry {
    page_size: Size,
    margin_top: Twip,
    margin_bottom: Twip,
    margin_start: Twip,
    margin_end: Twip,
}

impl AnchorGeometry {
    fn from_config(config: &PageConfig) -> Self {
        Self {
            page_size: config.page_size,
            margin_top: config.margin_top,
            margin_bottom: config.margin_bottom,
            margin_start: config.margin_start,
            margin_end: config.margin_end,
        }
    }

    fn from_section(section: &SectionBoundary) -> Self {
        Self {
            page_size: Size::new(
                Twip(section.page_size.width_twips),
                Twip(section.page_size.height_twips),
            ),
            margin_top: Twip(section.page_margins.top_twips),
            margin_bottom: Twip(section.page_margins.bottom_twips),
            margin_start: Twip(section.page_margins.start_twips),
            margin_end: Twip(section.page_margins.end_twips),
        }
    }

    fn page_box(self) -> Rect {
        Rect::new(Point::new(Twip::ZERO, Twip::ZERO), self.page_size)
    }

    fn margin_box(self) -> Rect {
        Rect::new(
            Point::new(self.margin_start, self.margin_top),
            Size::new(
                (self.page_size.width - self.margin_start - self.margin_end).max(Twip::ZERO),
                (self.page_size.height - self.margin_top - self.margin_bottom).max(Twip::ZERO),
            ),
        )
    }

    fn left_margin_box(self) -> Rect {
        Rect::new(
            Point::new(Twip::ZERO, Twip::ZERO),
            Size::new(self.margin_start.max(Twip::ZERO), self.page_size.height),
        )
    }

    fn right_margin_box(self) -> Rect {
        let width = self.margin_end.max(Twip::ZERO);
        Rect::new(
            Point::new((self.page_size.width - width).max(Twip::ZERO), Twip::ZERO),
            Size::new(width, self.page_size.height),
        )
    }

    fn top_margin_box(self) -> Rect {
        Rect::new(
            Point::new(Twip::ZERO, Twip::ZERO),
            Size::new(self.page_size.width, self.margin_top.max(Twip::ZERO)),
        )
    }

    fn bottom_margin_box(self) -> Rect {
        let height = self.margin_bottom.max(Twip::ZERO);
        Rect::new(
            Point::new(Twip::ZERO, (self.page_size.height - height).max(Twip::ZERO)),
            Size::new(self.page_size.width, height),
        )
    }
}

struct AnchorRefs {
    page: Rect,
    margin: Rect,
    left_margin: Rect,
    right_margin: Rect,
    top_margin: Rect,
    bottom_margin: Rect,
    column: Rect,
    paragraph: Rect,
}

impl AnchorRefs {
    fn new(geometry: AnchorGeometry, paragraph: Rect, column: Rect) -> Self {
        Self {
            page: geometry.page_box(),
            margin: geometry.margin_box(),
            left_margin: geometry.left_margin_box(),
            right_margin: geometry.right_margin_box(),
            top_margin: geometry.top_margin_box(),
            bottom_margin: geometry.bottom_margin_box(),
            column,
            paragraph,
        }
    }
}

fn resolve_anchor_rect(anchor: &DrawingAnchor, extent: Extent, refs: &AnchorRefs) -> Rect {
    let size = Size::new(
        emu_to_twip_extent(extent.width_emu),
        emu_to_twip_extent(extent.height_emu),
    );
    let hbox = match anchor.horizontal.relative_from {
        HorizontalAnchor::Page => refs.page,
        HorizontalAnchor::LeftMargin | HorizontalAnchor::InsideMargin => refs.left_margin,
        HorizontalAnchor::RightMargin | HorizontalAnchor::OutsideMargin => refs.right_margin,
        HorizontalAnchor::Margin | HorizontalAnchor::Character => refs.margin,
        HorizontalAnchor::Column => refs.column,
    };
    let x = match anchor.horizontal.position {
        HorizontalPosition::Offset(emu) => hbox.origin.x + emu_to_twip_offset(emu),
        HorizontalPosition::Align(align) => align_horizontal(align, hbox, size.width),
    };
    let vbox = match anchor.vertical.relative_from {
        VerticalAnchor::Page => refs.page,
        VerticalAnchor::Paragraph | VerticalAnchor::Line => refs.paragraph,
        VerticalAnchor::TopMargin => refs.top_margin,
        VerticalAnchor::BottomMargin => refs.bottom_margin,
        VerticalAnchor::Margin | VerticalAnchor::InsideMargin | VerticalAnchor::OutsideMargin => {
            refs.margin
        }
    };
    let y = match anchor.vertical.position {
        VerticalPosition::Offset(emu) => vbox.origin.y + emu_to_twip_offset(emu),
        VerticalPosition::Align(align) => align_vertical(align, vbox, size.height),
    };
    Rect::new(Point::new(x, y), size)
}

fn align_horizontal(align: HorizontalAlign, hbox: Rect, width: Twip) -> Twip {
    match align {
        HorizontalAlign::Left | HorizontalAlign::Inside => hbox.origin.x,
        HorizontalAlign::Center => {
            Twip(hbox.origin.x.raw() + ((hbox.size.width.raw() - width.raw()) / 2))
        }
        HorizontalAlign::Right | HorizontalAlign::Outside => {
            Twip(hbox.origin.x.raw() + hbox.size.width.raw() - width.raw())
        }
    }
}

fn align_vertical(align: VerticalAlign, vbox: Rect, height: Twip) -> Twip {
    match align {
        VerticalAlign::Top | VerticalAlign::Inside => vbox.origin.y,
        VerticalAlign::Center => {
            Twip(vbox.origin.y.raw() + ((vbox.size.height.raw() - height.raw()) / 2))
        }
        VerticalAlign::Bottom | VerticalAlign::Outside => {
            Twip(vbox.origin.y.raw() + vbox.size.height.raw() - height.raw())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CW_90: i32 = 90 * 60_000;

    #[test]
    fn a_pose_rotates_a_point_clockwise_about_its_centre() {
        let pose = GroupPose::about(Point::new(Twip(1_000), Twip(1_000)), CW_90, false, false);
        assert_eq!(
            pose.apply(Point::new(Twip(2_000), Twip(1_000))),
            Point::new(Twip(1_000), Twip(2_000))
        );
        let mut p = Point::new(Twip(2_000), Twip(1_000));
        for _ in 0..4 {
            p = pose.apply(p);
        }
        assert_eq!(p, Point::new(Twip(2_000), Twip(1_000)));
    }

    #[test]
    fn a_pose_mirrors_a_point_about_its_centre() {
        let pose = GroupPose::about(Point::new(Twip(1_000), Twip(1_000)), 0, true, false);
        assert_eq!(
            pose.apply(Point::new(Twip(2_000), Twip(1_000))),
            Point::new(Twip(0), Twip(1_000))
        );
        let pose = GroupPose::about(Point::new(Twip(1_000), Twip(1_000)), 0, false, true);
        assert_eq!(
            pose.apply(Point::new(Twip(2_000), Twip(1_500))),
            Point::new(Twip(2_000), Twip(500))
        );
    }

    #[test]
    fn flips_compose_by_xor() {
        assert_eq!(
            compose_linear((0, true, false), (0, true, false)),
            (0, false, false),
            "two flipH cancel"
        );
        assert_eq!(
            compose_linear((0, true, false), (0, false, true)),
            (0, true, true)
        );
    }

    #[test]
    fn a_single_axis_reflection_negates_the_inner_rotation() {
        assert_eq!(
            compose_linear((0, true, false), (CW_90, false, false)),
            (-CW_90, true, false)
        );
        assert_eq!(
            compose_linear((0, false, true), (CW_90, false, false)),
            (-CW_90, false, true)
        );
    }

    #[test]
    fn a_double_flip_is_a_half_turn_and_commutes() {
        assert_eq!(
            compose_linear((0, true, true), (CW_90, false, false)),
            (CW_90, true, true)
        );
        assert_eq!(
            compose_linear((0, false, false), (CW_90, false, false)),
            (CW_90, false, false)
        );
    }

    #[test]
    fn composing_a_pose_with_its_inverse_restores_the_point() {
        let centre = Point::new(Twip(3_000), Twip(2_000));
        let forward = GroupPose::about(centre, CW_90, false, false);
        let back = GroupPose::about(centre, -CW_90, false, false);
        let probe = Point::new(Twip(4_321), Twip(765));
        assert_eq!(forward.after(back).apply(probe), probe);
        assert_eq!(back.after(forward).apply(probe), probe);
    }

    #[test]
    fn a_nested_pose_composes_rather_than_adding_about_the_wrong_centre() {
        let outer = GroupPose::about(Point::new(Twip(0), Twip(0)), CW_90, false, false);
        let inner = GroupPose::about(Point::new(Twip(1_000), Twip(0)), CW_90, false, false);
        let probe = Point::new(Twip(2_000), Twip(0));
        assert_eq!(inner.apply(probe), Point::new(Twip(1_000), Twip(1_000)));
        assert_eq!(
            outer.after(inner).apply(probe),
            Point::new(Twip(-1_000), Twip(1_000))
        );
    }

    #[test]
    fn reposition_moves_the_centre_and_keeps_the_size() {
        let pose = GroupPose::about(Point::new(Twip(1_000), Twip(1_000)), CW_90, false, false);
        let rect = Rect::new(
            Point::new(Twip(1_800), Twip(900)),
            Size::new(Twip(400), Twip(200)),
        );
        let moved = pose.reposition(rect);
        assert_eq!(moved.size, rect.size);
        assert_eq!(moved.origin, Point::new(Twip(800), Twip(1_900)));
    }

    #[test]
    fn an_identity_pose_changes_nothing() {
        let pose = GroupPose::about(Point::new(Twip(500), Twip(500)), 0, false, false);
        assert!(pose.is_identity());
        assert_eq!(pose, GroupPose::IDENTITY);
        let rect = Rect::new(
            Point::new(Twip(10), Twip(20)),
            Size::new(Twip(30), Twip(40)),
        );
        assert_eq!(pose.reposition(rect), rect);
        assert_eq!(
            pose.compose_child(Some(CW_90), true, false),
            (Some(CW_90), true, false),
            "an identity pose must hand the child's own transform back untouched"
        );
    }

    use crate::docs::model::v1::{
        AnchorHorizontal, AnchorVertical, GroupTransform, PointEmu, WrapMode,
    };

    fn config() -> PageConfig {
        use crate::docs::model::v1::SectionId;
        PageConfig {
            section: SectionId::new(NodeId::from_parts(9, 1).unwrap()),
            page_size: Size::new(Twip(12_240), Twip(15_840)),
            margin_top: Twip(1_440),
            margin_bottom: Twip(1_440),
            margin_start: Twip(1_440),
            margin_end: Twip(1_440),
            header_distance: Twip(720),
            footer_distance: Twip(720),
            header_height: Twip::ZERO,
            footer_height: Twip::ZERO,
        }
    }

    fn anchor(
        h: HorizontalAnchor,
        hp: HorizontalPosition,
        v: VerticalAnchor,
        vp: VerticalPosition,
    ) -> DrawingAnchor {
        DrawingAnchor {
            horizontal: AnchorHorizontal {
                relative_from: h,
                position: hp,
            },
            vertical: AnchorVertical {
                relative_from: v,
                position: vp,
            },
            wrap: WrapMode::None,
            wrap_text: None,
            wrap_distances: Default::default(),
            wrap_polygon: None,
            behind_doc: false,
            allow_overlap: true,
        }
    }

    #[test]
    fn page_relative_offset_resolves_to_the_absolute_page_point() {
        let a = anchor(
            HorizontalAnchor::Page,
            HorizontalPosition::Offset(914_400),
            VerticalAnchor::Page,
            VerticalPosition::Offset(1_828_800),
        );
        let extent = Extent {
            width_emu: 914_400,
            height_emu: 914_400,
        };
        let geometry = AnchorGeometry::from_config(&config());
        let refs = AnchorRefs::new(geometry, Rect::default(), geometry.margin_box());
        let rect = resolve_anchor_rect(&a, extent, &refs);
        assert_eq!(rect.origin, Point::new(Twip(1_440), Twip(2_880)));
        assert_eq!(rect.size, Size::new(Twip(1_440), Twip(1_440)));
    }

    #[test]
    fn center_alignment_centers_within_the_margin_box() {
        let a = anchor(
            HorizontalAnchor::Margin,
            HorizontalPosition::Align(HorizontalAlign::Center),
            VerticalAnchor::Page,
            VerticalPosition::Offset(0),
        );
        let extent = Extent {
            width_emu: 635_000,
            height_emu: 100,
        };
        let geometry = AnchorGeometry::from_config(&config());
        let refs = AnchorRefs::new(geometry, Rect::default(), geometry.margin_box());
        let rect = resolve_anchor_rect(&a, extent, &refs);
        assert_eq!(rect.origin.x, Twip(5_620));
    }

    #[test]
    fn top_and_bottom_margin_frames_are_the_physical_margin_strips() {
        let geometry = AnchorGeometry::from_config(&config());
        let refs = AnchorRefs::new(geometry, Rect::default(), geometry.margin_box());
        let extent = Extent {
            width_emu: 63_500,
            height_emu: 457_200,
        };
        let top = anchor(
            HorizontalAnchor::Page,
            HorizontalPosition::Offset(0),
            VerticalAnchor::TopMargin,
            VerticalPosition::Align(VerticalAlign::Bottom),
        );
        let bottom = anchor(
            HorizontalAnchor::Page,
            HorizontalPosition::Offset(0),
            VerticalAnchor::BottomMargin,
            VerticalPosition::Align(VerticalAlign::Top),
        );
        assert_eq!(
            resolve_anchor_rect(&top, extent, &refs).origin.y,
            Twip(720),
            "bottom alignment in the 1,440-twip top strip subtracts the float height"
        );
        assert_eq!(
            resolve_anchor_rect(&bottom, extent, &refs).origin.y,
            Twip(14_400),
            "the bottom strip begins one margin above the page edge"
        );
    }

    fn ident_transform(w: i64, h: i64) -> GroupTransform {
        GroupTransform {
            offset: PointEmu { x_emu: 0, y_emu: 0 },
            extent: Extent {
                width_emu: w,
                height_emu: h,
            },
            child_offset: PointEmu { x_emu: 0, y_emu: 0 },
            child_extent: Extent {
                width_emu: w,
                height_emu: h,
            },
            flip_h: false,
            flip_v: false,
            rotation: None,
        }
    }

    #[test]
    fn a_group_child_is_placed_at_group_origin_plus_its_own_offset_and_sized_by_its_own_extent() {
        let group = WordprocessingGroup {
            hyperlink: None,
            id: NodeId::from_parts(1, 1).unwrap(),
            anchor: None,
            relative_height: None,
            extent: Extent {
                width_emu: 6_350_000,
                height_emu: 6_350_000,
            },
            transform: ident_transform(6_350_000, 6_350_000),
            children: Vec::new(),
        };
        let mapper = GroupMapper::root(&group);
        let rect = mapper.child_rect(
            Point::new(Twip(1_000), Twip(2_000)),
            PointEmu {
                x_emu: 635_000,
                y_emu: 1_270_000,
            },
            Extent {
                width_emu: 1_270_000,
                height_emu: 635_000,
            },
        );
        assert_eq!(rect.origin, Point::new(Twip(2_000), Twip(4_000)));
        assert_eq!(rect.size, Size::new(Twip(2_000), Twip(1_000)));
    }

    #[test]
    fn a_nested_group_composes_its_parent_translation() {
        let parent = WordprocessingGroup {
            hyperlink: None,
            id: NodeId::from_parts(1, 1).unwrap(),
            anchor: None,
            relative_height: None,
            extent: Extent {
                width_emu: 2_000_000,
                height_emu: 800_000,
            },
            transform: ident_transform(2_000_000, 800_000),
            children: Vec::new(),
        };
        let mut nested = parent.clone();
        nested.id = NodeId::from_parts(2, 1).unwrap();
        nested.transform = GroupTransform {
            offset: PointEmu {
                x_emu: 28_050,
                y_emu: 112_196,
            },
            extent: Extent {
                width_emu: 1_917_065,
                height_emu: 476_885,
            },
            child_offset: PointEmu { x_emu: 0, y_emu: 0 },
            child_extent: Extent {
                width_emu: 1_917_065,
                height_emu: 476_885,
            },
            flip_h: false,
            flip_v: false,
            rotation: None,
        };
        let mapper = GroupMapper::root(&parent).compose(&nested);
        let rect = mapper.child_rect(
            Point::new(Twip::ZERO, Twip::ZERO),
            PointEmu { x_emu: 0, y_emu: 0 },
            Extent {
                width_emu: 1_917_065,
                height_emu: 476_885,
            },
        );
        assert_eq!(rect.origin, Point::new(Twip(44), Twip(177)));
        assert_eq!(rect.size, Size::new(Twip(3_019), Twip(751)));
    }
}
