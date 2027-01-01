use misty_office::docs::layout::anchor::place_floats;
use misty_office::docs::layout::block::BlockFragment;
use misty_office::docs::layout::compose::compose_page;
use misty_office::docs::layout::display::{
    Fill as DisplayFill, PaintItem, ShapeGeometry as DisplayShapeGeometry,
};
use misty_office::docs::layout::flow::{build_galley, build_galley_cached, flow_header_footer};
use misty_office::docs::layout::incremental::{DirtySet, GalleyCache};
use misty_office::docs::layout::page::{AnchorContent, Page};
use misty_office::docs::layout::paginate::{
    PageConfig, paginate, resolve_anchored_fields, resolve_fields,
};
use misty_office::docs::layout::running::{
    HeaderFooter as RunningBand, RunningContent, place_running_content,
};
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::layout::text::FieldKind;
use misty_office::docs::layout::units::{Point, Size, Twip};
use misty_office::docs::model::NodeId;
use misty_office::docs::model::v1::WrapSide;
use misty_office::docs::model::v1::{
    AnchorHorizontal, AnchorVertical, AnchoredDrawing, BlockNode, CellVerticalAlignment,
    DefinitionMap, Definitions, Document, DrawingAnchor, Extent, Field, GridColumn,
    HeaderFooter as ModelHeaderFooter, HeaderFooterId, HeightRule, HorizontalAlign,
    HorizontalAnchor, HorizontalPosition, InlineNode, MediaId, MediaReference, PageMargins,
    PageSize, Paragraph, ParagraphProperties, RowHeight, Run, RunProperties, SectionBoundary,
    SectionColumns, SectionId, Table, TableCell, TableCellProperties, TableProperties, TableRow,
    TableRowProperties, VerticalAnchor, VerticalMerge, VerticalPosition, WrapDistances, WrapMode,
};

fn endpoints(commands: &[misty_office::docs::layout::display::PathCommand]) -> Vec<Point> {
    commands
        .iter()
        .filter_map(|command| command.endpoint())
        .collect()
}

fn closes(commands: &[misty_office::docs::layout::display::PathCommand]) -> bool {
    commands.last() == Some(&misty_office::docs::layout::display::PathCommand::Close)
}

fn first_path(paths: &[misty_office::docs::layout::page::AnchorPath]) -> (Vec<Point>, bool) {
    let commands = &paths.first().expect("at least one path").commands;
    (endpoints(commands), closes(commands))
}

fn corner_radius(content: &AnchorContent) -> Twip {
    use misty_office::docs::layout::display::PathCommand;
    let AnchorContent::Path { paths, .. } = content else {
        panic!("expected a roundRect path, got {content:?}");
    };
    let commands = &paths[0].commands;
    let Some(PathCommand::MoveTo { point: start }) = commands.first() else {
        panic!("a path begins with a move: {commands:?}");
    };
    let Some(PathCommand::CubicTo { point: corner, .. }) = commands.get(1) else {
        panic!("a roundRect's first segment is its top-left arc: {commands:?}");
    };
    Twip(corner.x.raw() - start.x.raw())
}

#[track_caller]
fn assert_same_outline(actual: &[Point], expected: &[Point]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?} vs {expected:?}");
    let matches = (0..expected.len()).any(|shift| {
        (0..expected.len()).all(|index| actual[(index + shift) % actual.len()] == expected[index])
    });
    assert!(
        matches,
        "not the same outline in the same order:\n actual   {actual:?}\n expected {expected:?}"
    );
}

fn node(id: u64) -> NodeId {
    NodeId::from_parts(id, 1).unwrap()
}

fn config() -> PageConfig {
    PageConfig {
        section: SectionId::new(node(9)),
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

fn media_defs() -> (MediaId, Definitions) {
    let media_id = MediaId::new(node(70));
    let mut media = DefinitionMap::default();
    media.insert(
        media_id,
        MediaReference {
            relationship_id: "rId7".to_owned(),
            media_type: "image/png".to_owned(),
            part_name: "word/media/image1.png".to_owned(),
        },
    );
    (
        media_id,
        Definitions {
            media,
            ..Definitions::default()
        },
    )
}

fn run(id: u64, text: &str) -> InlineNode {
    InlineNode::Run(Run {
        id: node(id),
        properties: RunProperties::default().into(),
        text: text.to_owned(),
    })
}

fn anchored(id: u64, media: MediaId, h_offset: i64, v_offset: i64, behind_doc: bool) -> InlineNode {
    InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
        hyperlink: None,
        opacity: None,
        id: node(id),
        media,
        extent: Extent {
            width_emu: 914_400,
            height_emu: 914_400,
        },
        anchor: DrawingAnchor {
            horizontal: AnchorHorizontal {
                relative_from: HorizontalAnchor::Page,
                position: HorizontalPosition::Offset(h_offset),
            },
            vertical: AnchorVertical {
                relative_from: VerticalAnchor::Page,
                position: VerticalPosition::Offset(v_offset),
            },
            wrap: WrapMode::None,
            wrap_text: None,
            wrap_distances: Default::default(),
            wrap_polygon: None,
            behind_doc,
            allow_overlap: true,
        },
        descr: Some("A floating logo".to_owned()),
        relative_height: None,
        crop: None,
        border: None,
        flip_h: false,
        flip_v: false,
        rotation: None,
    }))
}

#[test]
fn an_anchored_drawing_composes_at_its_resolved_page_rect() {
    let (media_id, definitions) = media_defs();
    let para = BlockNode::Paragraph(Paragraph {
        id: node(10),
        properties: ParagraphProperties::default().into(),
        inlines: vec![
            run(11, "Body text"),
            anchored(12, media_id, 914_400, 1_828_800, false),
        ],
    });
    let doc = Document::new(node(1), vec![para], definitions).unwrap();

    let shaper = ParleyShaper::new();
    let cfg = config();
    let galley = build_galley(&doc, &shaper, cfg.content_area().size.width);

    let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
        panic!("expected a paragraph fragment");
    };
    assert!(
        lines.lines.iter().all(|line| line.images.is_empty()),
        "an anchored drawing must not consume an inline line box"
    );

    let mut layout = paginate(&galley, &cfg);
    place_floats(&mut layout, &doc, &shaper, &cfg);

    let page = &layout.pages[0];
    assert_eq!(page.anchored.len(), 1);
    assert_eq!(
        page.anchored[0].rect.origin,
        Point::new(Twip(1_440), Twip(2_880))
    );
    assert_eq!(
        page.anchored[0].rect.size,
        Size::new(Twip(1_440), Twip(1_440))
    );
    assert_eq!(page.anchored[0].descr.as_deref(), Some("A floating logo"));

    let list = compose_page(page);
    let rect = list
        .items
        .iter()
        .find_map(|item| match item {
            PaintItem::Image { media, rect, .. } if media == "word/media/image1.png" => Some(*rect),
            _ => None,
        })
        .expect("an anchored image paint item");
    assert_eq!(rect.origin, Point::new(Twip(1_440), Twip(2_880)));
}

#[test]
fn a_non_integral_emu_anchor_rounds_rather_than_truncates() {
    let (media_id, definitions) = media_defs();
    let drawing = InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
        hyperlink: None,
        opacity: None,
        id: node(12),
        media: media_id,
        extent: Extent {
            width_emu: 1_000_000,
            height_emu: 1_000_000,
        },
        anchor: DrawingAnchor {
            horizontal: AnchorHorizontal {
                relative_from: HorizontalAnchor::Page,
                position: HorizontalPosition::Offset(1_000_000),
            },
            vertical: AnchorVertical {
                relative_from: VerticalAnchor::Page,
                position: VerticalPosition::Offset(400_000),
            },
            wrap: WrapMode::None,
            wrap_text: None,
            wrap_distances: Default::default(),
            wrap_polygon: None,
            behind_doc: false,
            allow_overlap: true,
        },
        descr: None,
        relative_height: None,
        crop: None,
        border: None,
        flip_h: false,
        flip_v: false,
        rotation: None,
    }));
    let para = BlockNode::Paragraph(Paragraph {
        id: node(10),
        properties: ParagraphProperties::default().into(),
        inlines: vec![run(11, "Body text"), drawing],
    });
    let doc = Document::new(node(1), vec![para], definitions).unwrap();

    let shaper = ParleyShaper::new();
    let cfg = config();
    let galley = build_galley(&doc, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_floats(&mut layout, &doc, &shaper, &cfg);

    let placed = &layout.pages[0].anchored[0];
    assert_eq!(placed.rect.origin, Point::new(Twip(1_575), Twip(630)));
    assert_eq!(placed.rect.size, Size::new(Twip(1_575), Twip(1_575)));
}

#[test]
fn a_rotated_group_turns_its_children_about_the_group_centre() {
    let (_media_id, definitions) = media_defs();
    let group_extent = Extent {
        width_emu: 1_828_800,
        height_emu: 914_400,
    };
    let child_extent = Extent {
        width_emu: 914_400,
        height_emu: 914_400,
    };
    let child = GroupChild::Shape(GroupShape {
        hyperlink: None,
        id: node(31),
        offset: PointEmu { x_emu: 0, y_emu: 0 },
        extent: child_extent,
        geometry: ShapeGeometry::Rectangle,
        preset: None,
        adjustments: Vec::new(),
        path: None,
        fill: None,
        stroke: None,
        flip_h: false,
        flip_v: false,
        rotation: None,
        shadow: None,
    });
    let group_with = |rotation: Option<i32>| {
        InlineNode::Group(Box::new(WordprocessingGroup {
            hyperlink: None,
            id: node(30),
            anchor: Some(page_anchor(914_400, 914_400)),
            relative_height: None,
            extent: group_extent,
            transform: GroupTransform {
                offset: PointEmu { x_emu: 0, y_emu: 0 },
                extent: group_extent,
                child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                child_extent: group_extent,
                flip_h: false,
                flip_v: false,
                rotation,
            },
            children: vec![child.clone()],
        }))
    };

    let place = |rotation: Option<i32>| {
        let para = BlockNode::Paragraph(Paragraph {
            id: node(10),
            properties: ParagraphProperties::default().into(),
            inlines: vec![run(11, "Body text"), group_with(rotation)],
        });
        let doc = Document::new(node(1), vec![para], definitions.clone()).unwrap();
        let shaper = ParleyShaper::new();
        let cfg = config();
        let galley = build_galley(&doc, &shaper, cfg.content_area().size.width);
        let mut layout = paginate(&galley, &cfg);
        place_floats(&mut layout, &doc, &shaper, &cfg);
        let placed = &layout.pages[0].anchored[0];
        (placed.rect, placed.transform)
    };

    let (rect, transform) = place(None);
    assert_eq!(rect.origin, Point::new(Twip(1_440), Twip(1_440)));
    assert_eq!(rect.size, Size::new(Twip(1_440), Twip(1_440)));
    assert!(
        transform.is_none(),
        "an unrotated group must add no transform"
    );

    let (rect, transform) = place(Some(90 * 60_000));
    assert_eq!(
        rect.origin,
        Point::new(Twip(2_160), Twip(720)),
        "the child's rect must move to where the group rotation sends its centre"
    );
    assert_eq!(
        rect.size,
        Size::new(Twip(1_440), Twip(1_440)),
        "size is rigid"
    );
    let transform = transform.expect("a rotated group must give its child a transform");
    assert_eq!(transform.rotation, 90 * 60_000);
    assert!(!transform.flip_h && !transform.flip_v);
    assert_eq!(
        transform.center,
        Point::new(Twip(2_880), Twip(1_440)),
        "the painter must turn the child about its NEW centre"
    );
}

#[test]
fn behind_doc_controls_the_paint_order_relative_to_text() {
    let (media_id, definitions) = media_defs();
    let para = BlockNode::Paragraph(Paragraph {
        id: node(10),
        properties: ParagraphProperties::default().into(),
        inlines: vec![
            run(11, "Body text"),
            anchored(12, media_id, 0, 0, true),
            anchored(13, media_id, 100, 100, false),
        ],
    });
    let doc = Document::new(node(1), vec![para], definitions).unwrap();

    let shaper = ParleyShaper::new();
    let cfg = config();
    let galley = build_galley(&doc, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_floats(&mut layout, &doc, &shaper, &cfg);

    let list = compose_page(&layout.pages[0]);
    let first_image = list
        .items
        .iter()
        .position(|item| matches!(item, PaintItem::Image { .. }))
        .expect("a behind-doc image paints first");
    let glyphs = list
        .items
        .iter()
        .position(|item| matches!(item, PaintItem::Glyphs { .. }))
        .expect("the body text glyphs");
    let last_image = list
        .items
        .iter()
        .rposition(|item| matches!(item, PaintItem::Image { .. }))
        .expect("an in-front image paints last");

    assert!(
        first_image < glyphs,
        "the behindDoc image paints before (behind) the text"
    );
    assert!(
        glyphs < last_image,
        "the in-front image paints after (above) the text"
    );
}

use misty_office::docs::model::v1::{
    Fill, GroupChild, GroupPicture, GroupShape, GroupTextBox, GroupTransform, PointEmu, Rgba,
    ShapeAdjustment, ShapeGeometry, ShapeStroke, TextBox, TextBoxAutoFit, TextBoxBodyProperties,
    TextBoxHorizontalOverflow, TextBoxInsets, TextBoxVerticalAnchor, TextBoxVerticalOverflow,
    WordprocessingGroup,
};

fn page_anchor(h: i64, v: i64) -> DrawingAnchor {
    DrawingAnchor {
        horizontal: AnchorHorizontal {
            relative_from: HorizontalAnchor::Page,
            position: HorizontalPosition::Offset(h),
        },
        vertical: AnchorVertical {
            relative_from: VerticalAnchor::Page,
            position: VerticalPosition::Offset(v),
        },
        wrap: WrapMode::None,
        wrap_text: None,
        wrap_distances: Default::default(),
        wrap_polygon: None,
        behind_doc: false,
        allow_overlap: true,
    }
}

fn paragraph_anchor() -> DrawingAnchor {
    DrawingAnchor {
        horizontal: AnchorHorizontal {
            relative_from: HorizontalAnchor::Page,
            position: HorizontalPosition::Offset(0),
        },
        vertical: AnchorVertical {
            relative_from: VerticalAnchor::Paragraph,
            position: VerticalPosition::Offset(0),
        },
        wrap: WrapMode::None,
        wrap_text: None,
        wrap_distances: Default::default(),
        wrap_polygon: None,
        behind_doc: false,
        allow_overlap: true,
    }
}

fn top_bottom_anchor(bottom_twips: i64) -> DrawingAnchor {
    DrawingAnchor {
        horizontal: AnchorHorizontal {
            relative_from: HorizontalAnchor::Column,
            position: HorizontalPosition::Offset(0),
        },
        vertical: AnchorVertical {
            relative_from: VerticalAnchor::Paragraph,
            position: VerticalPosition::Offset(0),
        },
        wrap: WrapMode::TopAndBottom,
        wrap_text: None,
        wrap_distances: WrapDistances {
            bottom_emu: bottom_twips * 635,
            ..WrapDistances::default()
        },
        wrap_polygon: None,
        behind_doc: false,
        allow_overlap: true,
    }
}

fn top_bottom_drawing(id: u64, media: MediaId, height_twips: i64, bottom_twips: i64) -> InlineNode {
    InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
        hyperlink: None,
        opacity: None,
        id: node(id),
        media,
        extent: Extent {
            width_emu: 63_500,
            height_emu: height_twips * 635,
        },
        anchor: top_bottom_anchor(bottom_twips),
        descr: None,
        relative_height: None,
        crop: None,
        border: None,
        flip_h: false,
        flip_v: false,
        rotation: None,
    }))
}

fn anchored_at_paragraph(id: u64, media: MediaId) -> InlineNode {
    InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
        hyperlink: None,
        opacity: None,
        id: node(id),
        media,
        extent: Extent {
            width_emu: 63_500,
            height_emu: 63_500,
        },
        anchor: paragraph_anchor(),
        descr: None,
        relative_height: None,
        crop: None,
        border: None,
        flip_h: false,
        flip_v: false,
        rotation: None,
    }))
}

fn anchored_at_column_right(id: u64, media: MediaId) -> InlineNode {
    InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
        hyperlink: None,
        opacity: None,
        id: node(id),
        media,
        extent: Extent {
            width_emu: 635_000,
            height_emu: 63_500,
        },
        anchor: DrawingAnchor {
            horizontal: AnchorHorizontal {
                relative_from: HorizontalAnchor::Column,
                position: HorizontalPosition::Align(HorizontalAlign::Right),
            },
            vertical: AnchorVertical {
                relative_from: VerticalAnchor::Paragraph,
                position: VerticalPosition::Offset(0),
            },
            wrap: WrapMode::None,
            wrap_text: None,
            wrap_distances: WrapDistances::default(),
            wrap_polygon: None,
            behind_doc: false,
            allow_overlap: true,
        },
        descr: None,
        relative_height: None,
        crop: None,
        border: None,
        flip_h: false,
        flip_v: false,
        rotation: None,
    }))
}

fn anchored_at_page_right(id: u64, media: MediaId) -> InlineNode {
    InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
        hyperlink: None,
        opacity: None,
        id: node(id),
        media,
        extent: Extent {
            width_emu: 635_000,
            height_emu: 63_500,
        },
        anchor: DrawingAnchor {
            horizontal: AnchorHorizontal {
                relative_from: HorizontalAnchor::Page,
                position: HorizontalPosition::Align(HorizontalAlign::Right),
            },
            vertical: AnchorVertical {
                relative_from: VerticalAnchor::Paragraph,
                position: VerticalPosition::Offset(0),
            },
            wrap: WrapMode::None,
            wrap_text: None,
            wrap_distances: WrapDistances::default(),
            wrap_polygon: None,
            behind_doc: false,
            allow_overlap: true,
        },
        descr: None,
        relative_height: None,
        crop: None,
        border: None,
        flip_h: false,
        flip_v: false,
        rotation: None,
    }))
}

#[test]
fn a_paragraph_relative_anchor_gets_implicit_keep_with_next() {
    let (media_id, definitions) = media_defs();
    let blocks = vec![
        BlockNode::Paragraph(Paragraph {
            id: node(10),
            properties: ParagraphProperties::default().into(),
            inlines: vec![anchored_at_paragraph(11, media_id), run(12, "Title line 1")],
        }),
        BlockNode::Paragraph(Paragraph {
            id: node(13),
            properties: ParagraphProperties::default().into(),
            inlines: vec![run(14, "Title line 2")],
        }),
        BlockNode::Paragraph(Paragraph {
            id: node(15),
            properties: ParagraphProperties::default().into(),
            inlines: vec![anchored(16, media_id, 0, 5_000, false), run(17, "Body")],
        }),
        BlockNode::Paragraph(Paragraph {
            id: node(18),
            properties: ParagraphProperties::default().into(),
            inlines: vec![wrapping_at_paragraph(19, media_id), run(20, "Wrapped")],
        }),
    ];
    let doc = Document::new(node(1), blocks, definitions).unwrap();
    let shaper = ParleyShaper::new();
    let galley = build_galley(&doc, &shaper, config().content_area().size.width);

    let keep_next = |index: usize| {
        let BlockFragment::Paragraph { break_control, .. } = &galley[index] else {
            panic!("expected a paragraph fragment");
        };
        break_control.keep_next
    };
    assert!(
        keep_next(0),
        "a paragraph-anchored wrapNone overlay keeps with the next paragraph"
    );
    assert!(!keep_next(1), "a plain paragraph is unaffected");
    assert!(
        !keep_next(2),
        "a page-anchored float floats independently and is not kept"
    );
    assert!(
        !keep_next(3),
        "a wrapping (wrapSquare) side float is a flow element and is not kept"
    );
}

fn wrapping_at_paragraph(id: u64, media: MediaId) -> InlineNode {
    let InlineNode::AnchoredDrawing(mut drawing) = anchored_at_paragraph(id, media) else {
        unreachable!("anchored_at_paragraph builds an anchored drawing");
    };
    drawing.anchor.wrap = WrapMode::Square;
    InlineNode::AnchoredDrawing(drawing)
}

fn one_cell_table(
    table_id: u64,
    row_id: u64,
    cell_id: u64,
    paragraph_id: u64,
    inlines: Vec<InlineNode>,
) -> BlockNode {
    BlockNode::Table(Box::new(Table {
        id: node(table_id),
        grid: vec![GridColumn {
            width_twips: Some(4_000),
        }],
        grid_change: None,
        properties: TableProperties::default(),
        rows: vec![TableRow {
            id: node(row_id),
            properties: TableRowProperties::default(),
            cells: vec![TableCell {
                id: node(cell_id),
                properties: TableCellProperties::default(),
                blocks: vec![BlockNode::Paragraph(Paragraph {
                    id: node(paragraph_id),
                    properties: ParagraphProperties::default().into(),
                    inlines,
                })],
            }],
        }],
    }))
}

fn assert_top_bottom_barrier(fragment: &BlockFragment, expected: Twip) {
    let BlockFragment::Paragraph { lines, .. } = fragment else {
        panic!("expected a paragraph fragment");
    };
    assert!(lines.lines.len() >= 2, "barrier plus visible text line");
    let barrier = &lines.lines[0];
    assert_eq!(barrier.height, expected);
    assert!(barrier.runs.is_empty());
    assert!(barrier.images.is_empty());
    assert!(barrier.text_boxes.is_empty());
    assert!(barrier.fields.is_empty());
    assert!(
        lines.lines[1]
            .runs
            .iter()
            .all(|run| run.origin.y.raw() >= expected.raw()),
        "visible text begins below the non-painting float exclusion"
    );
}

#[test]
fn top_and_bottom_reflow_coalesces_pictures_text_boxes_and_groups() {
    let (media_id, definitions) = media_defs();
    let text_box = InlineNode::TextBox(Box::new(TextBox {
        hyperlink: None,
        id: node(20),
        anchor: Some(top_bottom_anchor(0)),
        relative_height: None,
        extent: Some(Extent {
            width_emu: 127_000,
            height_emu: 200 * 635,
        }),
        fill: None,
        border: None,
        body_properties: Default::default(),
        blocks: vec![BlockNode::Paragraph(Paragraph {
            id: node(21),
            properties: ParagraphProperties::default().into(),
            inlines: vec![run(22, "inside")],
        })],
        shadow: None,
    }));
    let group_extent = Extent {
        width_emu: 127_000,
        height_emu: 300 * 635,
    };
    let group = InlineNode::Group(Box::new(WordprocessingGroup {
        hyperlink: None,
        id: node(30),
        anchor: Some(top_bottom_anchor(50)),
        relative_height: None,
        extent: group_extent,
        transform: GroupTransform {
            offset: PointEmu { x_emu: 0, y_emu: 0 },
            extent: group_extent,
            child_offset: PointEmu { x_emu: 0, y_emu: 0 },
            child_extent: group_extent,
            flip_h: false,
            flip_v: false,
            rotation: None,
        },
        children: vec![GroupChild::Shape(GroupShape {
            hyperlink: None,
            id: node(31),
            offset: PointEmu { x_emu: 0, y_emu: 0 },
            extent: group_extent,
            geometry: ShapeGeometry::Rectangle,
            preset: None,
            adjustments: Vec::new(),
            path: None,
            fill: None,
            stroke: None,
            flip_h: false,
            flip_v: false,
            rotation: None,
            shadow: None,
        })],
    }));
    let paragraph = BlockNode::Paragraph(Paragraph {
        id: node(10),
        properties: ParagraphProperties::default().into(),
        inlines: vec![
            run(11, "Body text"),
            top_bottom_drawing(12, media_id, 100, 20),
            text_box,
            group,
        ],
    });
    let document = Document::new(node(1), vec![paragraph], definitions).unwrap();

    let shaper = ParleyShaper::new();
    let galley = build_galley(&document, &shaper, config().content_area().size.width);

    assert_top_bottom_barrier(&galley[0], Twip(350));
    let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
        unreachable!();
    };
    assert_eq!(
        lines.lines.len(),
        2,
        "overlapping exclusions take their maximum instead of summing"
    );
}

#[test]
fn wrap_clearance_changes_invalidate_the_paragraph_cache() {
    let document = |height_twips| {
        let (media_id, definitions) = media_defs();
        let paragraph = BlockNode::Paragraph(Paragraph {
            id: node(10),
            properties: ParagraphProperties::default().into(),
            inlines: vec![
                run(11, "cached"),
                top_bottom_drawing(12, media_id, height_twips, 0),
            ],
        });
        Document::new(node(1), vec![paragraph], definitions).unwrap()
    };
    let first = document(100);
    let second = document(250);
    let shaper = ParleyShaper::new();
    let width = config().content_area().size.width;
    let mut cache = GalleyCache::default();
    let first_galley =
        build_galley_cached(&first, &shaper, width, &mut cache, &DirtySet::everything());
    assert_top_bottom_barrier(&first_galley[0], Twip(100));

    let second_galley = build_galley_cached(&second, &shaper, width, &mut cache, &DirtySet::new());
    assert_top_bottom_barrier(&second_galley[0], Twip(250));
    assert_eq!(
        second_galley,
        build_galley(&second, &shaper, width),
        "the cached path matches a fresh layout after exclusion geometry changes"
    );
}

#[test]
fn unsupported_wrap_frames_remain_flow_neutral() {
    let (media_id, definitions) = media_defs();
    let mut square = top_bottom_drawing(12, media_id, 1_440, 100);
    let InlineNode::AnchoredDrawing(square_drawing) = &mut square else {
        unreachable!();
    };
    square_drawing.anchor.wrap = WrapMode::Square;

    let mut page_relative = top_bottom_drawing(13, media_id, 1_440, 100);
    let InlineNode::AnchoredDrawing(page_relative_drawing) = &mut page_relative else {
        unreachable!();
    };
    page_relative_drawing.anchor.vertical.relative_from = VerticalAnchor::Page;
    let paragraph = BlockNode::Paragraph(Paragraph {
        id: node(10),
        properties: ParagraphProperties::default().into(),
        inlines: vec![run(11, "unchanged"), square, page_relative],
    });
    let document = Document::new(node(1), vec![paragraph], definitions).unwrap();

    let shaper = ParleyShaper::new();
    let galley = build_galley(&document, &shaper, config().content_area().size.width);
    let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
        panic!("expected a paragraph");
    };
    assert_eq!(
        lines.lines.len(),
        1,
        "square and page-relative exclusions wait for the bounded page-level pass"
    );
}

#[test]
fn top_and_bottom_reflow_survives_an_inline_wrapper_inside_a_table_cell() {
    use misty_office::docs::model::v1::{Hyperlink, HyperlinkTarget, InternalTarget};

    let (media_id, definitions) = media_defs();
    let wrapped_float = InlineNode::Hyperlink(Box::new(Hyperlink {
        id: node(45),
        target: HyperlinkTarget::Internal(InternalTarget {
            anchor: "bookmark".to_owned(),
        }),
        tooltip: None,
        inlines: vec![top_bottom_drawing(46, media_id, 1_440, 100)],
        history: false,
    }));
    let table = one_cell_table(40, 41, 42, 43, vec![run(44, "cell text"), wrapped_float]);
    let document = Document::new(node(1), vec![table], definitions).unwrap();

    let shaper = ParleyShaper::new();
    let galley = build_galley(&document, &shaper, config().content_area().size.width);
    let BlockFragment::TableRow { cells, .. } = &galley[0] else {
        panic!("expected the table row");
    };

    assert_top_bottom_barrier(&cells[0].blocks[0], Twip(1_540));
}

#[test]
fn top_and_bottom_reflow_repeats_in_both_headers_and_footers() {
    let (media_id, definitions) = media_defs();
    let header_block = BlockNode::Paragraph(Paragraph {
        id: node(60),
        properties: ParagraphProperties::default().into(),
        inlines: vec![run(61, "header"), top_bottom_drawing(62, media_id, 200, 20)],
    });
    let footer_block = BlockNode::Paragraph(Paragraph {
        id: node(70),
        properties: ParagraphProperties::default().into(),
        inlines: vec![run(71, "footer"), top_bottom_drawing(72, media_id, 300, 30)],
    });
    let body = vec![
        BlockNode::Paragraph(Paragraph {
            id: node(80),
            properties: ParagraphProperties::default().into(),
            inlines: vec![run(81, "page one")],
        }),
        BlockNode::Paragraph(Paragraph {
            id: node(82),
            properties: ParagraphProperties {
                page_break_before: Some(true),
                ..ParagraphProperties::default()
            }
            .into(),
            inlines: vec![run(83, "page two")],
        }),
    ];
    let document = Document::new(node(1), body, definitions).unwrap();
    let shaper = ParleyShaper::new();
    let header = flow_header_footer(
        &document,
        &[header_block],
        &shaper,
        config().content_area().size.width,
    );
    let footer = flow_header_footer(
        &document,
        &[footer_block],
        &shaper,
        config().content_area().size.width,
    );
    assert_top_bottom_barrier(&header[0], Twip(220));
    assert_top_bottom_barrier(&footer[0], Twip(330));

    let running = RunningContent {
        header: RunningBand {
            default: header,
            ..RunningBand::default()
        },
        footer: RunningBand {
            default: footer,
            ..RunningBand::default()
        },
        ..RunningContent::default()
    };
    let mut cfg = config();
    let (header_height, footer_height) = running.band_heights();
    cfg.header_height = header_height;
    cfg.footer_height = footer_height;
    let galley = build_galley(&document, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_running_content(&mut layout, &running, &cfg);

    assert_eq!(layout.pages.len(), 2);
    for page in &layout.pages {
        assert_top_bottom_barrier(&page.header[0].fragment, Twip(220));
        assert_top_bottom_barrier(&page.footer[0].fragment, Twip(330));
    }
}

#[test]
fn a_float_in_a_body_table_cell_uses_the_nested_paragraph_on_its_actual_page() {
    let (media_id, definitions) = media_defs();
    let first = BlockNode::Paragraph(Paragraph {
        id: node(10),
        properties: ParagraphProperties::default().into(),
        inlines: vec![run(11, "page one")],
    });
    let page_two = BlockNode::Paragraph(Paragraph {
        id: node(20),
        properties: ParagraphProperties {
            page_break_before: Some(true),
            ..ParagraphProperties::default()
        }
        .into(),
        inlines: vec![run(21, "page two")],
    });
    let table = one_cell_table(
        30,
        31,
        32,
        40,
        vec![run(41, "cell"), anchored_at_paragraph(42, media_id)],
    );
    let doc = Document::new(node(1), vec![first, page_two, table], definitions).unwrap();

    let shaper = ParleyShaper::new();
    let cfg = config();
    let galley = build_galley(&doc, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_floats(&mut layout, &doc, &shaper, &cfg);

    assert_eq!(layout.pages.len(), 2);
    assert!(
        layout.pages[0].anchored.is_empty(),
        "the nested float must not fall back to page zero"
    );
    assert_eq!(layout.pages[1].anchored.len(), 1);

    let placed_row = layout.pages[1]
        .placed
        .iter()
        .find(|placed| matches!(placed.fragment, BlockFragment::TableRow { id, .. } if id == node(31)))
        .expect("the table row is placed on page two");
    let BlockFragment::TableRow { cells, .. } = &placed_row.fragment else {
        unreachable!()
    };
    let row_height = placed_row.fragment.height();
    let expected_y =
        placed_row.rect.origin.y + cells[0].content_y_offset(cells[0].box_height(row_height));
    assert_eq!(
        layout.pages[1].anchored[0].rect.origin.y, expected_y,
        "paragraph-relative placement includes the table cell content offset"
    );
}

#[test]
fn a_column_relative_float_in_a_nested_cell_uses_the_containing_flow_column() {
    let (media_id, definitions) = media_defs();
    let inner = one_cell_table(
        600,
        601,
        602,
        603,
        vec![
            run(604, "nested cell"),
            anchored_at_column_right(605, media_id),
        ],
    );
    let outer = BlockNode::Table(Box::new(Table {
        id: node(500),
        grid: vec![GridColumn {
            width_twips: Some(4_000),
        }],
        grid_change: None,
        properties: TableProperties::default(),
        rows: vec![TableRow {
            id: node(501),
            properties: TableRowProperties::default(),
            cells: vec![TableCell {
                id: node(502),
                properties: TableCellProperties::default(),
                blocks: vec![inner],
            }],
        }],
    }));
    let doc = Document::new(node(1), vec![outer], definitions).unwrap();

    let shaper = ParleyShaper::new();
    let cfg = config();
    let galley = build_galley(&doc, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    let placed_outer_row = layout.pages[0]
        .placed
        .iter_mut()
        .find(|placed| {
            matches!(
                placed.fragment,
                BlockFragment::TableRow { id, .. } if id == node(501)
            )
        })
        .expect("the outer row");
    placed_outer_row.rect.origin.x = Twip(5_000);
    placed_outer_row.rect.size.width = Twip(2_000);

    place_floats(&mut layout, &doc, &shaper, &cfg);

    assert_eq!(layout.pages[0].anchored.len(), 1);
    assert_eq!(
        layout.pages[0].anchored[0].rect.origin.x,
        Twip(6_000),
        "right alignment uses column right (7,000) minus the 1,000-twip float"
    );
}

#[test]
fn a_float_in_a_bottom_aligned_vertical_merge_uses_the_full_merged_box() {
    let (media_id, definitions) = media_defs();
    let exact = TableRowProperties {
        height: RowHeight {
            value_twips: Some(1_000),
            rule: Some(HeightRule::Exact),
        },
        ..TableRowProperties::default()
    };
    let table = BlockNode::Table(Box::new(Table {
        id: node(500),
        grid: vec![GridColumn {
            width_twips: Some(4_000),
        }],
        grid_change: None,
        properties: TableProperties::default(),
        rows: vec![
            TableRow {
                id: node(501),
                properties: exact.clone(),
                cells: vec![TableCell {
                    id: node(510),
                    properties: TableCellProperties {
                        vertical_merge: Some(VerticalMerge::Restart),
                        vertical_alignment: Some(CellVerticalAlignment::Bottom),
                        ..TableCellProperties::default()
                    },
                    blocks: vec![BlockNode::Paragraph(Paragraph {
                        id: node(511),
                        properties: ParagraphProperties::default().into(),
                        inlines: vec![run(512, "merged"), anchored_at_paragraph(513, media_id)],
                    })],
                }],
            },
            TableRow {
                id: node(502),
                properties: exact,
                cells: vec![TableCell {
                    id: node(520),
                    properties: TableCellProperties {
                        vertical_merge: Some(VerticalMerge::Continue),
                        ..TableCellProperties::default()
                    },
                    blocks: vec![BlockNode::Paragraph(Paragraph {
                        id: node(521),
                        properties: ParagraphProperties::default().into(),
                        inlines: Vec::new(),
                    })],
                }],
            },
        ],
    }));
    let doc = Document::new(node(1), vec![table], definitions).unwrap();

    let shaper = ParleyShaper::new();
    let cfg = config();
    let galley = build_galley(&doc, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_floats(&mut layout, &doc, &shaper, &cfg);

    assert_eq!(layout.pages.len(), 1);
    assert_eq!(layout.pages[0].anchored.len(), 1);
    let placed_row = &layout.pages[0].placed[0];
    let BlockFragment::TableRow { cells, .. } = &placed_row.fragment else {
        unreachable!()
    };
    let row_height = placed_row.fragment.height();
    let cell_height = cells[0].box_height(row_height);
    assert_eq!(cell_height, Twip(2_000));
    let expected_y = placed_row.rect.origin.y + cells[0].content_y_offset(cell_height);
    assert_eq!(layout.pages[0].anchored[0].rect.origin.y, expected_y);
    assert!(
        expected_y.raw() > placed_row.rect.bottom().raw(),
        "bottom alignment is resolved against both covered rows, not row one"
    );
}

#[test]
fn a_float_in_a_header_table_cell_is_discovered_and_repeated_per_page() {
    let (media_id, mut definitions) = media_defs();
    let header_table = one_cell_table(
        300,
        301,
        302,
        310,
        vec![
            run(311, "header cell"),
            anchored_at_paragraph(312, media_id),
        ],
    );
    definitions.headers.insert(
        HeaderFooterId::new(node(320)),
        ModelHeaderFooter {
            blocks: vec![header_table.clone()],
        },
    );
    let body = vec![
        BlockNode::Paragraph(Paragraph {
            id: node(10),
            properties: ParagraphProperties::default().into(),
            inlines: vec![run(11, "page one")],
        }),
        BlockNode::Paragraph(Paragraph {
            id: node(20),
            properties: ParagraphProperties {
                page_break_before: Some(true),
                ..ParagraphProperties::default()
            }
            .into(),
            inlines: vec![run(21, "page two")],
        }),
    ];
    let doc = Document::new(node(1), body, definitions).unwrap();

    let shaper = ParleyShaper::new();
    let mut cfg = config();
    let header = flow_header_footer(
        &doc,
        &[header_table],
        &shaper,
        cfg.content_area().size.width,
    );
    let running = RunningContent {
        header: RunningBand {
            default: header,
            ..RunningBand::default()
        },
        ..RunningContent::default()
    };
    cfg.header_height = running.band_heights().0;
    let galley = build_galley(&doc, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_running_content(&mut layout, &running, &cfg);
    place_floats(&mut layout, &doc, &shaper, &cfg);

    assert_eq!(layout.pages.len(), 2);
    for page in &layout.pages {
        assert_eq!(
            page.anchored.len(),
            1,
            "the selected header table float repeats on every page"
        );
        let placed_row = page.header.first().expect("the header table row");
        let BlockFragment::TableRow { cells, .. } = &placed_row.fragment else {
            panic!("expected a header table row");
        };
        let row_height = placed_row.fragment.height();
        let expected_y =
            placed_row.rect.origin.y + cells[0].content_y_offset(cells[0].box_height(row_height));
        assert_eq!(page.anchored[0].rect.origin.y, expected_y);
    }
}

#[test]
fn floating_text_box_body_properties_apply_in_both_headers_and_footers() {
    let (_media_id, mut definitions) = media_defs();
    let header_box = InlineNode::TextBox(Box::new(TextBox {
        hyperlink: None,
        id: node(410),
        anchor: Some(paragraph_anchor()),
        relative_height: Some(10),
        extent: Some(Extent {
            width_emu: 1_200 * 635,
            height_emu: 800 * 635,
        }),
        fill: None,
        border: None,
        body_properties: TextBoxBodyProperties {
            insets: TextBoxInsets {
                left_emu: 40 * 635,
                top_emu: 50 * 635,
                right_emu: 60 * 635,
                bottom_emu: 70 * 635,
            },
            vertical_anchor: TextBoxVerticalAnchor::Center,
            horizontal_overflow: TextBoxHorizontalOverflow::Clip,
            vertical_overflow: TextBoxVerticalOverflow::Clip,
            auto_fit: TextBoxAutoFit::None,
            ..TextBoxBodyProperties::default()
        },
        blocks: vec![BlockNode::Paragraph(Paragraph {
            id: node(411),
            properties: ParagraphProperties::default().into(),
            inlines: vec![run(412, "header box")],
        })],
        shadow: None,
    }));
    let footer_box = InlineNode::TextBox(Box::new(TextBox {
        hyperlink: None,
        id: node(420),
        anchor: Some(paragraph_anchor()),
        relative_height: Some(20),
        extent: Some(Extent {
            width_emu: 1_200 * 635,
            height_emu: 635,
        }),
        fill: None,
        border: None,
        body_properties: TextBoxBodyProperties {
            insets: TextBoxInsets {
                left_emu: 80 * 635,
                top_emu: 90 * 635,
                right_emu: 100 * 635,
                bottom_emu: 110 * 635,
            },
            auto_fit: TextBoxAutoFit::Shape,
            ..TextBoxBodyProperties::default()
        },
        blocks: vec![BlockNode::Paragraph(Paragraph {
            id: node(421),
            properties: ParagraphProperties::default().into(),
            inlines: vec![run(422, "footer box")],
        })],
        shadow: None,
    }));
    let header_block = BlockNode::Paragraph(Paragraph {
        id: node(400),
        properties: ParagraphProperties::default().into(),
        inlines: vec![header_box],
    });
    let footer_block = BlockNode::Paragraph(Paragraph {
        id: node(401),
        properties: ParagraphProperties::default().into(),
        inlines: vec![footer_box],
    });
    definitions.headers.insert(
        HeaderFooterId::new(node(430)),
        ModelHeaderFooter {
            blocks: vec![header_block.clone()],
        },
    );
    definitions.footers.insert(
        HeaderFooterId::new(node(431)),
        ModelHeaderFooter {
            blocks: vec![footer_block.clone()],
        },
    );
    let body = vec![
        BlockNode::Paragraph(Paragraph {
            id: node(440),
            properties: ParagraphProperties::default().into(),
            inlines: vec![run(441, "page one")],
        }),
        BlockNode::Paragraph(Paragraph {
            id: node(442),
            properties: ParagraphProperties {
                page_break_before: Some(true),
                ..ParagraphProperties::default()
            }
            .into(),
            inlines: vec![run(443, "page two")],
        }),
    ];
    let document = Document::new(node(1), body, definitions).unwrap();
    let shaper = ParleyShaper::new();
    let mut cfg = config();
    let running = RunningContent {
        header: RunningBand {
            default: flow_header_footer(
                &document,
                &[header_block],
                &shaper,
                cfg.content_area().size.width,
            ),
            ..RunningBand::default()
        },
        footer: RunningBand {
            default: flow_header_footer(
                &document,
                &[footer_block],
                &shaper,
                cfg.content_area().size.width,
            ),
            ..RunningBand::default()
        },
        ..RunningContent::default()
    };
    let (header_height, footer_height) = running.band_heights();
    cfg.header_height = header_height;
    cfg.footer_height = footer_height;
    let galley = build_galley(&document, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_running_content(&mut layout, &running, &cfg);
    place_floats(&mut layout, &document, &shaper, &cfg);

    assert_eq!(layout.pages.len(), 2);
    for page in &layout.pages {
        let text_boxes: Vec<_> = page
            .anchored
            .iter()
            .filter_map(|anchor| match &anchor.content {
                misty_office::docs::layout::page::AnchorContent::TextBox {
                    content_layout, ..
                } => Some((anchor, content_layout)),
                _ => None,
            })
            .collect();
        assert_eq!(
            text_boxes.len(),
            2,
            "both the header and footer text boxes repeat on every page"
        );
        let header = text_boxes
            .iter()
            .find(|(_, content)| content.origin.x == Twip(40))
            .expect("header box");
        assert_eq!(header.0.rect.size.height, Twip(800));
        assert!(header.1.origin.y.raw() > 50);
        assert!(header.1.clip_horizontal && header.1.clip_vertical);
        let footer = text_boxes
            .iter()
            .find(|(_, content)| content.origin.x == Twip(80))
            .expect("footer box");
        assert!(
            footer.0.rect.size.height.raw() > 1,
            "shape autofit grows the footer box around its content"
        );

        let list = compose_page(page);
        assert!(
            list.items
                .iter()
                .any(|item| matches!(item, PaintItem::PushClip(_))),
            "the header text-box clip reaches the shared page display list"
        );
    }
}

#[test]
fn grouped_text_box_uses_body_properties_and_shape_autofit() {
    let (_media_id, definitions) = media_defs();
    let group = InlineNode::Group(Box::new(WordprocessingGroup {
        hyperlink: None,
        id: node(500),
        anchor: Some(page_anchor(0, 0)),
        relative_height: Some(1),
        extent: Extent {
            width_emu: 2_000 * 635,
            height_emu: 2_000 * 635,
        },
        transform: GroupTransform {
            offset: PointEmu { x_emu: 0, y_emu: 0 },
            extent: Extent {
                width_emu: 2_000 * 635,
                height_emu: 2_000 * 635,
            },
            child_offset: PointEmu { x_emu: 0, y_emu: 0 },
            child_extent: Extent {
                width_emu: 2_000 * 635,
                height_emu: 2_000 * 635,
            },
            flip_h: false,
            flip_v: false,
            rotation: None,
        },
        children: vec![GroupChild::TextBox(GroupTextBox {
            hyperlink: None,
            id: node(501),
            offset: PointEmu { x_emu: 0, y_emu: 0 },
            extent: Extent {
                width_emu: 1_000 * 635,
                height_emu: 635,
            },
            geometry: ShapeGeometry::Rectangle,
            preset: None,
            adjustments: Vec::new(),
            blocks: vec![BlockNode::Paragraph(Paragraph {
                id: node(502),
                properties: ParagraphProperties::default().into(),
                inlines: vec![run(503, "grouped box")],
            })],
            fill: None,
            border: None,
            body_properties: TextBoxBodyProperties {
                insets: TextBoxInsets {
                    left_emu: 30 * 635,
                    top_emu: 40 * 635,
                    right_emu: 50 * 635,
                    bottom_emu: 60 * 635,
                },
                auto_fit: TextBoxAutoFit::Shape,
                ..TextBoxBodyProperties::default()
            },
            flip_h: false,
            flip_v: false,
            rotation: None,
            shadow: None,
        })],
    }));
    let body = vec![BlockNode::Paragraph(Paragraph {
        id: node(510),
        properties: ParagraphProperties::default().into(),
        inlines: vec![group],
    })];
    let document = Document::new(node(1), body, definitions).unwrap();
    let shaper = ParleyShaper::new();
    let cfg = config();
    let galley = build_galley(&document, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_floats(&mut layout, &document, &shaper, &cfg);

    let grouped = layout.pages[0]
        .anchored
        .first()
        .expect("the grouped text box is placed");
    assert!(grouped.rect.size.height.raw() > 1);
    let misty_office::docs::layout::page::AnchorContent::TextBox { content_layout, .. } =
        &grouped.content
    else {
        panic!("expected grouped text-box content");
    };
    assert_eq!(content_layout.origin.x, Twip(30));
    assert_eq!(content_layout.origin.y, Twip(40));
}

#[test]
fn a_header_float_uses_the_section_recorded_on_its_page() {
    let (media_id, mut definitions) = media_defs();
    let section = SectionBoundary {
        id: SectionId::new(node(900)),
        page_size: PageSize {
            width_twips: 20_000,
            height_twips: 10_000,
        },
        page_margins: PageMargins {
            top_twips: 2_000,
            bottom_twips: 500,
            start_twips: 3_000,
            end_twips: 1_000,
            header_twips: None,
            footer_twips: None,
            gutter_twips: None,
        },
        columns: SectionColumns {
            count: 1,
            space_twips: None,
            separator: None,
            equal_width: None,
            columns: Vec::new(),
        },
        headers: Vec::new(),
        footers: Vec::new(),
        section_type: None,
        title_page: None,
        vertical_alignment: None,
        page_numbering: Default::default(),
        doc_grid: Default::default(),
        orientation: None,
        paper_source: Default::default(),
        page_borders: Default::default(),
        line_numbering: Default::default(),
        watermark: None,
        footnote_props: Default::default(),
        endnote_props: Default::default(),
        text_direction: None,
        bidi: false,
        section_change: None,
    };
    let section_id = section.id;
    definitions.sections = vec![section];
    let header_block = BlockNode::Paragraph(Paragraph {
        id: node(910),
        properties: ParagraphProperties::default().into(),
        inlines: vec![
            run(911, "section header"),
            anchored_at_page_right(912, media_id),
        ],
    });
    definitions.headers.insert(
        HeaderFooterId::new(node(920)),
        ModelHeaderFooter {
            blocks: vec![header_block.clone()],
        },
    );
    let body = vec![BlockNode::Paragraph(Paragraph {
        id: node(10),
        properties: ParagraphProperties::default().into(),
        inlines: vec![run(11, "body")],
    })];
    let doc = Document::new(node(1), body, definitions).unwrap();

    let shaper = ParleyShaper::new();
    let mut cfg = config();
    let header = flow_header_footer(
        &doc,
        &[header_block],
        &shaper,
        cfg.content_area().size.width,
    );
    let running = RunningContent {
        header: RunningBand {
            default: header,
            ..RunningBand::default()
        },
        ..RunningContent::default()
    };
    cfg.header_height = running.band_heights().0;
    let galley = build_galley(&doc, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_running_content(&mut layout, &running, &cfg);
    layout.pages[0].section = section_id;
    place_floats(&mut layout, &doc, &shaper, &cfg);

    assert_eq!(layout.pages[0].anchored.len(), 1);
    assert_eq!(
        layout.pages[0].anchored[0].rect.origin.x,
        Twip(19_000),
        "page-right alignment uses the recorded section width (20,000)"
    );
}

#[test]
fn a_floating_text_box_places_at_its_anchor_not_inline() {
    let (_media, definitions) = media_defs();
    let float = InlineNode::TextBox(Box::new(TextBox {
        hyperlink: None,
        id: node(20),
        anchor: Some(page_anchor(914_400, 1_828_800)),
        relative_height: Some(100),
        extent: Some(Extent {
            width_emu: 1_828_800,
            height_emu: 914_400,
        }),
        fill: Some(Fill::Solid(Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        })),
        border: Some(ShapeStroke {
            color: Rgba {
                r: 10,
                g: 20,
                b: 30,
                a: 255,
            },
            width_emu: 19_050,
            dash: None,
            head_end: None,
            tail_end: None,
        }),
        body_properties: Default::default(),
        blocks: vec![BlockNode::Paragraph(Paragraph {
            id: node(21),
            properties: ParagraphProperties::default().into(),
            inlines: vec![run(22, "Powered by")],
        })],
        shadow: None,
    }));
    let para = BlockNode::Paragraph(Paragraph {
        id: node(10),
        properties: ParagraphProperties::default().into(),
        inlines: vec![run(11, "Body text"), float],
    });
    let doc = Document::new(node(1), vec![para], definitions).unwrap();

    let shaper = ParleyShaper::new();
    let cfg = config();
    let galley = build_galley(&doc, &shaper, cfg.content_area().size.width);

    let BlockFragment::Paragraph { lines, .. } = &galley[0] else {
        panic!("expected a paragraph fragment");
    };
    assert!(
        lines.lines.iter().all(|line| line.text_boxes.is_empty()),
        "a floating text box must not flow inline"
    );

    let mut layout = paginate(&galley, &cfg);
    place_floats(&mut layout, &doc, &shaper, &cfg);

    let page = &layout.pages[0];
    assert_eq!(page.anchored.len(), 1, "the floating text box is placed");
    assert_eq!(
        page.anchored[0].rect.origin,
        Point::new(Twip(1_440), Twip(2_880))
    );

    let list = compose_page(page);
    let fill = list.items.iter().find_map(|item| match item {
        PaintItem::Shape {
            geometry: DisplayShapeGeometry::Rect { rect },
            fill: Some(_),
            ..
        } => Some(*rect),
        _ => None,
    });
    assert_eq!(
        fill.expect("the box fill paints").origin,
        Point::new(Twip(1_440), Twip(2_880)),
        "the box fill is at the anchor, not inline"
    );
    assert!(
        list.items.iter().any(|item| matches!(
            item,
            PaintItem::Rect {
                stroke: Some(stroke),
                fill: None,
                ..
            } if stroke.color
                == (misty_office::docs::layout::display::Color {
                    r: 10,
                    g: 20,
                    b: 30,
                    a: 255,
                })
                && (stroke.width - 2.0).abs() < f32::EPSILON
        )),
        "the floating box keeps its authored outline color and width"
    );
}

#[test]
fn a_group_paints_children_in_document_order_with_the_picture_at_its_own_extent() {
    let (media_id, definitions) = media_defs();
    let ident = GroupTransform {
        offset: PointEmu { x_emu: 0, y_emu: 0 },
        extent: Extent {
            width_emu: 1_828_800,
            height_emu: 1_828_800,
        },
        child_offset: PointEmu { x_emu: 0, y_emu: 0 },
        child_extent: Extent {
            width_emu: 1_828_800,
            height_emu: 1_828_800,
        },
        flip_h: false,
        flip_v: false,
        rotation: None,
    };
    let rect = |id: u64, off: i64| {
        GroupChild::Shape(GroupShape {
            hyperlink: None,
            id: node(id),
            offset: PointEmu {
                x_emu: off,
                y_emu: off,
            },
            extent: Extent {
                width_emu: 1_828_800,
                height_emu: 1_828_800,
            },
            geometry: ShapeGeometry::Rectangle,
            preset: None,
            adjustments: Vec::new(),
            path: None,
            fill: Some(Fill::Solid(Rgba {
                r: 200,
                g: 200,
                b: 200,
                a: 255,
            })),
            stroke: None,
            flip_h: false,
            flip_v: false,
            rotation: None,
            shadow: None,
        })
    };
    let group = InlineNode::Group(Box::new(WordprocessingGroup {
        hyperlink: None,
        id: node(30),
        anchor: Some(page_anchor(914_400, 914_400)),
        relative_height: Some(5),
        extent: Extent {
            width_emu: 1_828_800,
            height_emu: 1_828_800,
        },
        transform: ident,
        children: vec![
            rect(31, 0),
            GroupChild::Picture(GroupPicture {
                hyperlink: None,
                opacity: None,
                id: node(32),
                media: media_id,
                offset: PointEmu {
                    x_emu: 100_000,
                    y_emu: 100_000,
                },
                extent: Extent {
                    width_emu: 914_400,
                    height_emu: 914_400,
                },
                descr: None,
                crop: None,
                border: None,
                flip_h: false,
                flip_v: false,
                rotation: None,
            }),
            rect(33, 200_000),
        ],
    }));
    let para = BlockNode::Paragraph(Paragraph {
        id: node(10),
        properties: ParagraphProperties::default().into(),
        inlines: vec![run(11, "Body"), group],
    });
    let doc = Document::new(node(1), vec![para], definitions).unwrap();

    let shaper = ParleyShaper::new();
    let cfg = config();
    let galley = build_galley(&doc, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_floats(&mut layout, &doc, &shaper, &cfg);

    let page = &layout.pages[0];
    assert_eq!(page.anchored.len(), 3, "three group children placed");
    let image = page
        .anchored
        .iter()
        .find(|a| {
            matches!(
                a.content,
                misty_office::docs::layout::page::AnchorContent::Image { .. }
            )
        })
        .expect("the picture");
    assert_eq!(
        image.rect.size,
        Size::new(Twip(1_440), Twip(1_440)),
        "the grouped picture keeps its own extent, not the group's"
    );

    let list = compose_page(page);
    let kinds: Vec<&str> = list
        .items
        .iter()
        .filter_map(|item| match item {
            PaintItem::Image { .. } => Some("image"),
            PaintItem::Shape {
                geometry: DisplayShapeGeometry::Rect { .. },
                fill: Some(DisplayFill::Solid(c)),
                ..
            } if *c
                == (misty_office::docs::layout::display::Color {
                    r: 200,
                    g: 200,
                    b: 200,
                    a: 255,
                }) =>
            {
                Some("rect")
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        kinds,
        vec!["rect", "image", "rect"],
        "children paint in document order: a rectangle behind the picture, one in front"
    );
}

#[test]
fn ellipse_and_rounded_rectangle_reach_distinct_display_primitives() {
    let group_extent = Extent {
        width_emu: 1_828_800,
        height_emu: 914_400,
    };
    let child_extent = Extent {
        width_emu: 914_400,
        height_emu: 914_400,
    };
    let shape = |id, x_emu, geometry, adjustments| {
        GroupChild::Shape(GroupShape {
            hyperlink: None,
            id: node(id),
            offset: PointEmu { x_emu, y_emu: 0 },
            extent: child_extent,
            geometry,
            preset: None,
            adjustments,
            path: None,
            fill: Some(Fill::Solid(Rgba {
                r: 20,
                g: 80,
                b: 160,
                a: 255,
            })),
            stroke: None,
            flip_h: false,
            flip_v: false,
            rotation: None,
            shadow: None,
        })
    };
    let group = InlineNode::Group(Box::new(WordprocessingGroup {
        hyperlink: None,
        id: node(50),
        anchor: Some(page_anchor(914_400, 914_400)),
        relative_height: Some(9),
        extent: group_extent,
        transform: GroupTransform {
            offset: PointEmu { x_emu: 0, y_emu: 0 },
            extent: group_extent,
            child_offset: PointEmu { x_emu: 0, y_emu: 0 },
            child_extent: group_extent,
            flip_h: false,
            flip_v: false,
            rotation: None,
        },
        children: vec![
            shape(51, 0, ShapeGeometry::Ellipse, Vec::new()),
            shape(
                52,
                914_400,
                ShapeGeometry::RoundRectangle,
                vec![ShapeAdjustment {
                    name: "adj".to_owned(),
                    formula: "val 25000".to_owned(),
                }],
            ),
        ],
    }));
    let paragraph = BlockNode::Paragraph(Paragraph {
        id: node(10),
        properties: ParagraphProperties::default().into(),
        inlines: vec![run(11, "Body"), group],
    });
    let document = Document::new(node(1), vec![paragraph], Definitions::default()).unwrap();

    let shaper = ParleyShaper::new();
    let cfg = config();
    let galley = build_galley(&document, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_floats(&mut layout, &document, &shaper, &cfg);

    let anchored = &layout.pages[0].anchored;
    assert_eq!(anchored.len(), 2);
    assert!(matches!(anchored[0].content, AnchorContent::Ellipse { .. }));
    assert_eq!(
        corner_radius(&anchored[1].content),
        Twip(360),
        "adj 25000 of a 1440-twip side"
    );

    let list = compose_page(&layout.pages[0]);
    assert!(list.items.iter().any(|item| matches!(
        item,
        PaintItem::Shape {
            geometry: DisplayShapeGeometry::Ellipse { .. },
            ..
        }
    )));
    assert!(list.items.iter().any(|item| matches!(
        item,
        PaintItem::Shape {
            geometry: DisplayShapeGeometry::Path { commands, .. },
            ..
        } if commands
            .iter()
            .filter(|command| matches!(command, misty_office::docs::layout::display::PathCommand::CubicTo { .. }))
            .count()
            == 4
    )));
}

#[test]
fn angular_presets_reach_exact_polygon_display_primitives() {
    let group_extent = Extent {
        width_emu: 3 * 914_400,
        height_emu: 914_400,
    };
    let child_extent = Extent {
        width_emu: 914_400,
        height_emu: 914_400,
    };
    let shape = |id, x_emu, geometry| {
        GroupChild::Shape(GroupShape {
            hyperlink: None,
            id: node(id),
            offset: PointEmu { x_emu, y_emu: 0 },
            extent: child_extent,
            geometry,
            preset: None,
            adjustments: Vec::new(),
            path: None,
            fill: Some(Fill::Solid(Rgba {
                r: 60,
                g: 120,
                b: 180,
                a: 255,
            })),
            stroke: None,
            flip_h: false,
            flip_v: false,
            rotation: None,
            shadow: None,
        })
    };
    let group = InlineNode::Group(Box::new(WordprocessingGroup {
        hyperlink: None,
        id: node(70),
        anchor: Some(page_anchor(914_400, 914_400)),
        relative_height: Some(10),
        extent: group_extent,
        transform: GroupTransform {
            offset: PointEmu { x_emu: 0, y_emu: 0 },
            extent: group_extent,
            child_offset: PointEmu { x_emu: 0, y_emu: 0 },
            child_extent: group_extent,
            flip_h: false,
            flip_v: false,
            rotation: None,
        },
        children: vec![
            shape(71, 0, ShapeGeometry::Triangle),
            shape(72, 914_400, ShapeGeometry::RightTriangle),
            shape(73, 2 * 914_400, ShapeGeometry::Diamond),
        ],
    }));
    let paragraph = BlockNode::Paragraph(Paragraph {
        id: node(10),
        properties: ParagraphProperties::default().into(),
        inlines: vec![run(11, "Body"), group],
    });
    let document = Document::new(node(1), vec![paragraph], Definitions::default()).unwrap();

    let shaper = ParleyShaper::new();
    let cfg = config();
    let galley = build_galley(&document, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_floats(&mut layout, &document, &shaper, &cfg);

    let polygons: Vec<Vec<Point>> = layout.pages[0]
        .anchored
        .iter()
        .filter_map(|anchor| match &anchor.content {
            AnchorContent::Path { paths, .. } => Some(first_path(paths).0),
            _ => None,
        })
        .collect();
    assert_eq!(polygons.len(), 3);
    assert_same_outline(
        &polygons[0],
        &[
            Point::new(Twip(2_160), Twip(1_440)),
            Point::new(Twip(2_880), Twip(2_880)),
            Point::new(Twip(1_440), Twip(2_880)),
        ],
    );
    assert_same_outline(
        &polygons[1],
        &[
            Point::new(Twip(2_880), Twip(1_440)),
            Point::new(Twip(4_320), Twip(2_880)),
            Point::new(Twip(2_880), Twip(2_880)),
        ],
    );
    assert_same_outline(
        &polygons[2],
        &[
            Point::new(Twip(5_040), Twip(1_440)),
            Point::new(Twip(5_760), Twip(2_160)),
            Point::new(Twip(5_040), Twip(2_880)),
            Point::new(Twip(4_320), Twip(2_160)),
        ],
    );

    let list = compose_page(&layout.pages[0]);
    assert_eq!(
        list.items
            .iter()
            .filter(|item| matches!(
                item,
                PaintItem::Shape {
                    geometry: DisplayShapeGeometry::Path { .. },
                    ..
                }
            ))
            .count(),
        3
    );
}

#[test]
fn a_shape_with_no_explicit_fill_resolves_its_theme_style() {
    use misty_office::docs::layout::page::AnchorContent;
    use misty_office::docs::model::v1::{
        DashStyle, Definitions, FillStyle, FormatScheme, LineStyle, Rgba, ShapeStyleRef, StyleColor,
    };

    let green = Rgba {
        r: 0,
        g: 255,
        b: 0,
        a: 255,
    };
    let red = Rgba {
        r: 255,
        g: 0,
        b: 0,
        a: 255,
    };
    let shape_id = node(91);

    let place = |explicit_fill: Option<misty_office::docs::model::v1::Fill>| {
        let child = GroupChild::Shape(GroupShape {
            hyperlink: None,
            id: shape_id,
            offset: PointEmu { x_emu: 0, y_emu: 0 },
            extent: Extent {
                width_emu: 914_400,
                height_emu: 914_400,
            },
            geometry: ShapeGeometry::Rectangle,
            preset: None,
            adjustments: Vec::new(),
            path: None,
            fill: explicit_fill,
            stroke: None,
            flip_h: false,
            flip_v: false,
            rotation: None,
            shadow: None,
        });
        let extent = Extent {
            width_emu: 914_400,
            height_emu: 914_400,
        };
        let group = InlineNode::Group(Box::new(WordprocessingGroup {
            hyperlink: None,
            id: node(90),
            anchor: Some(page_anchor(914_400, 914_400)),
            relative_height: Some(11),
            extent,
            transform: GroupTransform {
                offset: PointEmu { x_emu: 0, y_emu: 0 },
                extent,
                child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                child_extent: extent,
                flip_h: false,
                flip_v: false,
                rotation: None,
            },
            children: vec![child],
        }));
        let mut definitions = Definitions {
            format_scheme: Some(FormatScheme {
                fill_styles: vec![Some(FillStyle {
                    color: StyleColor::Placeholder,
                })],
                line_styles: vec![Some(LineStyle {
                    width_emu: 6_350,
                    color: StyleColor::Placeholder,
                    dash: Some(DashStyle::Dash),
                })],
            }),
            ..Definitions::default()
        };
        definitions.shape_styles.insert(
            shape_id,
            ShapeStyleRef {
                fill_idx: Some(1),
                fill_color: Some(green),
                line_idx: Some(1),
                line_color: Some(red),
            },
        );
        let paragraph = BlockNode::Paragraph(Paragraph {
            id: node(10),
            properties: ParagraphProperties::default().into(),
            inlines: vec![run(11, "Body"), group],
        });
        let document = Document::new(node(1), vec![paragraph], definitions).unwrap();
        let shaper = ParleyShaper::new();
        let cfg = config();
        let galley = build_galley(&document, &shaper, cfg.content_area().size.width);
        let mut layout = paginate(&galley, &cfg);
        place_floats(&mut layout, &document, &shaper, &cfg);
        layout.pages[0].anchored[0].content.clone()
    };

    let AnchorContent::Rectangle { fill, stroke } = place(None) else {
        panic!("expected a rectangle");
    };
    assert_eq!(
        fill,
        Some(misty_office::docs::model::v1::Fill::Solid(green)),
        "the fillRef's colour is substituted for the entry's phClr"
    );
    let stroke = stroke.expect("the lnRef resolves an outline");
    assert_eq!(stroke.color, [255, 0, 0, 255], "the lnRef's colour");
    assert_eq!(stroke.width, Twip(10), "6350 EMU is 10 twips");
    assert_eq!(stroke.dash, DashStyle::Dash, "the entry's preset dash");

    let explicit = misty_office::docs::model::v1::Fill::Solid(Rgba {
        r: 1,
        g: 2,
        b: 3,
        a: 255,
    });
    let AnchorContent::Rectangle { fill, .. } = place(Some(explicit.clone())) else {
        panic!("expected a rectangle");
    };
    assert_eq!(
        fill,
        Some(explicit),
        "an explicit spPr fill must not be overridden by the style reference"
    );
}

#[test]
fn an_adjustment_guide_that_computes_its_value_is_evaluated_not_defaulted() {
    let radius_with = |adjustments: Vec<ShapeAdjustment>| {
        let content = only_anchor_content(&single_child_group_document(preset_shape_child(
            ShapeGeometry::RoundRectangle,
            adjustments,
        )));
        corner_radius(&content)
    };
    let adj = |formula: &str| {
        vec![ShapeAdjustment {
            name: "adj".to_owned(),
            formula: formula.to_owned(),
        }]
    };

    assert_eq!(radius_with(Vec::new()), Twip(240), "preset default");
    assert_eq!(radius_with(adj("val 25000")), Twip(360), "literal");
    assert_eq!(
        radius_with(adj("*/ 50000 1 2")),
        Twip(360),
        "a computed guide must not fall back to the default"
    );
    assert_eq!(
        radius_with(adj("*/ ss 1 4")),
        Twip(720),
        "a box-relative guide, clamped by the definition"
    );
}

#[test]
fn a_curves_control_points_are_resolved_into_page_space() {
    use misty_office::docs::layout::display::PathCommand;
    use misty_office::docs::model::v1::{
        CustomGeometry, GeometryPoint, ShapePath, ShapePathCommand,
    };

    let child = GroupChild::Shape(GroupShape {
        hyperlink: None,
        id: node(91),
        offset: PointEmu { x_emu: 0, y_emu: 0 },
        extent: Extent {
            width_emu: 914_400,
            height_emu: 914_400,
        },
        geometry: ShapeGeometry::Other,
        preset: None,
        adjustments: Vec::new(),
        path: Some(CustomGeometry::single_path(ShapePath {
            width_emu: 100,
            height_emu: 100,
            ..ShapePath::new(vec![
                ShapePathCommand::MoveTo {
                    point: GeometryPoint::literal(0, 0),
                },
                ShapePathCommand::CubicBezTo {
                    control1: GeometryPoint::literal(30, 80),
                    control2: GeometryPoint::literal(70, 80),
                    point: GeometryPoint::literal(100, 0),
                },
            ])
        })),
        fill: None,
        stroke: None,
        flip_h: false,
        flip_v: false,
        rotation: None,
        shadow: None,
    });

    let content = only_anchor_content(&single_child_group_document(child));
    let AnchorContent::Path { paths, .. } = content else {
        panic!("expected a path, got {content:?}");
    };
    let commands = paths[0].commands.clone();
    assert!(!closes(&commands), "no a:close was authored");
    assert_eq!(
        commands,
        vec![
            PathCommand::MoveTo {
                point: Point::new(Twip(1_440), Twip(1_440)),
            },
            PathCommand::CubicTo {
                control1: Point::new(Twip(1_872), Twip(2_592)),
                control2: Point::new(Twip(2_448), Twip(2_592)),
                point: Point::new(Twip(2_880), Twip(1_440)),
            },
        ],
    );
}

#[test]
fn a_custom_geometry_resolves_to_a_polyline_not_a_rectangle() {
    use misty_office::docs::model::v1::{
        CustomGeometry, GeometryPoint, ShapePath, ShapePathCommand,
    };

    let child_extent = Extent {
        width_emu: 914_400,
        height_emu: 914_400,
    };
    let group_extent = Extent {
        width_emu: 2 * 914_400,
        height_emu: 914_400,
    };
    let move_to = |x_emu, y_emu| ShapePathCommand::MoveTo {
        point: GeometryPoint::literal(x_emu, y_emu),
    };
    let line_to = |x_emu, y_emu| ShapePathCommand::LineTo {
        point: GeometryPoint::literal(x_emu, y_emu),
    };
    let shape = |id, x_emu, path| {
        GroupChild::Shape(GroupShape {
            hyperlink: None,
            id: node(id),
            offset: PointEmu { x_emu, y_emu: 0 },
            extent: child_extent,
            geometry: ShapeGeometry::Other,
            preset: None,
            adjustments: Vec::new(),
            path: Some(CustomGeometry::single_path(path)),
            fill: None,
            stroke: None,
            flip_h: false,
            flip_v: false,
            rotation: None,
            shadow: None,
        })
    };

    let group = InlineNode::Group(Box::new(WordprocessingGroup {
        hyperlink: None,
        id: node(90),
        anchor: Some(page_anchor(914_400, 914_400)),
        relative_height: Some(11),
        extent: group_extent,
        transform: GroupTransform {
            offset: PointEmu { x_emu: 0, y_emu: 0 },
            extent: group_extent,
            child_offset: PointEmu { x_emu: 0, y_emu: 0 },
            child_extent: group_extent,
            flip_h: false,
            flip_v: false,
            rotation: None,
        },
        children: vec![
            shape(
                91,
                0,
                ShapePath {
                    width_emu: 1000,
                    height_emu: 0,
                    ..ShapePath::new(vec![move_to(0, 0), line_to(1000, 0)])
                },
            ),
            shape(
                92,
                914_400,
                ShapePath {
                    width_emu: 100,
                    height_emu: 100,
                    ..ShapePath::new(vec![
                        move_to(50, 0),
                        line_to(100, 100),
                        line_to(0, 100),
                        ShapePathCommand::Close,
                    ])
                },
            ),
        ],
    }));
    let paragraph = BlockNode::Paragraph(Paragraph {
        id: node(10),
        properties: ParagraphProperties::default().into(),
        inlines: vec![run(11, "Body"), group],
    });
    let document = Document::new(node(1), vec![paragraph], Definitions::default()).unwrap();

    let shaper = ParleyShaper::new();
    let cfg = config();
    let galley = build_galley(&document, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_floats(&mut layout, &document, &shaper, &cfg);

    let polygons: Vec<(Vec<Point>, bool)> = layout.pages[0]
        .anchored
        .iter()
        .filter_map(|anchor| match &anchor.content {
            AnchorContent::Path { paths, .. } => Some(first_path(paths)),
            _ => None,
        })
        .collect();
    assert_eq!(
        polygons.len(),
        2,
        "both freeforms are polylines; a rectangle fallback yields none"
    );

    assert_eq!(
        polygons[0],
        (
            vec![
                Point::new(Twip(1_440), Twip(1_440)),
                Point::new(Twip(2_880), Twip(1_440)),
            ],
            false
        )
    );
    assert_eq!(
        polygons[1],
        (
            vec![
                Point::new(Twip(3_600), Twip(1_440)),
                Point::new(Twip(4_320), Twip(2_880)),
                Point::new(Twip(2_880), Twip(2_880)),
            ],
            true
        )
    );

    let list = compose_page(&layout.pages[0]);
    let closed: Vec<bool> = list
        .items
        .iter()
        .filter_map(|item| match item {
            PaintItem::Shape {
                geometry:
                    DisplayShapeGeometry::Path {
                        commands, closed, ..
                    },
                ..
            } => Some(*closed || closes(commands)),
            _ => None,
        })
        .collect();
    assert_eq!(closed, vec![false, true]);
}

fn field(id: u64, instruction: &str, cached: &str) -> InlineNode {
    InlineNode::Field(Box::new(Field {
        id: node(id),
        instruction: instruction.to_owned(),
        kind: misty_office::docs::model::v1::FieldKind::parse(instruction),
        inlines: vec![run(id + 1, cached)],
        form: None,
        update: Default::default(),
    }))
}

fn collect_field_values(
    blocks: &[BlockFragment],
    page: &mut Option<String>,
    numpages: &mut Option<String>,
) {
    for block in blocks {
        match block {
            BlockFragment::Paragraph { lines, .. } => {
                for line in &lines.lines {
                    for marker in &line.fields {
                        match marker.kind {
                            FieldKind::Page => *page = Some(marker.value.clone()),
                            FieldKind::NumPages => *numpages = Some(marker.value.clone()),
                            FieldKind::Passthrough => {}
                        }
                    }
                    for text_box in &line.text_boxes {
                        collect_field_values(&text_box.blocks, page, numpages);
                    }
                }
            }
            BlockFragment::TableRow { cells, .. } => {
                for cell in cells {
                    collect_field_values(&cell.blocks, page, numpages);
                }
            }
        }
    }
}

fn anchored_field_values(page: &Page) -> (Option<String>, Option<String>) {
    let mut page_value = None;
    let mut numpages = None;
    for anchor in &page.anchored {
        if let AnchorContent::TextBox { blocks, .. } = &anchor.content {
            collect_field_values(blocks, &mut page_value, &mut numpages);
        }
    }
    (page_value, numpages)
}

fn footer_text_box_layout(page_instr: &str) -> misty_office::docs::layout::page::PaginatedLayout {
    let definitions = media_defs().1;
    let mut definitions = definitions;

    let footer_box = InlineNode::TextBox(Box::new(TextBox {
        hyperlink: None,
        id: node(400),
        anchor: Some(page_anchor(2_743_200, 9_144_000)),
        relative_height: Some(1),
        extent: Some(Extent {
            width_emu: 914_400,
            height_emu: 228_600,
        }),
        fill: None,
        border: None,
        body_properties: TextBoxBodyProperties::default(),
        blocks: vec![BlockNode::Paragraph(Paragraph {
            id: node(410),
            properties: ParagraphProperties::default().into(),
            inlines: vec![
                field(420, page_instr, "99"),
                run(430, " / "),
                field(440, " NUMPAGES ", "99"),
            ],
        })],
        shadow: None,
    }));
    let footer_para = BlockNode::Paragraph(Paragraph {
        id: node(390),
        properties: ParagraphProperties::default().into(),
        inlines: vec![footer_box],
    });
    definitions.footers.insert(
        HeaderFooterId::new(node(380)),
        ModelHeaderFooter {
            blocks: vec![footer_para.clone()],
        },
    );

    let body = vec![
        BlockNode::Paragraph(Paragraph {
            id: node(10),
            properties: ParagraphProperties::default().into(),
            inlines: vec![run(11, "page one")],
        }),
        BlockNode::Paragraph(Paragraph {
            id: node(20),
            properties: ParagraphProperties {
                page_break_before: Some(true),
                ..ParagraphProperties::default()
            }
            .into(),
            inlines: vec![run(21, "page two")],
        }),
    ];
    let doc = Document::new(node(1), body, definitions).unwrap();

    let shaper = ParleyShaper::new();
    let mut cfg = config();
    let footer = flow_header_footer(&doc, &[footer_para], &shaper, cfg.content_area().size.width);
    let running = RunningContent {
        footer: RunningBand {
            default: footer,
            ..RunningBand::default()
        },
        ..RunningContent::default()
    };
    cfg.footer_height = running.band_heights().1;
    let galley = build_galley(&doc, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_running_content(&mut layout, &running, &cfg);
    resolve_fields(&mut layout, &shaper);
    place_floats(&mut layout, &doc, &shaper, &cfg);
    resolve_anchored_fields(&mut layout, &shaper);
    layout
}

#[test]
fn a_page_field_in_a_footer_text_box_resolves_per_page() {
    let layout = footer_text_box_layout(" PAGE ");
    assert_eq!(layout.pages.len(), 2);
    assert_eq!(
        anchored_field_values(&layout.pages[0]),
        (Some("1".to_owned()), Some("2".to_owned())),
        "page 1 footer box shows 1 / 2"
    );
    assert_eq!(
        anchored_field_values(&layout.pages[1]),
        (Some("2".to_owned()), Some("2".to_owned())),
        "page 2 footer box shows 2 / 2"
    );
}

#[test]
fn a_mergeformat_switched_page_field_in_a_footer_text_box_resolves() {
    let layout = footer_text_box_layout("PAGE  \\* MERGEFORMAT");
    assert_eq!(layout.pages.len(), 2);
    assert_eq!(
        anchored_field_values(&layout.pages[0]).0,
        Some("1".to_owned()),
        "a MERGEFORMAT-switched PAGE resolves on page 1"
    );
    assert_eq!(
        anchored_field_values(&layout.pages[1]).0,
        Some("2".to_owned()),
        "a MERGEFORMAT-switched PAGE resolves on page 2"
    );
}

#[test]
fn a_page_field_in_an_inline_text_box_resolves() {
    let inline_box = InlineNode::TextBox(Box::new(TextBox {
        hyperlink: None,
        id: node(50),
        anchor: None,
        relative_height: None,
        extent: None,
        fill: None,
        border: None,
        body_properties: TextBoxBodyProperties::default(),
        blocks: vec![BlockNode::Paragraph(Paragraph {
            id: node(51),
            properties: ParagraphProperties::default().into(),
            inlines: vec![field(52, " PAGE ", "99")],
        })],
        shadow: None,
    }));
    let para = BlockNode::Paragraph(Paragraph {
        id: node(10),
        properties: ParagraphProperties::default().into(),
        inlines: vec![run(11, "Body "), inline_box],
    });
    let doc = Document::new(node(1), vec![para], media_defs().1).unwrap();

    let shaper = ParleyShaper::new();
    let cfg = config();
    let galley = build_galley(&doc, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    resolve_fields(&mut layout, &shaper);

    let mut page_value = None;
    let mut numpages = None;
    for placed in &layout.pages[0].placed {
        collect_field_values(
            std::slice::from_ref(&placed.fragment),
            &mut page_value,
            &mut numpages,
        );
    }
    assert_eq!(
        page_value,
        Some("1".to_owned()),
        "an inline text box's PAGE field resolves to the current page, not the cached 99"
    );
}

fn single_child_group_document(child: GroupChild) -> Document {
    let extent = Extent {
        width_emu: 914_400,
        height_emu: 914_400,
    };
    let group = InlineNode::Group(Box::new(WordprocessingGroup {
        hyperlink: None,
        id: node(90),
        anchor: Some(page_anchor(914_400, 914_400)),
        relative_height: Some(11),
        extent,
        transform: GroupTransform {
            offset: PointEmu { x_emu: 0, y_emu: 0 },
            extent,
            child_offset: PointEmu { x_emu: 0, y_emu: 0 },
            child_extent: extent,
            flip_h: false,
            flip_v: false,
            rotation: None,
        },
        children: vec![child],
    }));
    let paragraph = BlockNode::Paragraph(Paragraph {
        id: node(10),
        properties: ParagraphProperties::default().into(),
        inlines: vec![run(11, "Body"), group],
    });
    Document::new(node(1), vec![paragraph], Definitions::default()).unwrap()
}

fn only_anchor_content(document: &Document) -> AnchorContent {
    let shaper = ParleyShaper::new();
    let cfg = config();
    let galley = build_galley(document, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_floats(&mut layout, document, &shaper, &cfg);
    assert_eq!(layout.pages[0].anchored.len(), 1);
    layout.pages[0].anchored[0].content.clone()
}

#[test]
fn every_shape_geometry_reaches_its_own_layout_primitive() {
    #[derive(Debug)]
    enum Expected {
        Polygon(usize),
        Rectangle,
        RoundedPath,
        Ellipse,
        Line,
    }

    fn expected(geometry: ShapeGeometry) -> Expected {
        match geometry {
            ShapeGeometry::Rectangle | ShapeGeometry::Other => Expected::Rectangle,
            ShapeGeometry::RoundRectangle => Expected::RoundedPath,
            ShapeGeometry::Ellipse => Expected::Ellipse,
            ShapeGeometry::Line => Expected::Line,
            ShapeGeometry::Triangle | ShapeGeometry::RightTriangle => Expected::Polygon(3),
            ShapeGeometry::Diamond | ShapeGeometry::Parallelogram | ShapeGeometry::Trapezoid => {
                Expected::Polygon(4)
            }
            ShapeGeometry::Pentagon | ShapeGeometry::HomePlate => Expected::Polygon(5),
            ShapeGeometry::Hexagon | ShapeGeometry::Chevron => Expected::Polygon(6),
            ShapeGeometry::RightArrow
            | ShapeGeometry::LeftArrow
            | ShapeGeometry::UpArrow
            | ShapeGeometry::DownArrow => Expected::Polygon(7),
            ShapeGeometry::Octagon | ShapeGeometry::Star4 => Expected::Polygon(8),
            ShapeGeometry::Star5 | ShapeGeometry::LeftRightArrow => Expected::Polygon(10),
            ShapeGeometry::Plus => Expected::Polygon(12),
        }
    }

    for geometry in all_shape_geometries() {
        let document = single_child_group_document(preset_shape_child(geometry, Vec::new()));
        let content = only_anchor_content(&document);
        match (expected(geometry), &content) {
            (Expected::Polygon(count), AnchorContent::Path { paths, .. }) => {
                let (points, closed) = first_path(paths);
                assert_eq!(points.len(), count, "{geometry:?} vertex count");
                assert!(closed, "{geometry:?} is a closed outline");
                for point in points {
                    assert!(
                        point.x >= Twip(1_440)
                            && point.x <= Twip(2_880)
                            && point.y >= Twip(1_440)
                            && point.y <= Twip(2_880),
                        "{geometry:?} vertex {point:?} escapes its 1\" box"
                    );
                }
            }
            (Expected::RoundedPath, AnchorContent::Path { paths, .. }) => {
                let commands = &paths[0].commands;
                assert!(closes(commands), "{geometry:?} is a closed outline");
                assert_eq!(
                    commands
                        .iter()
                        .filter(|command| matches!(
                            command,
                            misty_office::docs::layout::display::PathCommand::CubicTo { .. }
                        ))
                        .count(),
                    4,
                    "{geometry:?} has four arc corners"
                );
            }
            (Expected::Rectangle, AnchorContent::Rectangle { .. })
            | (Expected::Ellipse, AnchorContent::Ellipse { .. })
            | (Expected::Line, AnchorContent::Line { .. }) => {}
            (want, other) => {
                panic!("{geometry:?} wanted {want:?}, resolved to {other:?}");
            }
        }
    }
}

#[test]
fn a_retained_preset_token_draws_from_the_standards_table() {
    let outline = |token: &str, adjustments: Vec<ShapeAdjustment>| {
        let mut child = preset_shape_child(ShapeGeometry::Other, adjustments);
        if let GroupChild::Shape(shape) = &mut child {
            shape.preset = Some(token.to_owned());
        }
        only_anchor_content(&single_child_group_document(child))
    };
    let at = |x, y| Point::new(Twip(x), Twip(y));

    let AnchorContent::Path { paths, .. } = outline("wedgeRectCallout", Vec::new()) else {
        panic!("a callout must draw its outline, not a box");
    };
    let (points, closed) = first_path(&paths);
    assert!(closed, "the callout is a closed outline");
    let tail = [at(2_040, 2_880), at(1_860, 3_060), at(1_680, 2_880)];
    assert!(
        points.windows(3).any(|window| window == tail),
        "the tail leaves the bottom edge and reaches its tip below the box: {points:?}"
    );

    let AnchorContent::Path { paths, .. } = outline(
        "wedgeRectCallout",
        vec![
            ShapeAdjustment {
                name: "adj1".to_owned(),
                formula: "val 0".to_owned(),
            },
            ShapeAdjustment {
                name: "adj2".to_owned(),
                formula: "val 100000".to_owned(),
            },
        ],
    ) else {
        panic!("still a path");
    };
    let (points, _) = first_path(&paths);
    assert!(
        points
            .windows(3)
            .any(|window| window == [at(2_040, 2_880), at(2_160, 3_600), at(1_680, 2_880)]),
        "the authored adjust values move the tip: {points:?}"
    );

    assert!(matches!(
        outline("notAShapeType", Vec::new()),
        AnchorContent::Rectangle { .. }
    ));
}

fn composed_shape_items(child: GroupChild) -> Vec<PaintItem> {
    let document = single_child_group_document(child);
    let shaper = ParleyShaper::new();
    let cfg = config();
    let galley = build_galley(&document, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_floats(&mut layout, &document, &shaper, &cfg);
    compose_page(&layout.pages[0])
        .items
        .into_iter()
        .filter(|item| matches!(item, PaintItem::Shape { .. }))
        .collect()
}

#[test]
fn a_multi_path_preset_paints_each_path_with_its_own_fill_mode_and_stroke() {
    let mut child = preset_shape_child(ShapeGeometry::Other, Vec::new());
    if let GroupChild::Shape(shape) = &mut child {
        shape.preset = Some("can".to_owned());
        shape.stroke = Some(misty_office::docs::model::v1::ShapeStroke {
            color: Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            width_emu: 12_700,
            dash: None,
            head_end: None,
            tail_end: None,
        });
    }
    let painted: Vec<(Option<[u8; 3]>, bool)> = composed_shape_items(child)
        .iter()
        .map(|item| match item {
            PaintItem::Shape { fill, stroke, .. } => (
                fill.as_ref().map(|fill| match fill {
                    DisplayFill::Solid(color) => [color.r, color.g, color.b],
                    DisplayFill::Gradient(_) => panic!("a solid fill stays solid"),
                }),
                stroke.is_some(),
            ),
            _ => unreachable!("filtered to shapes"),
        })
        .collect();
    assert_eq!(
        painted,
        vec![
            (Some([60, 120, 180]), false),
            (Some([138, 174, 210]), false),
            (None, true),
        ]
    );
}

#[test]
fn an_arcs_arrowhead_rides_its_stroked_open_path() {
    use misty_office::docs::model::v1::{LineEnd, LineEndKind};
    let mut child = preset_shape_child(ShapeGeometry::Other, Vec::new());
    if let GroupChild::Shape(shape) = &mut child {
        shape.preset = Some("arc".to_owned());
        shape.stroke = Some(misty_office::docs::model::v1::ShapeStroke {
            color: Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            width_emu: 12_700,
            dash: None,
            head_end: None,
            tail_end: Some(LineEnd {
                kind: LineEndKind::Triangle,
                width: None,
                length: None,
            }),
        });
    }
    let tails: Vec<bool> = composed_shape_items(child)
        .iter()
        .map(|item| {
            matches!(
                item,
                PaintItem::Shape {
                    tail_end: Some(_),
                    ..
                }
            )
        })
        .collect();
    assert_eq!(
        tails,
        vec![false, true],
        "the wedge, then the arc with its head"
    );
}

#[test]
fn new_presets_resolve_to_their_documented_outlines() {
    let outline = |geometry, adjustments| {
        let document = single_child_group_document(preset_shape_child(geometry, adjustments));
        match only_anchor_content(&document) {
            AnchorContent::Path { paths, .. } => first_path(&paths).0,
            other => panic!("expected a path, got {other:?}"),
        }
    };
    let at = |x, y| Point::new(Twip(x), Twip(y));

    assert_same_outline(
        &outline(ShapeGeometry::HomePlate, Vec::new()),
        &[
            at(1_440, 1_440),
            at(2_160, 1_440),
            at(2_880, 2_160),
            at(2_160, 2_880),
            at(1_440, 2_880),
        ],
    );

    assert_same_outline(
        &outline(ShapeGeometry::Plus, Vec::new()),
        &[
            at(1_440, 1_800),
            at(1_800, 1_800),
            at(1_800, 1_440),
            at(2_520, 1_440),
            at(2_520, 1_800),
            at(2_880, 1_800),
            at(2_880, 2_520),
            at(2_520, 2_520),
            at(2_520, 2_880),
            at(1_800, 2_880),
            at(1_800, 2_520),
            at(1_440, 2_520),
        ],
    );

    assert_same_outline(
        &outline(ShapeGeometry::Pentagon, Vec::new()),
        &[
            at(2_160, 1_440),
            at(2_880, 1_990),
            at(2_605, 2_880),
            at(1_715, 2_880),
            at(1_440, 1_990),
        ],
    );

    let default_hexagon = outline(ShapeGeometry::Hexagon, Vec::new());
    assert!(
        default_hexagon.contains(&at(1_800, 1_440)),
        "{default_hexagon:?}"
    );
    let authored_hexagon = outline(
        ShapeGeometry::Hexagon,
        vec![ShapeAdjustment {
            name: "adj".to_owned(),
            formula: "val 40000".to_owned(),
        }],
    );
    assert!(
        authored_hexagon.contains(&at(2_016, 1_440))
            && !authored_hexagon.contains(&at(1_800, 1_440)),
        "{authored_hexagon:?}"
    );
}

#[test]
fn a_text_box_with_a_preset_geometry_paints_that_geometry_behind_its_text() {
    let document = single_child_group_document(GroupChild::TextBox(GroupTextBox {
        hyperlink: None,
        id: node(91),
        offset: PointEmu { x_emu: 0, y_emu: 0 },
        extent: Extent {
            width_emu: 914_400,
            height_emu: 914_400,
        },
        geometry: ShapeGeometry::Ellipse,
        preset: None,
        adjustments: Vec::new(),
        blocks: vec![BlockNode::Paragraph(Paragraph {
            id: node(92),
            properties: ParagraphProperties::default().into(),
            inlines: vec![run(93, "Inside")],
        })],
        fill: Some(Fill::Solid(Rgba {
            r: 10,
            g: 20,
            b: 30,
            a: 255,
        })),
        border: None,
        body_properties: TextBoxBodyProperties::default(),
        flip_h: false,
        flip_v: false,
        rotation: None,
        shadow: None,
    }));

    let content = only_anchor_content(&document);
    let AnchorContent::TextBox {
        blocks,
        fill,
        backdrop,
        ..
    } = &content
    else {
        panic!("expected a text box, got {content:?}");
    };
    assert!(!blocks.is_empty(), "the text still flows inside the shape");
    let backdrop = backdrop.as_deref().expect("the ellipse behind the text");
    assert!(
        matches!(backdrop, AnchorContent::Ellipse { fill: Some(_), .. }),
        "the backdrop is the ellipse, carrying the box's fill: {backdrop:?}"
    );
    assert!(
        fill.is_none(),
        "the rectangular box fill is unset, so nothing paints twice"
    );

    let shaper = ParleyShaper::new();
    let cfg = config();
    let galley = build_galley(&document, &shaper, cfg.content_area().size.width);
    let mut layout = paginate(&galley, &cfg);
    place_floats(&mut layout, &document, &shaper, &cfg);
    let list = compose_page(&layout.pages[0]);
    assert!(
        list.items.iter().any(|item| matches!(
            item,
            PaintItem::Shape {
                geometry: DisplayShapeGeometry::Ellipse { .. },
                ..
            }
        )),
        "the display list must carry the ellipse"
    );
    assert!(
        !list.items.iter().any(|item| matches!(
            item,
            PaintItem::Shape {
                geometry: DisplayShapeGeometry::Rect { .. },
                ..
            }
        )),
        "nothing may paint a rectangle where the shape is an ellipse"
    );
}

fn all_shape_geometries() -> Vec<ShapeGeometry> {
    vec![
        ShapeGeometry::Rectangle,
        ShapeGeometry::RoundRectangle,
        ShapeGeometry::Ellipse,
        ShapeGeometry::Triangle,
        ShapeGeometry::RightTriangle,
        ShapeGeometry::Diamond,
        ShapeGeometry::Line,
        ShapeGeometry::Pentagon,
        ShapeGeometry::Hexagon,
        ShapeGeometry::Octagon,
        ShapeGeometry::Star5,
        ShapeGeometry::Star4,
        ShapeGeometry::RightArrow,
        ShapeGeometry::LeftArrow,
        ShapeGeometry::UpArrow,
        ShapeGeometry::DownArrow,
        ShapeGeometry::LeftRightArrow,
        ShapeGeometry::Parallelogram,
        ShapeGeometry::Trapezoid,
        ShapeGeometry::Chevron,
        ShapeGeometry::HomePlate,
        ShapeGeometry::Plus,
        ShapeGeometry::Other,
    ]
}

fn preset_shape_child(geometry: ShapeGeometry, adjustments: Vec<ShapeAdjustment>) -> GroupChild {
    GroupChild::Shape(GroupShape {
        hyperlink: None,
        id: node(91),
        offset: PointEmu { x_emu: 0, y_emu: 0 },
        extent: Extent {
            width_emu: 914_400,
            height_emu: 914_400,
        },
        geometry,
        preset: None,
        adjustments,
        path: None,
        fill: Some(Fill::Solid(Rgba {
            r: 60,
            g: 120,
            b: 180,
            a: 255,
        })),
        stroke: None,
        flip_h: false,
        flip_v: false,
        rotation: None,
        shadow: None,
    })
}

const WRAP_FLOAT_WIDTH: Twip = Twip(1_500);
const WRAP_FLOAT_HEIGHT: Twip = Twip(1_800);
fn wrap_float(
    id: u64,
    media: MediaId,
    relative_from: HorizontalAnchor,
    position: HorizontalPosition,
    vertical: AnchorVertical,
) -> InlineNode {
    wrap_float_sided(id, media, relative_from, position, vertical, None)
}

fn wrap_float_sided(
    id: u64,
    media: MediaId,
    relative_from: HorizontalAnchor,
    position: HorizontalPosition,
    vertical: AnchorVertical,
    wrap_text: Option<WrapSide>,
) -> InlineNode {
    InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
        hyperlink: None,
        opacity: None,
        id: node(id),
        media,
        extent: Extent {
            width_emu: i64::from(WRAP_FLOAT_WIDTH.raw()) * 635,
            height_emu: i64::from(WRAP_FLOAT_HEIGHT.raw()) * 635,
        },
        anchor: DrawingAnchor {
            horizontal: AnchorHorizontal {
                relative_from,
                position,
            },
            vertical,
            wrap: WrapMode::Square,
            wrap_text,
            wrap_distances: WrapDistances::default(),
            wrap_polygon: None,
            behind_doc: false,
            allow_overlap: true,
        },
        descr: None,
        relative_height: None,
        crop: None,
        border: None,
        flip_h: false,
        flip_v: false,
        rotation: None,
    }))
}

fn at_paragraph_top() -> AnchorVertical {
    AnchorVertical {
        relative_from: VerticalAnchor::Paragraph,
        position: VerticalPosition::Offset(0),
    }
}

fn wrap_filler(id: u64) -> InlineNode {
    run(
        id,
        &"text that must keep the measure in front of the shape ".repeat(14),
    )
}

fn line_right_extent(line: &misty_office::docs::layout::text::Line) -> Twip {
    line.runs
        .iter()
        .map(|run| {
            let keep = run.glyphs.len().saturating_sub(1);
            Twip(
                run.origin.x.raw()
                    + run
                        .glyphs
                        .iter()
                        .take(keep)
                        .map(|glyph| glyph.advance.raw())
                        .sum::<i32>(),
            )
        })
        .max()
        .unwrap_or(Twip::ZERO)
}

fn wrap_cell_table(first: Vec<InlineNode>, second: Vec<InlineNode>) -> BlockNode {
    BlockNode::Table(Box::new(Table {
        id: node(850),
        grid: vec![GridColumn {
            width_twips: Some(6_000),
        }],
        grid_change: None,
        properties: TableProperties::default(),
        rows: vec![TableRow {
            id: node(851),
            properties: TableRowProperties::default(),
            cells: vec![TableCell {
                id: node(852),
                properties: TableCellProperties::default(),
                blocks: vec![
                    BlockNode::Paragraph(Paragraph {
                        id: node(853),
                        properties: ParagraphProperties::default().into(),
                        inlines: first,
                    }),
                    BlockNode::Paragraph(Paragraph {
                        id: node(854),
                        properties: ParagraphProperties::default().into(),
                        inlines: second,
                    }),
                ],
            }],
        }],
    }))
}

fn wrap_cell(
    table: BlockNode,
    definitions: Definitions,
) -> misty_office::docs::layout::block::CellFragment {
    let document = Document::new(node(840), vec![table], definitions).unwrap();
    let galley = build_galley(
        &document,
        &ParleyShaper::new(),
        config().content_area().size.width,
    );
    let BlockFragment::TableRow { cells, .. } = &galley[0] else {
        panic!("expected a table row fragment");
    };
    cells[0].clone()
}

fn wrap_cell_measure(cell: &misty_office::docs::layout::block::CellFragment) -> Twip {
    Twip(cell.width.raw() - cell.margins.start.raw() - cell.margins.end.raw())
}

fn covered_lines(block: &BlockFragment) -> Vec<&misty_office::docs::layout::text::Line> {
    let BlockFragment::Paragraph { lines, .. } = block else {
        panic!("expected a paragraph fragment");
    };
    let mut covered = Vec::new();
    let mut y = Twip::ZERO;
    for line in &lines.lines {
        if y.raw() < WRAP_FLOAT_HEIGHT.raw() && !line.runs.is_empty() {
            covered.push(line);
        }
        y = Twip(y.raw() + line.height.raw());
    }
    covered
}

#[test]
fn a_mid_column_float_leaves_the_text_the_measure_in_front_of_it() {
    let (media, definitions) = media_defs();

    let control = wrap_cell(
        wrap_cell_table(vec![wrap_filler(862)], Vec::new()),
        definitions.clone(),
    );
    let measure = wrap_cell_measure(&control);
    let offset = Twip(measure.raw() * 3 / 5);
    assert!(
        offset.raw() > WRAP_FLOAT_WIDTH.raw()
            && offset.raw() + WRAP_FLOAT_WIDTH.raw() < measure.raw(),
        "the float must sit strictly inside the cell measure"
    );
    assert!(
        covered_lines(&control.blocks[0])
            .iter()
            .any(|line| line_right_extent(line).raw() > offset.raw()),
        "without the float, text reaches past the float's leading edge"
    );

    let float = wrap_float(
        860,
        media,
        HorizontalAnchor::Column,
        HorizontalPosition::Offset(i64::from(offset.raw()) * 635),
        at_paragraph_top(),
    );

    let anchored = wrap_cell(
        wrap_cell_table(vec![float.clone(), wrap_filler(863)], Vec::new()),
        definitions.clone(),
    );
    let covered = covered_lines(&anchored.blocks[0]);
    assert!(covered.len() >= 3, "the clearance covers several lines");
    for line in covered {
        assert_eq!(
            line.runs[0].origin.x,
            Twip::ZERO,
            "text keeps its own leading edge; the float is not on that side"
        );
        assert!(
            line_right_extent(line).raw() <= offset.raw(),
            "text must stop at the float's leading edge ({}), reached {}",
            offset.raw(),
            line_right_extent(line).raw()
        );
    }

    let carried = wrap_cell(
        wrap_cell_table(vec![float], vec![wrap_filler(864)]),
        definitions,
    );
    let BlockFragment::Paragraph { lines, .. } = &carried.blocks[1] else {
        panic!("expected the second cell paragraph");
    };
    let first = lines
        .lines
        .iter()
        .find(|line| !line.runs.is_empty())
        .expect("the following paragraph has text");
    assert_eq!(first.runs[0].origin.x, Twip::ZERO);
    assert!(
        line_right_extent(first).raw() <= offset.raw(),
        "the carried exclusion must also stop at the float, reached {}",
        line_right_extent(first).raw()
    );
}

#[test]
fn a_centred_float_still_displaces_the_text_around_it() {
    let (media, definitions) = media_defs();
    let float = wrap_float(
        870,
        media,
        HorizontalAnchor::Column,
        HorizontalPosition::Align(HorizontalAlign::Center),
        at_paragraph_top(),
    );
    let cell = wrap_cell(
        wrap_cell_table(vec![float, wrap_filler(871)], Vec::new()),
        definitions,
    );
    let band_start = Twip((wrap_cell_measure(&cell).raw() - WRAP_FLOAT_WIDTH.raw()) / 2);
    let covered = covered_lines(&cell.blocks[0]);
    assert!(covered.len() >= 3, "the clearance covers several lines");
    for line in covered {
        assert!(
            line_right_extent(line).raw() <= band_start.raw(),
            "text ran through the centred float: reached {} with the float at {}",
            line_right_extent(line).raw(),
            band_start.raw()
        );
    }
}

#[test]
fn a_floating_text_box_excludes_text_in_its_own_table_cell() {
    let (_, definitions) = media_defs();
    let text_box = InlineNode::TextBox(Box::new(TextBox {
        hyperlink: None,
        id: node(880),
        anchor: Some(DrawingAnchor {
            horizontal: AnchorHorizontal {
                relative_from: HorizontalAnchor::Column,
                position: HorizontalPosition::Align(HorizontalAlign::Left),
            },
            vertical: at_paragraph_top(),
            wrap: WrapMode::Square,
            wrap_text: None,
            wrap_distances: WrapDistances::default(),
            wrap_polygon: None,
            behind_doc: false,
            allow_overlap: true,
        }),
        relative_height: None,
        extent: Some(Extent {
            width_emu: i64::from(WRAP_FLOAT_WIDTH.raw()) * 635,
            height_emu: i64::from(WRAP_FLOAT_HEIGHT.raw()) * 635,
        }),
        fill: None,
        border: None,
        body_properties: Default::default(),
        blocks: vec![BlockNode::Paragraph(Paragraph {
            id: node(881),
            properties: ParagraphProperties::default().into(),
            inlines: vec![run(882, "pull quote")],
        })],
        shadow: None,
    }));

    let control = wrap_cell(
        wrap_cell_table(Vec::new(), vec![wrap_filler(883)]),
        definitions.clone(),
    );
    let BlockFragment::Paragraph { lines, .. } = &control.blocks[1] else {
        panic!("expected the second cell paragraph");
    };
    assert_eq!(
        lines.lines[0].runs[0].origin.x,
        Twip::ZERO,
        "without the text box the following paragraph starts at the cell edge"
    );

    let cell = wrap_cell(
        wrap_cell_table(vec![text_box], vec![wrap_filler(884)]),
        definitions,
    );
    let BlockFragment::Paragraph { lines, .. } = &cell.blocks[1] else {
        panic!("expected the second cell paragraph");
    };
    let first = lines
        .lines
        .iter()
        .find(|line| !line.runs.is_empty())
        .expect("the following paragraph has text");
    assert!(
        first.runs[0].origin.x.raw() >= WRAP_FLOAT_WIDTH.raw(),
        "a floating text box must exclude the following paragraph in its own \
         cell; the line starts at {} with the box {} wide",
        first.runs[0].origin.x.raw(),
        WRAP_FLOAT_WIDTH.raw()
    );
}

#[test]
fn a_page_relative_float_centred_in_the_measure_narrows_the_trailing_edge() {
    use misty_office::docs::layout::document_layout::paginate_document;

    let body_start = Twip(1_440);
    let measure = Twip(9_360);
    let band_start = Twip(body_start.raw() + (measure.raw() - WRAP_FLOAT_WIDTH.raw()) / 2);
    let gap = Twip(band_start.raw() - body_start.raw());

    let (media, definitions) = media_defs();
    let float = wrap_float(
        890,
        media,
        HorizontalAnchor::Page,
        HorizontalPosition::Offset(i64::from(band_start.raw()) * 635),
        AnchorVertical {
            relative_from: VerticalAnchor::Page,
            position: VerticalPosition::Offset(i64::from(body_start.raw()) * 635),
        },
    );
    let body = |inlines: Vec<InlineNode>| {
        vec![
            BlockNode::Paragraph(Paragraph {
                id: node(891),
                properties: ParagraphProperties::default().into(),
                inlines,
            }),
            BlockNode::Paragraph(Paragraph {
                id: node(892),
                properties: ParagraphProperties::default().into(),
                inlines: vec![wrap_filler(893)],
            }),
        ]
    };
    let lines_of = |blocks: Vec<BlockNode>, definitions: Definitions| {
        let document = Document::new(node(894), blocks, definitions).unwrap();
        let layout = paginate_document(&document, &ParleyShaper::new());
        let placed = layout.pages[0]
            .placed
            .iter()
            .find(|placed| placed.fragment.node_id() == node(891))
            .expect("the anchoring paragraph is placed")
            .clone();
        let BlockFragment::Paragraph { lines, .. } = &placed.fragment else {
            panic!("expected a paragraph fragment");
        };
        lines.clone()
    };

    let control = lines_of(
        body(vec![wrap_filler(895)]),
        Definitions {
            media: definitions.media.clone(),
            ..Definitions::default()
        },
    );
    assert!(
        control
            .lines
            .iter()
            .filter(|line| !line.runs.is_empty())
            .any(|line| line_right_extent(line).raw() > gap.raw()),
        "without the float the paragraph reaches past the float's leading edge"
    );

    let wrapped = lines_of(body(vec![float, wrap_filler(896)]), definitions);
    let covered: Vec<_> = wrapped
        .lines
        .iter()
        .filter(|line| !line.runs.is_empty())
        .take(3)
        .collect();
    assert_eq!(covered.len(), 3, "the clearance covers several lines");
    for line in covered {
        assert_eq!(
            line.runs[0].origin.x,
            Twip::ZERO,
            "a float centred in the measure must not push the text to the far \
             side of the page"
        );
        assert!(
            line_right_extent(line).raw() <= gap.raw(),
            "text ran through the float: reached {} with the float at {}",
            line_right_extent(line).raw(),
            gap.raw()
        );
    }
}

#[test]
fn an_authored_wrap_text_decides_the_side_the_text_keeps() {
    let (media, definitions) = media_defs();

    let measure = wrap_cell_measure(&wrap_cell(
        wrap_cell_table(vec![wrap_filler(872)], Vec::new()),
        definitions.clone(),
    ));
    let offset = Twip(measure.raw() * 3 / 5);
    let band_end = Twip(offset.raw() + WRAP_FLOAT_WIDTH.raw());
    assert!(
        offset.raw() > measure.raw() - band_end.raw(),
        "the float must sit so the LEADING gap is the wider one, otherwise \
         `bothSides` and `right` would agree and this guard could not fail"
    );

    let laid_out = |wrap_text: Option<WrapSide>| {
        let float = wrap_float_sided(
            870,
            media,
            HorizontalAnchor::Column,
            HorizontalPosition::Offset(i64::from(offset.raw()) * 635),
            at_paragraph_top(),
            wrap_text,
        );
        let cell = wrap_cell(
            wrap_cell_table(vec![float, wrap_filler(871)], Vec::new()),
            definitions.clone(),
        );
        let lines = covered_lines(&cell.blocks[0]);
        assert!(
            !lines.is_empty(),
            "the float's clearance must cover at least one line of text, or \
             there is nothing for either case to be measured on"
        );
        lines
            .iter()
            .map(|line| {
                let start = line
                    .runs
                    .iter()
                    .map(|run| run.origin.x)
                    .min()
                    .expect("a covered line has a run");
                (start, line_right_extent(line))
            })
            .collect::<Vec<_>>()
    };

    for (start, end) in laid_out(None) {
        assert_eq!(
            start,
            Twip::ZERO,
            "with the default `bothSides` the text keeps its own leading edge"
        );
        assert!(
            end.raw() <= offset.raw(),
            "with the default `bothSides` the text stops at the float's leading edge: \
             ends at {end:?}, float starts at {offset:?}"
        );
    }

    for (start, _) in laid_out(Some(WrapSide::Right)) {
        assert!(
            start.raw() >= band_end.raw(),
            "an authored right-side wrapText puts the text beyond the float's \
             trailing edge: starts at {start:?}, float ends at {band_end:?}"
        );
    }
}

fn stepped_contour() -> Vec<PointEmu> {
    [
        (0, 1_200),
        (21_600, 1_200),
        (21_600, 7_200),
        (7_200, 7_200),
        (7_200, 21_600),
        (0, 21_600),
    ]
    .into_iter()
    .map(|(x_emu, y_emu)| PointEmu { x_emu, y_emu })
    .collect()
}

fn contour_float(
    id: u64,
    media: MediaId,
    relative_from: HorizontalAnchor,
    position: HorizontalPosition,
    wrap: WrapMode,
) -> InlineNode {
    let InlineNode::AnchoredDrawing(mut drawing) =
        wrap_float(id, media, relative_from, position, at_paragraph_top())
    else {
        unreachable!("wrap_float builds an anchored drawing");
    };
    drawing.anchor.wrap = wrap;
    drawing.anchor.wrap_polygon = Some(stepped_contour());
    InlineNode::AnchoredDrawing(drawing)
}

fn contour_inset(float_top: i32, top: i32, height: i32) -> i32 {
    let overlaps = |from: i32, to: i32| top < float_top + to && top + height > float_top + from;
    if overlaps(100, 600) {
        1_500
    } else if overlaps(600, 1_800) {
        500
    } else {
        0
    }
}

fn stacked_lines(blocks: &[BlockFragment], origin: i32) -> Vec<(i32, i32, i32)> {
    let mut out = Vec::new();
    let mut paragraph_top = origin;
    for block in blocks {
        let BlockFragment::Paragraph { lines, .. } = block else {
            panic!("expected a paragraph fragment");
        };
        let mut y = paragraph_top;
        for line in &lines.lines {
            if let Some(run) = line.runs.first() {
                out.push((y, line.height.raw(), run.origin.x.raw()));
            }
            y += line.height.raw();
        }
        paragraph_top += block.height().raw();
    }
    out
}

#[test]
fn a_tight_wrap_follows_its_contour_band_by_band_in_its_own_cell() {
    let (media, definitions) = media_defs();
    let laid_out = |wrap: WrapMode| {
        let float = contour_float(
            900,
            media,
            HorizontalAnchor::Column,
            HorizontalPosition::Offset(0),
            wrap,
        );
        let cell = wrap_cell(
            wrap_cell_table(
                vec![float, run(901, "A short anchor line.")],
                vec![wrap_filler(902)],
            ),
            definitions.clone(),
        );
        stacked_lines(&cell.blocks, 0)
    };

    let tight = laid_out(WrapMode::Tight);
    let mut beside_arm = 0;
    for &(top, height, x) in &tight {
        let expected = contour_inset(0, top, height);
        assert!(
            (x - expected).abs() <= 1,
            "the line at {top}..{} starts at {x}; the contour asks for {expected}",
            top + height
        );
        if expected == 500 {
            beside_arm += 1;
        }
    }
    assert!(
        beside_arm >= 2,
        "several lines must sit beside the contour's narrow arm: {tight:?}"
    );

    for (top, height, x) in laid_out(WrapMode::Square) {
        let expected = if top < WRAP_FLOAT_HEIGHT.raw() {
            1_500
        } else {
            0
        };
        assert!(
            (x - expected).abs() <= 1,
            "square wrap keeps the box: the line at {top}..{} starts at {x}, not {expected}",
            top + height
        );
    }
}

#[test]
fn a_page_relative_tight_wrap_follows_its_contour_in_the_following_paragraph() {
    use misty_office::docs::layout::document_layout::paginate_document;

    let (media, definitions) = media_defs();
    let float = contour_float(
        910,
        media,
        HorizontalAnchor::Page,
        HorizontalPosition::Offset(1_440 * 635),
        WrapMode::Tight,
    );
    let document = Document::new(
        node(911),
        vec![
            BlockNode::Paragraph(Paragraph {
                id: node(912),
                properties: ParagraphProperties::default().into(),
                inlines: vec![float, run(913, "Anchor.")],
            }),
            BlockNode::Paragraph(Paragraph {
                id: node(914),
                properties: ParagraphProperties::default().into(),
                inlines: vec![wrap_filler(915)],
            }),
        ],
        definitions,
    )
    .unwrap();
    let layout = paginate_document(&document, &ParleyShaper::new());
    let page = &layout.pages[0];
    let float_top = page
        .anchored
        .first()
        .expect("the float is placed")
        .rect
        .origin
        .y
        .raw();
    let mut checked = 0;
    let mut beside_arm = 0;
    for placed in &page.placed {
        for (top, height, x) in stacked_lines(
            std::slice::from_ref(&placed.fragment),
            placed.rect.origin.y.raw(),
        ) {
            let expected = contour_inset(float_top, top, height);
            assert!(
                (x - expected).abs() <= 1,
                "the line at {top}..{} starts at {x}; the contour asks for {expected}",
                top + height
            );
            checked += 1;
            if expected == 500 {
                beside_arm += 1;
            }
        }
    }
    assert!(
        checked >= 6 && beside_arm >= 2,
        "{checked} lines, {beside_arm} beside the arm"
    );
}

fn text_box_document(geometry: ShapeGeometry) -> Document {
    single_child_group_document(GroupChild::TextBox(GroupTextBox {
        hyperlink: None,
        id: node(91),
        offset: PointEmu { x_emu: 0, y_emu: 0 },
        extent: Extent {
            width_emu: 914_400,
            height_emu: 914_400,
        },
        geometry,
        preset: None,
        adjustments: Vec::new(),
        blocks: vec![BlockNode::Paragraph(Paragraph {
            id: node(92),
            properties: ParagraphProperties::default().into(),
            inlines: vec![run(93, "Inside the shape")],
        })],
        fill: None,
        border: None,
        body_properties: TextBoxBodyProperties::default(),
        flip_h: false,
        flip_v: false,
        rotation: None,
        shadow: None,
    }))
}

fn text_origin_x(document: &Document) -> i32 {
    let content = only_anchor_content(document);
    let AnchorContent::TextBox { content_layout, .. } = &content else {
        panic!("expected a text box, got {content:?}");
    };
    content_layout.origin.x.raw()
}

#[test]
fn shape_text_flows_inside_the_geometrys_text_rectangle() {
    let rectangle = text_origin_x(&text_box_document(ShapeGeometry::Rectangle));
    let ellipse = text_origin_x(&text_box_document(ShapeGeometry::Ellipse));
    let side = 1_440.0_f64;
    let inscribed = ((1.0 - std::f64::consts::FRAC_1_SQRT_2) / 2.0 * side).round() as i32;
    assert!(
        (ellipse - rectangle - inscribed).abs() <= 2,
        "the ellipse's text starts {inscribed} twips further in than the rectangle's (rectangle {rectangle}, ellipse {ellipse})"
    );
    assert_eq!(rectangle, 144, "a rectangle's text box is unchanged");
}
