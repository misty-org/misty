use misty_office::docs::layout::block::BlockFragment;
use misty_office::docs::layout::compose::compose_page;
use misty_office::docs::layout::display::{DisplayList, PaintItem};
use misty_office::docs::layout::document_layout::{
    DEFAULT_TILE_HEIGHT, LayoutView, ReflowRefused, paginate_document,
    paginate_document_after_edit_in, paginate_document_in, paginate_document_view,
};
use misty_office::docs::layout::flow::ReviewView;
use misty_office::docs::layout::hittest::LayoutSnapshot;
use misty_office::docs::layout::incremental::{DirtySet, GalleyCache};
use misty_office::docs::layout::model::ModelPos;
use misty_office::docs::layout::page::{Page, PaginatedLayout};
use misty_office::docs::layout::reflow_scroll;
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::layout::units::{Point, Twip};
use misty_office::docs::model::NodeId;
use misty_office::docs::model::v1::BorderEdge;
use misty_office::docs::model::v1::Drawing;
use misty_office::docs::model::v1::Extent;
use misty_office::docs::model::v1::Field;
use misty_office::docs::model::v1::FieldKind;
use misty_office::docs::model::v1::LineNumbering;
use misty_office::docs::model::v1::MediaId;
use misty_office::docs::model::v1::MediaReference;
use misty_office::docs::model::v1::RgbColor;
use misty_office::docs::model::v1::Rgba;
use misty_office::docs::model::v1::TableWidth;
use misty_office::docs::model::v1::Watermark;
use misty_office::docs::model::v1::WatermarkContent;
use misty_office::docs::model::v1::WatermarkLayout;
use misty_office::docs::model::v1::WatermarkText;
use misty_office::docs::model::v1::{
    BlockNode, DefinitionMap, Definitions, Document, GridColumn, HeaderFooter, HeaderFooterId,
    HeaderFooterKind, HeaderFooterRef, InlineNode, PageBorderDisplay, PageBorderOffset,
    PageBorders, PageMargins, PageSize, PageVerticalAlignment, Paragraph, ParagraphProperties, Run,
    RunProperties, SectionBoundary, SectionColumns, SectionId, SectionType, Table, TableCell,
    TableCellProperties, TableProperties, TableRow, TableRowProperties,
};

const COLUMN: Twip = Twip(5_400);
const TILE: Twip = Twip(2_880);
const GUTTER: Twip = Twip(360);

const DESCENT_ROUNDING: Twip = Twip(1);

fn reflow() -> LayoutView {
    LayoutView::reflow(COLUMN, TILE, GUTTER).expect("a 3.75in column in a 2in tile is a valid view")
}

fn node(id: u64) -> NodeId {
    NodeId::from_parts(id, 1).expect("a non-zero test node id")
}

fn run(id: u64, text: &str) -> InlineNode {
    InlineNode::Run(Run {
        id: node(id),
        properties: RunProperties::default().into(),
        text: text.to_owned(),
    })
}

fn paragraph(id: u64, inlines: Vec<InlineNode>) -> BlockNode {
    BlockNode::Paragraph(Paragraph {
        id: node(id),
        properties: ParagraphProperties::default().into(),
        inlines,
    })
}

fn paragraph_with(id: u64, properties: ParagraphProperties, text: &str) -> BlockNode {
    BlockNode::Paragraph(Paragraph {
        id: node(id),
        properties: properties.into(),
        inlines: vec![run(id + 1_000_000, text)],
    })
}

const LINE: &str = "The quick brown fox jumps over the lazy dog and keeps on running. ";

fn letter_section(id: u64) -> SectionBoundary {
    SectionBoundary {
        id: SectionId::new(node(id)),
        page_size: PageSize {
            width_twips: 12_240,
            height_twips: 15_840,
        },
        page_margins: PageMargins {
            top_twips: 1_440,
            bottom_twips: 1_440,
            start_twips: 1_440,
            end_twips: 1_440,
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
    }
}

fn draft_watermark() -> Watermark {
    Watermark {
        content: WatermarkContent::Text(WatermarkText {
            text: "DRAFT".to_owned(),
            font: None,
            size_half_points: None,
            color: Rgba {
                r: 192,
                g: 192,
                b: 192,
                a: 255,
            },
            bold: false,
            italic: false,
            shape_box: None,
        }),
        layout: WatermarkLayout::Diagonal,
        semi_transparent: true,
    }
}

fn document(body: Vec<BlockNode>, definitions: Definitions) -> Document {
    Document::new(node(9_000_000), body, definitions).expect("a well-formed test document")
}

fn prose(paragraphs: usize) -> Document {
    document(
        (0..paragraphs)
            .map(|i| {
                paragraph(
                    i as u64 + 1_000_000,
                    vec![run(i as u64 + 2_000_000, &LINE.repeat(3))],
                )
            })
            .collect(),
        Definitions {
            sections: vec![letter_section(7_000_001)],
            ..Definitions::default()
        },
    )
}

fn painted_bounds(item: &PaintItem) -> Option<(Twip, Twip, Twip, Twip)> {
    let of_rect = |rect: &misty_office::docs::layout::units::Rect| {
        Some((rect.origin.x, rect.origin.y, rect.right(), rect.bottom()))
    };
    match item {
        PaintItem::Glyphs { run } => {
            let inked = run
                .glyphs
                .iter()
                .rposition(|glyph| !glyph.is_whitespace)
                .map_or(0, |last| {
                    run.glyphs[..=last]
                        .iter()
                        .map(|glyph| glyph.advance.raw())
                        .sum()
                });
            Some((
                run.origin.x,
                run.origin.y - run.ascent,
                run.origin.x + Twip(inked),
                run.origin.y + run.descent,
            ))
        }
        PaintItem::Rect { rect, .. }
        | PaintItem::Ellipse { rect, .. }
        | PaintItem::RoundedRect { rect, .. }
        | PaintItem::Image { rect, .. } => of_rect(rect),
        PaintItem::Line { from, to, .. } => Some((
            from.x.min(to.x),
            from.y.min(to.y),
            from.x.max(to.x),
            from.y.max(to.y),
        )),
        PaintItem::Polygon { points, .. } => {
            let mut bounds: Option<(Twip, Twip, Twip, Twip)> = None;
            for point in points {
                bounds = Some(match bounds {
                    None => (point.x, point.y, point.x, point.y),
                    Some((l, t, r, b)) => (
                        l.min(point.x),
                        t.min(point.y),
                        r.max(point.x),
                        b.max(point.y),
                    ),
                });
            }
            bounds
        }
        _ => None,
    }
}

fn painted_extent(page: &Page) -> Option<(Twip, Twip, Twip, Twip)> {
    let list: DisplayList = compose_page(page);
    let mut union: Option<(Twip, Twip, Twip, Twip)> = None;
    for item in &list.items {
        let Some((l, t, r, b)) = painted_bounds(item) else {
            continue;
        };
        union = Some(match union {
            None => (l, t, r, b),
            Some((ul, ut, ur, ub)) => (ul.min(l), ut.min(t), ur.max(r), ub.max(b)),
        });
    }
    union
}

fn stacked_glyph_column(layout: &PaginatedLayout) -> Vec<(i32, i32, i32, u32)> {
    let mut out = Vec::new();
    let mut offset = 0i32;
    for page in &layout.pages {
        for item in &compose_page(page).items {
            if let PaintItem::Glyphs { run } = item {
                let advance: i32 = run.glyphs.iter().map(|glyph| glyph.advance.raw()).sum();
                out.push((
                    run.origin.x.raw(),
                    run.origin.y.raw() + offset,
                    advance,
                    run.glyphs.len() as u32,
                ));
            }
        }
        offset += page.page_size.height.raw();
    }
    out
}

fn inertness_corpus() -> Vec<(&'static str, Document)> {
    let mut headers = DefinitionMap::default();
    headers.insert(
        HeaderFooterId::new(node(300)),
        HeaderFooter {
            blocks: vec![paragraph(310, vec![run(311, "The running header")])],
        },
    );
    let mut footers = DefinitionMap::default();
    footers.insert(
        HeaderFooterId::new(node(400)),
        HeaderFooter {
            blocks: vec![paragraph(410, vec![run(411, "The running footer")])],
        },
    );

    let mut banded = letter_section(7_000_001);
    banded.headers = vec![HeaderFooterRef {
        kind: HeaderFooterKind::Default,
        reference: HeaderFooterId::new(node(300)),
    }];
    banded.footers = vec![HeaderFooterRef {
        kind: HeaderFooterKind::Default,
        reference: HeaderFooterId::new(node(400)),
    }];

    let mut two_columns = letter_section(7_000_001);
    two_columns.columns.count = 2;

    let mut bordered = letter_section(7_000_001);
    bordered.page_borders = PageBorders {
        top: Some(BorderEdge {
            style: "single".to_owned(),
            size_eighth_points: Some(8),
            color: Some(RgbColor { r: 0, g: 0, b: 0 }),
            space_points: None,
            theme_color: None,
        }),
        bottom: None,
        start: None,
        end: None,
        display: Some(PageBorderDisplay::AllPages),
        offset_from: Some(PageBorderOffset::Page),
    };

    let mut numbered = letter_section(7_000_001);
    numbered.line_numbering = LineNumbering {
        count_by: Some(1),
        start: Some(1),
        distance: None,
        restart: None,
    };

    let mut stamped = letter_section(7_000_001);
    stamped.watermark = Some(draft_watermark());

    let mut centred = letter_section(7_000_001);
    centred.vertical_alignment = Some(PageVerticalAlignment::Center);

    let mut first = letter_section(7_000_001);
    let mut second = letter_section(7_000_002);
    second.section_type = Some(SectionType::NextPage);
    first.section_type = Some(SectionType::NextPage);

    vec![
        ("prose", prose(12)),
        (
            "header and footer",
            document(
                vec![
                    paragraph(100, vec![run(101, &LINE.repeat(4))]),
                    paragraph(110, vec![run(111, &LINE.repeat(4))]),
                ],
                Definitions {
                    sections: vec![banded],
                    headers,
                    footers,
                    ..Definitions::default()
                },
            ),
        ),
        (
            "two newspaper columns",
            document(
                (0..8)
                    .map(|i| {
                        paragraph(
                            i as u64 + 1_000_000,
                            vec![run(i as u64 + 2_000_000, &LINE.repeat(3))],
                        )
                    })
                    .collect(),
                Definitions {
                    sections: vec![two_columns],
                    ..Definitions::default()
                },
            ),
        ),
        (
            "a page border",
            document(
                vec![paragraph(100, vec![run(101, &LINE.repeat(4))])],
                Definitions {
                    sections: vec![bordered],
                    ..Definitions::default()
                },
            ),
        ),
        (
            "margin line numbers",
            document(
                vec![paragraph(100, vec![run(101, &LINE.repeat(4))])],
                Definitions {
                    sections: vec![numbered],
                    ..Definitions::default()
                },
            ),
        ),
        (
            "a watermark",
            document(
                vec![paragraph(100, vec![run(101, &LINE.repeat(4))])],
                Definitions {
                    sections: vec![stamped],
                    ..Definitions::default()
                },
            ),
        ),
        (
            "a vertically centred section",
            document(
                vec![paragraph(100, vec![run(101, "One short line")])],
                Definitions {
                    sections: vec![centred],
                    ..Definitions::default()
                },
            ),
        ),
        (
            "two sections",
            document(
                vec![
                    paragraph_with(
                        100,
                        ParagraphProperties {
                            section_break: Some(SectionId::new(node(7_000_001))),
                            ..ParagraphProperties::default()
                        },
                        &LINE.repeat(3),
                    ),
                    paragraph(200, vec![run(201, &LINE.repeat(3))]),
                ],
                Definitions {
                    sections: vec![first, second],
                    ..Definitions::default()
                },
            ),
        ),
        ("a forced page break", page_break_document()),
        ("a table in the flow", table_document()),
        ("a NUMPAGES field", field_document()),
    ]
}

#[test]
fn paged_is_what_the_driver_produced_before_the_view_parameter_existed() {
    let shaper = ParleyShaper::new();
    for (name, doc) in inertness_corpus() {
        let before = paginate_document(&doc, &shaper);
        let after = paginate_document_in(&doc, &shaper, ReviewView::Editing, LayoutView::Paged);
        assert_eq!(
            before.pages.len(),
            after.pages.len(),
            "{name}: naming Paged changed the page count"
        );
        for (index, (a, b)) in before.pages.iter().zip(after.pages.iter()).enumerate() {
            assert_eq!(a, b, "{name}: naming Paged changed page {index}");
        }
        assert_eq!(
            paginate_document_view(&doc, &shaper, ReviewView::Markup),
            paginate_document_in(&doc, &shaper, ReviewView::Markup, LayoutView::Paged),
            "{name}: naming Paged changed the markup layout"
        );
    }
}

#[test]
fn nothing_is_painted_past_the_requested_reflow_column() {
    let shaper = ParleyShaper::new();
    let doc = prose(14);
    let layout = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());

    for page in &layout.pages {
        assert_eq!(
            page.page_size.width,
            COLUMN + GUTTER + GUTTER,
            "tile {} is the column plus both gutters wide",
            page.number
        );
        let (left, _, right, _) =
            painted_extent(page).expect("every tile of a prose body paints something");
        assert!(
            right <= page.page_size.width,
            "tile {} paints out to {} past its own {} width",
            page.number,
            right.raw(),
            page.page_size.width.raw()
        );
        assert!(
            right <= GUTTER + COLUMN,
            "tile {} paints out to {}, past the {} twip column it was asked for",
            page.number,
            right.raw(),
            (GUTTER + COLUMN).raw()
        );
        assert!(
            left >= Twip::ZERO,
            "tile {} paints at {} — off the left of the raster",
            page.number,
            left.raw()
        );
    }
    assert!(
        layout.pages.len() > 1,
        "a 2in tile cuts a 14-paragraph body into more than one tile"
    );
}

#[test]
fn the_painted_column_is_the_same_wherever_the_tile_cuts_fall() {
    let shaper = ParleyShaper::new();
    let doc = prose(16);

    let short = LayoutView::reflow(COLUMN, Twip(2_880), GUTTER).expect("a 2in tile");
    let tall = LayoutView::reflow(COLUMN, Twip(4_320), GUTTER).expect("a 3in tile");
    let taller = LayoutView::reflow(COLUMN, DEFAULT_TILE_HEIGHT, GUTTER).expect("an 11in tile");

    let a = paginate_document_in(&doc, &shaper, ReviewView::Editing, short);
    let b = paginate_document_in(&doc, &shaper, ReviewView::Editing, tall);
    let c = paginate_document_in(&doc, &shaper, ReviewView::Editing, taller);
    assert!(
        a.pages.len() > b.pages.len() && b.pages.len() > c.pages.len(),
        "the three tile heights must actually cut the document differently: {} / {} / {}",
        a.pages.len(),
        b.pages.len(),
        c.pages.len()
    );

    let column_a = stacked_glyph_column(&a);
    assert!(!column_a.is_empty(), "the fixture paints glyphs");
    for (name, other) in [("4320-twip", &b), ("15840-twip", &c)] {
        let column = stacked_glyph_column(other);
        assert_eq!(
            column_a.len(),
            column.len(),
            "a {name} tiling painted {} glyph runs against the 2880-twip tiling's {}",
            column.len(),
            column_a.len()
        );
        for (index, (first, second)) in column_a.iter().zip(column.iter()).enumerate() {
            assert_eq!(
                first, second,
                "glyph run {index} moved between a 2880-twip tiling and a {name} tiling: \
                 {first:?} vs {second:?}"
            );
        }
    }
}

#[test]
fn no_reflow_tile_is_taller_than_its_content_and_nothing_falls_off_it() {
    let shaper = ParleyShaper::new();
    let doc = prose(16);
    let layout = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());

    for page in &layout.pages {
        let content = page
            .placed
            .iter()
            .chain(page.footnotes.iter())
            .map(|placed| placed.rect.bottom())
            .max()
            .expect("a tile of a prose body places content");
        assert_eq!(
            page.page_size.height,
            content,
            "tile {} is {} twips tall but its content ends at {}",
            page.number,
            page.page_size.height.raw(),
            content.raw()
        );
        assert_eq!(
            page.content_area.size.height,
            content - page.content_area.origin.y,
            "tile {}'s content area was not trimmed with its page box",
            page.number
        );
        let (_, top, _, bottom) = painted_extent(page).expect("a tile paints something");
        assert!(
            bottom <= page.page_size.height + DESCENT_ROUNDING,
            "tile {} paints down to {}, past its own {} height — the trim clipped content",
            page.number,
            bottom.raw(),
            page.page_size.height.raw()
        );
        assert!(
            top >= Twip::ZERO,
            "tile {} paints above its own top edge, at {}",
            page.number,
            top.raw()
        );
    }
}

#[test]
fn trimming_a_trimmed_tile_changes_nothing() {
    let shaper = ParleyShaper::new();
    let doc = prose(10);
    let once = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());
    let twice = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());
    assert_eq!(once, twice);

    let mut cache = GalleyCache::new();
    let incremental = paginate_document_after_edit_in(
        &doc,
        &shaper,
        &mut cache,
        &DirtySet::new(),
        ReviewView::Editing,
        Some(once.clone()),
        reflow(),
    )
    .layout;
    assert_eq!(
        once.pages.iter().map(|p| p.page_size).collect::<Vec<_>>(),
        incremental
            .pages
            .iter()
            .map(|p| p.page_size)
            .collect::<Vec<_>>(),
        "an incremental pass re-trimmed tiles that were already trimmed"
    );
}

#[test]
fn every_model_position_stays_reachable_in_reflow() {
    let shaper = ParleyShaper::new();
    let doc = prose(9);
    let paged = paginate_document(&doc, &shaper);
    let reflowed = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());

    let positions = |layout: &PaginatedLayout| -> Vec<ModelPos> {
        let mut out = Vec::new();
        for page in &layout.pages {
            for placed in &page.placed {
                if let BlockFragment::Paragraph { id, lines, .. } = &placed.fragment {
                    for line in &lines.lines {
                        for glyph_run in &line.runs {
                            for glyph in &glyph_run.glyphs {
                                out.push(ModelPos::new(*id, glyph.cluster));
                            }
                        }
                    }
                }
            }
        }
        out.sort_by_key(|pos| (pos.node, pos.offset));
        out.dedup();
        out
    };

    let paged_positions = positions(&paged);
    assert!(!paged_positions.is_empty(), "the fixture carries text");
    assert_eq!(
        paged_positions,
        positions(&reflowed),
        "reflow lost or invented model positions — the document is no longer the same document"
    );

    let snapshot = LayoutSnapshot::new(&reflowed);
    for pos in &paged_positions {
        let (page, rect) = snapshot
            .caret_rect(*pos)
            .unwrap_or_else(|| panic!("no caret rect in reflow for {pos:?}"));
        let midpoint = Point::new(
            rect.origin.x,
            rect.origin.y + Twip(rect.size.height.raw() / 2),
        );
        let hit = snapshot
            .hit_test(page, midpoint)
            .unwrap_or_else(|| panic!("hit-testing a reflow caret rect for {pos:?} found nothing"));
        assert_eq!(
            hit.pos, *pos,
            "a click on the caret of {pos:?} in reflow landed at {:?}",
            hit.pos
        );
    }
}

#[test]
fn a_reflow_pass_does_not_touch_the_document() {
    let shaper = ParleyShaper::new();
    let doc = prose(9);
    let before = serde_json::to_string(&doc).expect("the model serializes");

    let layout = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());
    assert!(!layout.pages.is_empty());

    assert_eq!(
        before,
        serde_json::to_string(&doc).expect("the model serializes"),
        "a reflow pass changed the document"
    );
    let section = &doc.definitions().sections[0];
    assert_eq!(
        (
            section.page_size.width_twips,
            section.page_margins.start_twips
        ),
        (12_240, 1_440),
        "the section still describes US-Letter with 1in margins"
    );
}

fn page_break_document() -> Document {
    document(
        (0..4)
            .map(|i| {
                paragraph_with(
                    i as u64 * 10 + 1,
                    ParagraphProperties {
                        page_break_before: Some(true),
                        keep_next: Some(true),
                        keep_lines: Some(true),
                        widow_control: Some(true),
                        ..ParagraphProperties::default()
                    },
                    "One short line",
                )
            })
            .collect(),
        Definitions {
            sections: vec![letter_section(7_000_001)],
            ..Definitions::default()
        },
    )
}

#[test]
fn the_page_shaped_break_constraints_are_suspended() {
    let shaper = ParleyShaper::new();
    let doc = page_break_document();

    assert_eq!(
        paginate_document(&doc, &shaper).page_count(),
        4,
        "on paper, four pageBreakBefore paragraphs are four pages"
    );
    let reflowed = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());
    assert_eq!(
        reflowed.page_count(),
        1,
        "in reflow, four short paragraphs are one tile — the break constraints are suspended"
    );
    for placed in &reflowed.pages[0].placed {
        if let BlockFragment::Paragraph { break_control, .. } = &placed.fragment {
            assert!(
                break_control.is_default(),
                "a reflow fragment still carries a page-shaped break constraint"
            );
        }
    }
}

#[test]
fn reflow_suppresses_every_piece_of_page_furniture() {
    let shaper = ParleyShaper::new();
    let mut headers = DefinitionMap::default();
    headers.insert(
        HeaderFooterId::new(node(300)),
        HeaderFooter {
            blocks: vec![paragraph(310, vec![run(311, "The running header")])],
        },
    );
    let mut footers = DefinitionMap::default();
    footers.insert(
        HeaderFooterId::new(node(400)),
        HeaderFooter {
            blocks: vec![paragraph(410, vec![run(411, "The running footer")])],
        },
    );
    let mut section = letter_section(7_000_001);
    section.headers = vec![HeaderFooterRef {
        kind: HeaderFooterKind::Default,
        reference: HeaderFooterId::new(node(300)),
    }];
    section.footers = vec![HeaderFooterRef {
        kind: HeaderFooterKind::Default,
        reference: HeaderFooterId::new(node(400)),
    }];
    section.page_borders = PageBorders {
        top: Some(BorderEdge {
            style: "single".to_owned(),
            size_eighth_points: Some(8),
            color: Some(RgbColor { r: 0, g: 0, b: 0 }),
            space_points: None,
            theme_color: None,
        }),
        bottom: None,
        start: None,
        end: None,
        display: Some(PageBorderDisplay::AllPages),
        offset_from: Some(PageBorderOffset::Page),
    };
    section.line_numbering = LineNumbering {
        count_by: Some(1),
        start: Some(1),
        distance: None,
        restart: None,
    };
    section.watermark = Some(draft_watermark());

    let doc = document(
        vec![
            paragraph(100, vec![run(101, &LINE.repeat(3))]),
            paragraph(110, vec![run(111, &LINE.repeat(3))]),
        ],
        Definitions {
            sections: vec![section],
            headers,
            footers,
            ..Definitions::default()
        },
    );

    let paged = paginate_document(&doc, &shaper);
    let first = &paged.pages[0];
    assert!(!first.header.is_empty(), "the paged page has a header");
    assert!(!first.footer.is_empty(), "the paged page has a footer");
    assert!(first.page_borders.is_some(), "the paged page has a border");
    assert!(
        !first.line_numbers.is_empty(),
        "the paged page has line numbers"
    );
    assert!(first.watermark.is_some(), "the paged page has a watermark");

    for page in &paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow()).pages {
        assert!(page.header.is_empty(), "tile {} has a header", page.number);
        assert!(page.footer.is_empty(), "tile {} has a footer", page.number);
        assert!(
            page.page_borders.is_none(),
            "tile {} has a page border",
            page.number
        );
        assert!(
            page.line_numbers.is_empty(),
            "tile {} has margin line numbers",
            page.number
        );
        assert!(
            page.watermark.is_none(),
            "tile {} has a watermark",
            page.number
        );
        assert!(
            page.separators.is_empty(),
            "tile {} has a column separator",
            page.number
        );
        assert_eq!(
            page.content_area.origin.y,
            Twip::ZERO,
            "tile {} reserved a top band that cannot exist",
            page.number
        );
    }
}

#[test]
fn a_multi_column_section_reflows_into_one_column() {
    let shaper = ParleyShaper::new();
    let mut section = letter_section(7_000_001);
    section.columns.count = 3;
    section.columns.separator = Some(true);
    let doc = document(
        (0..10)
            .map(|i| {
                paragraph(
                    i as u64 + 1_000_000,
                    vec![run(i as u64 + 2_000_000, &LINE.repeat(3))],
                )
            })
            .collect(),
        Definitions {
            sections: vec![section],
            ..Definitions::default()
        },
    );

    let layout = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());
    for page in &layout.pages {
        assert_eq!(
            page.content_area.size.width,
            COLUMN,
            "tile {} flows at {} rather than the whole {} column",
            page.number,
            page.content_area.size.width.raw(),
            COLUMN.raw()
        );
        assert!(
            page.separators.is_empty(),
            "tile {} drew a column separator",
            page.number
        );
    }
    assert!(
        paginate_document(&doc, &shaper).pages[0]
            .placed
            .iter()
            .any(|placed| placed.rect.size.width < COLUMN),
        "the same document paginates into narrow columns on paper"
    );
}

#[test]
fn a_section_break_does_not_cut_a_tile() {
    let shaper = ParleyShaper::new();
    let mut first = letter_section(7_000_001);
    first.section_type = Some(SectionType::NextPage);
    let mut second = letter_section(7_000_002);
    second.section_type = Some(SectionType::NextPage);
    let doc = document(
        vec![
            paragraph_with(
                100,
                ParagraphProperties {
                    section_break: Some(SectionId::new(node(7_000_001))),
                    ..ParagraphProperties::default()
                },
                "Section one",
            ),
            paragraph(200, vec![run(201, "Section two")]),
        ],
        Definitions {
            sections: vec![first, second],
            ..Definitions::default()
        },
    );

    assert_eq!(
        paginate_document(&doc, &shaper).page_count(),
        2,
        "on paper a nextPage break is a new page"
    );
    assert_eq!(
        paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow()).page_count(),
        1,
        "in reflow two short sections share one tile"
    );
}

fn field_document() -> Document {
    document(
        (0..40)
            .map(|i| {
                BlockNode::Paragraph(Paragraph {
                    id: node(i as u64 * 10 + 1),
                    properties: ParagraphProperties::default().into(),
                    inlines: vec![
                        run(i as u64 * 10 + 2, &LINE.repeat(3)),
                        InlineNode::Field(Box::new(Field {
                            id: node(i as u64 * 10 + 3),
                            instruction: " NUMPAGES ".to_owned(),
                            kind: FieldKind::parse(" NUMPAGES "),
                            inlines: vec![run(i as u64 * 10 + 4, "1")],
                            form: None,
                            update: Default::default(),
                        })),
                    ],
                })
            })
            .collect(),
        Definitions {
            sections: vec![letter_section(7_000_001)],
            ..Definitions::default()
        },
    )
}

#[test]
fn a_page_count_field_refuses_rather_than_printing_a_tile_count() {
    let shaper = ParleyShaper::new();
    let doc = field_document();

    let field_values = |layout: &PaginatedLayout| -> Vec<String> {
        let mut out = Vec::new();
        for page in &layout.pages {
            for placed in &page.placed {
                if let BlockFragment::Paragraph { lines, .. } = &placed.fragment {
                    for line in &lines.lines {
                        for field in &line.fields {
                            out.push(field.value.clone());
                        }
                    }
                }
            }
        }
        out
    };

    let paged = field_values(&paginate_document(&doc, &shaper));
    assert!(!paged.is_empty(), "the fixture carries NUMPAGES fields");
    assert!(
        paged.iter().all(|value| value.parse::<u32>().is_ok()),
        "on paper NUMPAGES prints a number: {paged:?}"
    );

    let reflow_layout = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());
    assert_ne!(
        reflow_layout.pages.len().to_string(),
        paged[0],
        "the fixture must tile to a different count than it paginates to, or this guard proves \
         nothing"
    );
    let reflowed = field_values(&reflow_layout);
    assert_eq!(reflowed.len(), paged.len(), "reflow lost a field");
    for value in &reflowed {
        assert!(
            value.parse::<u32>().is_err(),
            "a reflow NUMPAGES field printed {value:?} as though tiles were pages"
        );
    }
}

#[test]
fn reflow_geometry_that_is_not_a_reading_column_is_refused_with_a_reason() {
    let cases: Vec<(LayoutView, Result<LayoutView, ReflowRefused>, &str)> = Vec::new();
    drop(cases);

    let too_narrow =
        LayoutView::reflow(Twip(390), TILE, GUTTER).expect_err("390 twips is a quarter inch");
    assert_eq!(too_narrow, ReflowRefused::ColumnTooNarrow(Twip(390)));
    assert!(
        too_narrow.reason().contains("390"),
        "{}",
        too_narrow.reason()
    );
    assert!(
        too_narrow.reason().contains("1440"),
        "{}",
        too_narrow.reason()
    );

    let too_wide =
        LayoutView::reflow(Twip(50_000), TILE, GUTTER).expect_err("50,000 twips is 34in");
    assert_eq!(too_wide, ReflowRefused::ColumnTooWide(Twip(50_000)));
    assert!(too_wide.reason().contains("50000"), "{}", too_wide.reason());

    let too_short = LayoutView::reflow(COLUMN, Twip(1_000), GUTTER).expect_err("a 0.7in tile");
    assert_eq!(too_short, ReflowRefused::TileTooShort(Twip(1_000)));
    assert!(
        too_short.reason().contains("2880"),
        "{}",
        too_short.reason()
    );

    let too_tall = LayoutView::reflow(COLUMN, Twip(60_000), GUTTER).expect_err("a 41in tile");
    assert_eq!(too_tall, ReflowRefused::TileTooTall(Twip(60_000)));
    assert!(
        too_tall.reason().contains("canvas"),
        "{}",
        too_tall.reason()
    );

    let negative = LayoutView::reflow(COLUMN, TILE, Twip(-1)).expect_err("a negative gutter");
    assert_eq!(negative, ReflowRefused::GutterOutOfRange(Twip(-1)));
    let swallowing = LayoutView::reflow(COLUMN, TILE, COLUMN + Twip(1))
        .expect_err("a gutter wider than the column it pads");
    assert_eq!(
        swallowing,
        ReflowRefused::GutterOutOfRange(COLUMN + Twip(1))
    );

    assert!(LayoutView::reflow(Twip(1_440), Twip(2_880), Twip::ZERO).is_ok());
    assert!(LayoutView::reflow(Twip(31_680), Twip(47_520), Twip::ZERO).is_ok());
}

#[test]
fn reflow_reports_what_this_document_approximates_and_paged_reports_none() {
    let view = reflow();
    assert!(view.is_reflow());
    assert!(!LayoutView::Paged.is_reflow());

    for (name, doc) in inertness_corpus() {
        assert!(
            LayoutView::Paged.approximations(&doc).is_empty(),
            "paged reported approximations for {name}"
        );
    }

    let plain = view.approximations(&prose(4));
    assert!(
        plain.is_empty(),
        "plain prose approximates nothing, but {} sentences were reported: {plain:?}",
        plain.len()
    );

    let fielded = view.approximations(&field_document());
    assert_eq!(
        fielded.len(),
        1,
        "a document whose only reflow casualty is a NUMPAGES field: {fielded:?}"
    );
    assert!(
        fielded[0].contains("PAGE or NUMPAGES"),
        "the reported sentence is not the field one: {fielded:?}"
    );

    let wide = view.approximations(&table_document());
    assert_eq!(
        wide.len(),
        1,
        "the table fixture's only reflow note is that it scrolls: {wide:?}"
    );
    assert!(
        wide[0].contains("wider than the reading column") && wide[0].contains("scrolls sideways"),
        "the over-wide table is not reported as scrolling: {wide:?}"
    );
    assert!(
        !wide[0].contains("fitted"),
        "a scrolled table was reported as fitted: {wide:?}"
    );

    let pictured = view.approximations(&image_document(6_400_800, 3_200_400));
    assert!(
        pictured.iter().any(|sentence| sentence.contains("fitted")),
        "an over-wide image is not reported as fitted: {pictured:?}"
    );

    let roomy = LayoutView::reflow(Twip(13_000), TILE, GUTTER).expect("a 9in reading column");
    assert!(
        roomy.approximations(&table_document()).is_empty(),
        "a table that fits was still reported as over-wide"
    );
}

const TABLE_COLS: u64 = 4;
const TABLE_ROWS: u64 = 6;

fn table_cell_paragraph(row: u64, col: u64) -> NodeId {
    node(310 + row * 40 + col * 6 + 1)
}

fn table_document() -> Document {
    table_document_rows(TABLE_ROWS)
}

fn table_document_rows(rows: u64) -> Document {
    table_document_with(rows, false)
}

/// [`table_document_rows`], with its first row a header or not.
fn table_document_with(rows: u64, header: bool) -> Document {
    let cell = |id: u64, text: &str| TableCell {
        id: node(id),
        properties: TableCellProperties::default(),
        blocks: vec![paragraph(id + 1, vec![run(id + 2, text)])],
    };
    document(
        vec![
            paragraph(100, vec![run(101, &LINE.repeat(2))]),
            BlockNode::Table(Box::new(Table {
                id: node(200),
                properties: TableProperties {
                    width: Some(TableWidth::dxa(12_960)),
                    ..TableProperties::default()
                },
                grid_change: None,
                grid: (0..TABLE_COLS)
                    .map(|_| GridColumn {
                        width_twips: Some(3_240),
                    })
                    .collect(),
                rows: (0..rows)
                    .map(|r| TableRow {
                        id: node(300 + r * 40),
                        properties: TableRowProperties {
                            header: header && r == 0,
                            ..TableRowProperties::default()
                        },
                        cells: (0..TABLE_COLS)
                            .map(|c| cell(310 + r * 40 + c * 6, "cell text"))
                            .collect(),
                    })
                    .collect(),
            })),
            paragraph(900, vec![run(901, &LINE.repeat(2))]),
        ],
        Definitions {
            sections: vec![letter_section(7_000_001)],
            ..Definitions::default()
        },
    )
}

#[test]
fn a_wide_table_keeps_its_widths_in_reflow_and_its_tiles_still_trim() {
    let shaper = ParleyShaper::new();
    let doc = table_document();
    let layout = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());
    assert!(layout.pages.len() > 1, "a 2in tile cuts this fixture");

    let mut widest = 0;
    for (index, page) in layout.pages.iter().enumerate() {
        let mut has_table = false;
        for placed in &page.placed {
            match &placed.fragment {
                BlockFragment::TableRow { cells, .. } => {
                    has_table = true;
                    let extent = cells
                        .iter()
                        .map(|cell| (cell.x + cell.width).raw())
                        .max()
                        .unwrap_or(0);
                    widest = widest.max(extent);
                }
                paragraph @ BlockFragment::Paragraph { .. } => {
                    let mut list = DisplayList::new();
                    let lone = Page {
                        placed: vec![misty_office::docs::layout::page::PlacedFragment {
                            fragment: paragraph.clone(),
                            rect: placed.rect,
                            section: placed.section,
                        }],
                        ..page.clone()
                    };
                    list.items.extend(compose_page(&lone).items);
                    for item in &list.items {
                        if let Some((_, _, right, _)) = painted_bounds(item) {
                            assert!(
                                right <= GUTTER + COLUMN,
                                "tile {} paints PROSE out to {}, past the {} column — only the \
                                 table may reach past it",
                                page.number,
                                right.raw(),
                                (GUTTER + COLUMN).raw()
                            );
                        }
                    }
                }
            }
        }
        let (_, _, _, bottom) = painted_extent(page).expect("a tile paints something");
        assert!(
            bottom <= page.page_size.height + DESCENT_ROUNDING,
            "tile {} paints down to {} below its own trimmed {} height",
            page.number,
            bottom.raw(),
            page.page_size.height.raw()
        );
        let reported = reflow_scroll::table_overflows(&layout, index);
        assert_eq!(
            reported.len(),
            usize::from(has_table),
            "tile {} holds {} rows of the wide table and reported {reported:?}",
            page.number,
            if has_table { "some" } else { "no" }
        );
    }
    assert_eq!(
        widest, 12_960,
        "the table was narrowed in reflow: its widest row spans {widest} twips, not the \
         declared 12960"
    );
}

#[test]
fn an_incremental_reflow_pass_equals_a_fresh_one() {
    let shaper = ParleyShaper::new();
    let mut doc = prose(12);
    let mut cache = GalleyCache::new();
    let first = paginate_document_after_edit_in(
        &doc,
        &shaper,
        &mut cache,
        &DirtySet::new(),
        ReviewView::Editing,
        None,
        reflow(),
    )
    .layout;

    let edited = type_into(&mut doc, 3, 'z');
    let incremental = paginate_document_after_edit_in(
        &doc,
        &shaper,
        &mut cache,
        &DirtySet::complete([edited]),
        ReviewView::Editing,
        Some(first),
        reflow(),
    )
    .layout;
    let fresh = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());

    assert_eq!(
        incremental.pages.len(),
        fresh.pages.len(),
        "incremental and fresh reflow disagree on the tile count"
    );
    for (index, (a, b)) in incremental.pages.iter().zip(fresh.pages.iter()).enumerate() {
        assert_eq!(
            a, b,
            "incremental and fresh reflow disagree on tile {index}"
        );
    }
}

fn type_into(document: &mut Document, index: usize, ch: char) -> NodeId {
    let mut body = document.body().to_vec();
    let BlockNode::Paragraph(paragraph) = &mut body[index] else {
        panic!("block {index} is not a paragraph");
    };
    let id = paragraph.id;
    let Some(InlineNode::Run(run)) = paragraph.inlines.first_mut() else {
        panic!("paragraph {index} has no leading run");
    };
    run.text.push(ch);
    *document = Document::new(document.id(), body, document.definitions().clone())
        .expect("growing a run keeps the document well formed");
    id
}

fn reflow_work(paragraphs: usize) -> (usize, usize) {
    let shaper = ParleyShaper::new();
    let mut cache = GalleyCache::new();
    let mut doc = prose(paragraphs);
    let mut layout = paginate_document_after_edit_in(
        &doc,
        &shaper,
        &mut cache,
        &DirtySet::new(),
        ReviewView::Editing,
        None,
        reflow(),
    )
    .layout;
    let entering = cache.shaped_last_build();
    for _ in 0..3 {
        let edited = type_into(&mut doc, paragraphs / 2, 'z');
        layout = paginate_document_after_edit_in(
            &doc,
            &shaper,
            &mut cache,
            &DirtySet::complete([edited]),
            ReviewView::Editing,
            Some(layout),
            reflow(),
        )
        .layout;
    }
    (entering, cache.shaped_last_build())
}

#[test]
fn entering_reflow_costs_the_document_and_a_keystroke_in_it_costs_the_edit() {
    let (enter_n, keystroke_n) = reflow_work(120);
    let (enter_2n, keystroke_2n) = reflow_work(240);

    assert!(
        enter_n > 0 && enter_2n > 0,
        "entering reflow shapes the document: {enter_n} / {enter_2n}"
    );
    let ratio = enter_2n as f64 / enter_n as f64;
    assert!(
        (1.6..=2.4).contains(&ratio),
        "entering reflow should cost about twice as much at twice the size, not {ratio:.2}x \
         ({enter_n} -> {enter_2n} paragraphs shaped)"
    );
    assert_eq!(
        keystroke_n, keystroke_2n,
        "a keystroke in reflow re-shaped {keystroke_n} paragraphs at n and {keystroke_2n} at 2n — \
         the cost must not grow with the document"
    );
    assert!(
        keystroke_n <= 4,
        "a keystroke in reflow re-shaped {keystroke_n} paragraphs; it should re-shape the edited \
         one and its immediate neighbours, not more"
    );
}

#[test]
fn no_cell_of_a_table_wider_than_the_reading_column_is_unreachable() {
    let shaper = ParleyShaper::new();
    let doc = table_document();
    let mut layout = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());
    let table = node(200);

    for row in 0..TABLE_ROWS {
        for col in 0..TABLE_COLS {
            let pos = ModelPos::new(table_cell_paragraph(row, col), 0);
            let (page, home) = LayoutSnapshot::new(&layout)
                .caret_rect(pos)
                .unwrap_or_else(|| panic!("cell ({row},{col}) has no caret rect in reflow at all"));
            let tile = page as usize - 1;
            let raster = layout.pages[tile].page_size.width;
            let current = reflow_scroll::table_overflows(&layout, tile)
                .first()
                .map_or(0, |overflow| overflow.offset.raw());
            let unscrolled_x = home.origin.x.raw() + current;
            let wanted = (unscrolled_x - (raster.raw() - GUTTER.raw()) + 1).max(0);
            let applied = if wanted > 0 || current > 0 {
                reflow_scroll::scroll_table(&mut layout, tile, table, Twip(wanted))
                    .map_or(0, |offset| offset.raw())
            } else {
                0
            };
            let snapshot = LayoutSnapshot::new(&layout);
            let (page, rect) = snapshot
                .caret_rect(pos)
                .unwrap_or_else(|| panic!("cell ({row},{col}) lost its caret rect when scrolled"));
            let raster = layout.pages[page as usize - 1].page_size.width;
            assert!(
                rect.origin.x >= Twip::ZERO && rect.origin.x + rect.size.width <= raster,
                "cell ({row},{col})'s caret sits at {}..{} twips, outside the 0..{} raster of \
                 tile {page} even scrolled to {applied} — that part of the table cannot be reached",
                rect.origin.x.raw(),
                (rect.origin.x + rect.size.width).raw(),
                raster.raw(),
            );
            let midpoint = Point::new(
                rect.origin.x,
                rect.origin.y + Twip(rect.size.height.raw() / 2),
            );
            let hit = snapshot.hit_test(page, midpoint).unwrap_or_else(|| {
                panic!("clicking cell ({row},{col})'s own caret in reflow found nothing")
            });
            assert_eq!(
                hit.pos, pos,
                "clicking cell ({row},{col})'s caret landed in {:?} instead",
                hit.pos
            );
        }
    }
}

#[test]
fn an_image_wider_than_the_reading_column_is_scaled_into_it() {
    let shaper = ParleyShaper::new();
    const WIDTH_EMU: i64 = 6_400_800;
    const HEIGHT_EMU: i64 = 3_200_400;
    let doc = image_document(WIDTH_EMU, HEIGHT_EMU);
    let layout = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());

    let mut seen = 0;
    for page in &layout.pages {
        for item in &compose_page(page).items {
            let PaintItem::Image { rect, .. } = item else {
                continue;
            };
            seen += 1;
            let overshoot = (rect.origin.x + rect.size.width).raw() - page.page_size.width.raw();
            assert!(
                overshoot <= 0,
                "the image is painted {} twips wide in a {}-twip tile: {overshoot} twips of it \
                 are outside the raster",
                rect.size.width.raw(),
                page.page_size.width.raw()
            );
            let expected_height = (i64::from(rect.size.width.raw()) * HEIGHT_EMU) / WIDTH_EMU;
            assert!(
                (i64::from(rect.size.height.raw()) - expected_height).abs() <= 1,
                "the image was squashed rather than scaled: {}x{} twips is not the declared \
                 {WIDTH_EMU}:{HEIGHT_EMU} ratio",
                rect.size.width.raw(),
                rect.size.height.raw()
            );
        }
    }
    assert_eq!(seen, 1, "the fixture paints exactly one image");
}

fn image_document(width_emu: i64, height_emu: i64) -> Document {
    let media_id = MediaId::new(node(7_100_001));
    let mut media = DefinitionMap::default();
    media.insert(
        media_id,
        MediaReference {
            relationship_id: "rId9".to_owned(),
            media_type: "image/png".to_owned(),
            part_name: "word/media/wide.png".to_owned(),
        },
    );
    document(
        vec![
            paragraph(100, vec![run(101, LINE)]),
            paragraph(
                200,
                vec![InlineNode::Drawing(Box::new(Drawing {
                    hyperlink: None,
                    opacity: None,
                    id: node(201),
                    media: media_id,
                    extent: Some(Extent {
                        width_emu,
                        height_emu,
                    }),
                    descr: None,
                    crop: None,
                    rotation: None,
                    border: None,
                    flip_h: false,
                    flip_v: false,
                }))],
            ),
            paragraph(300, vec![run(301, LINE)]),
        ],
        Definitions {
            sections: vec![letter_section(7_000_002)],
            media,
            ..Definitions::default()
        },
    )
}

#[test]
fn every_placed_body_fragment_sits_at_the_content_left_edge() {
    let shaper = ParleyShaper::new();
    let mut corpus = inertness_corpus();
    corpus.push(("wide table", table_document()));
    corpus.push(("wide image", image_document(6_400_800, 3_200_400)));
    for (name, doc) in corpus {
        let layout = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());
        for page in &layout.pages {
            for placed in &page.placed {
                assert_eq!(
                    placed.rect.origin.x,
                    page.content_area.origin.x,
                    "{name:?} tile {} places a fragment at x={}, not at the content area's left \
                     edge {}",
                    page.number,
                    placed.rect.origin.x.raw(),
                    page.content_area.origin.x.raw()
                );
            }
        }
    }
}

#[test]
fn scrolling_a_table_moves_its_rows_on_every_tile_and_nothing_else() {
    let shaper = ParleyShaper::new();
    let doc = table_document_rows(14);
    let mut layout = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());
    let table = node(200);
    let tiles: Vec<usize> = (0..layout.pages.len())
        .filter(|&index| !reflow_scroll::table_overflows(&layout, index).is_empty())
        .collect();
    assert!(
        tiles.len() > 1,
        "the precondition: the wide table spans more than one tile, or 'every tile' is \
         untested ({tiles:?})"
    );
    let before = layout.clone();
    let hint = tiles[tiles.len() - 1];

    let applied = reflow_scroll::scroll_table(&mut layout, hint, table, Twip(900));
    assert_eq!(
        applied,
        Some(Twip(900)),
        "an in-range offset is applied as asked"
    );
    for (index, (page, was)) in layout.pages.iter().zip(&before.pages).enumerate() {
        for (placed, old) in page.placed.iter().zip(&was.placed) {
            let is_row = matches!(&placed.fragment, BlockFragment::TableRow { table: id, .. } if *id == table);
            let expected = if is_row {
                page.content_area.origin.x - Twip(900)
            } else {
                old.rect.origin.x
            };
            assert_eq!(
                placed.rect.origin.x,
                expected,
                "tile {} holds {} at offset {}, not {}",
                index + 1,
                if is_row {
                    "rows of the scrolled table"
                } else {
                    "prose that moved"
                },
                (page.content_area.origin.x - placed.rect.origin.x).raw(),
                if is_row { 900 } else { 0 }
            );
            assert_eq!(
                placed.rect.origin.y, old.rect.origin.y,
                "a scroll moved something vertically"
            );
        }
        if tiles.contains(&index) {
            let reported = reflow_scroll::table_overflows(&layout, index);
            assert_eq!(
                reported[0].offset,
                Twip(900),
                "tile {} reads back the offset",
                index + 1
            );
        }
    }

    let once = layout.clone();
    reflow_scroll::scroll_table(&mut layout, tiles[0], table, Twip(900));
    assert_eq!(
        layout, once,
        "scrolling to the offset already applied changed the layout"
    );

    let max = reflow_scroll::table_overflows(&layout, tiles[0])[0].max_offset();
    let far = reflow_scroll::scroll_table(&mut layout, tiles[0], table, Twip(99_999));
    assert_eq!(
        far,
        Some(max),
        "an offset past the end was applied as {:?}, not clamped to {}",
        far,
        max.raw()
    );
    let back = reflow_scroll::scroll_table(&mut layout, tiles[0], table, Twip(-50));
    assert_eq!(back, Some(Twip::ZERO), "a negative offset clamps to zero");
    assert_eq!(
        layout, before,
        "scrolled back to zero, the layout is the one that was built"
    );

    assert_eq!(
        reflow_scroll::scroll_table(&mut layout, tiles[0], node(999_999), Twip(10)),
        None
    );
}

#[test]
fn remembered_offsets_are_written_back_and_reset_restores_the_built_layout() {
    let shaper = ParleyShaper::new();
    let doc = table_document();
    let built = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());
    let table = node(200);
    let mut offsets = std::collections::BTreeMap::new();
    offsets.insert(table, Twip(1_200));

    let mut fresh = built.clone();
    reflow_scroll::apply_table_scroll(&mut fresh, &offsets, false);
    let mut scrolled = built.clone();
    let first = (0..scrolled.pages.len())
        .find(|&index| !reflow_scroll::table_overflows(&scrolled, index).is_empty())
        .expect("the wide table is on some tile");
    reflow_scroll::scroll_table(&mut scrolled, first, table, Twip(1_200));
    assert_eq!(
        fresh, scrolled,
        "writing a remembered offset back is the same as scrolling to it"
    );

    let again = fresh.clone();
    reflow_scroll::apply_table_scroll(&mut fresh, &offsets, false);
    assert_eq!(fresh, again, "writing the same offsets twice doubled them");

    offsets.insert(table, Twip(1_000_000));
    reflow_scroll::apply_table_scroll(&mut fresh, &offsets, false);
    let max = reflow_scroll::table_overflows(&fresh, first)[0].max_offset();
    assert_eq!(reflow_scroll::table_overflows(&fresh, first)[0].offset, max);

    reflow_scroll::apply_table_scroll(&mut fresh, &offsets, true);
    assert_eq!(
        fresh, built,
        "reset left the table scrolled: the layout handed back to the paginator is not the one \
         it built"
    );
}

#[test]
fn the_table_strip_is_the_table_at_offset_zero_and_nothing_else() {
    let shaper = ParleyShaper::new();
    let doc = table_document();
    let built = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());
    let table = node(200);
    let index = (0..built.pages.len())
        .find(|&index| !reflow_scroll::table_overflows(&built, index).is_empty())
        .expect("the wide table is on some tile");
    let overflow = reflow_scroll::table_overflows(&built, index)[0];

    let mut tile_only_table = built.pages[index].clone();
    tile_only_table.clear_post_pagination();
    tile_only_table
        .placed
        .retain(|placed| matches!(placed.fragment, BlockFragment::TableRow { .. }));
    for placed in &mut tile_only_table.placed {
        placed.rect.origin.y = placed.rect.origin.y - overflow.top;
    }
    let expected = compose_page(&tile_only_table).items;

    let mut scrolled = built.clone();
    reflow_scroll::scroll_table(&mut scrolled, index, table, Twip(900));
    let strip = reflow_scroll::table_strip_page(&scrolled, index, table).expect("a strip");
    assert_eq!(strip.page_size.width, overflow.scroll_width);
    assert_eq!(strip.page_size.height, overflow.height);
    assert!(
        strip
            .placed
            .iter()
            .all(|placed| matches!(placed.fragment, BlockFragment::TableRow { .. })),
        "the strip carries something that is not the table"
    );
    let got = compose_page(&strip).items;
    assert_eq!(
        got.len(),
        expected.len(),
        "the strip paints a different number of items"
    );
    for (i, (a, b)) in got.iter().zip(&expected).enumerate() {
        let (ax, _, _, _) = painted_bounds(a).unwrap_or_default();
        let (bx, _, _, _) = painted_bounds(b).unwrap_or_default();
        assert_eq!(
            ax,
            bx,
            "the strip draws the table at its scrolled position: item {i} at x={}, the tile at \
             offset zero has it at {}",
            ax.raw(),
            bx.raw()
        );
    }
    assert_eq!(
        format!("{got:?}"),
        format!("{expected:?}"),
        "the strip is not the tile's table moved to the top"
    );
}

/// A table's header row is painted once however many tiles the table crosses: the tiles join into
/// one column, where a repeat would read as a second row with the same words. On paper it repeats.
#[test]
fn a_table_across_tiles_shows_its_header_row_once() {
    let shaper = ParleyShaper::new();
    let doc = table_document_with(14, true);
    let layout = paginate_document_in(&doc, &shaper, ReviewView::Editing, reflow());
    let rows: Vec<Vec<NodeId>> = layout
        .pages
        .iter()
        .map(|page| {
            let row = |placed: &misty_office::docs::layout::page::PlacedFragment| match &placed
                .fragment
            {
                BlockFragment::TableRow { id, .. } => Some(*id),
                BlockFragment::Paragraph { .. } => None,
            };
            page.placed.iter().filter_map(row).collect()
        })
        .collect();
    assert!(
        rows.iter().filter(|rows| !rows.is_empty()).count() > 1,
        "the table crosses a tile boundary"
    );
    let headers = rows.concat().iter().filter(|id| **id == node(300)).count();
    assert_eq!(headers, 1);
}
