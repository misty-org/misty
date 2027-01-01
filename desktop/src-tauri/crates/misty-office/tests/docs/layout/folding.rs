use misty_office::docs::layout::block::BlockFragment;
use misty_office::docs::layout::document_layout::{
    LayoutView, paginate_document_after_edit_folded, paginate_document_folded, paginate_document_in,
};
use misty_office::docs::layout::flow::ReviewView;
use misty_office::docs::layout::fold::FoldSet;
use misty_office::docs::layout::incremental::{DirtySet, GalleyCache};
use misty_office::docs::layout::page::PaginatedLayout;
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::model::NodeId;
use misty_office::docs::model::v1::AbstractNumbering;
use misty_office::docs::model::v1::AbstractNumberingId;
use misty_office::docs::model::v1::Indentation;
use misty_office::docs::model::v1::LevelSuffix;
use misty_office::docs::model::v1::NumberFormat;
use misty_office::docs::model::v1::NumberingInstance;
use misty_office::docs::model::v1::NumberingInstanceId;
use misty_office::docs::model::v1::NumberingLevel;
use misty_office::docs::model::v1::NumberingRef;
use misty_office::docs::model::v1::TabAlignment;
use misty_office::docs::model::v1::TabStop;
use misty_office::docs::model::v1::{
    AnchorHorizontal, AnchorVertical, AnchoredDrawing, BlockNode, DefinitionMap, Definitions,
    Document, DrawingAnchor, Extent, GridColumn, HeaderFooter, HeaderFooterId, HeaderFooterKind,
    HeaderFooterRef, HorizontalAnchor, HorizontalPosition, InlineNode, MediaId, MediaReference,
    PageMargins, PageSize, Paragraph, ParagraphProperties, Run, RunProperties, SectionBoundary,
    SectionColumns, SectionId, SectionType, Table, TableCell, TableCellProperties, TableProperties,
    TableRow, TableRowProperties, VerticalAnchor, VerticalPosition, WrapMode,
};

const LINE: &str = "The quick brown fox jumps over the lazy dog and keeps on running. ";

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

fn paragraph_with(id: u64, properties: ParagraphProperties, text: &str) -> BlockNode {
    BlockNode::Paragraph(Paragraph {
        id: node(id),
        properties: properties.into(),
        inlines: vec![run(id + 1_000_000, text)],
    })
}

fn body(id: u64) -> BlockNode {
    paragraph_with(id, ParagraphProperties::default(), &LINE.repeat(3))
}

fn heading(id: u64, level: u8, text: &str) -> BlockNode {
    paragraph_with(
        id,
        ParagraphProperties {
            outline_level: Some(level - 1),
            ..ParagraphProperties::default()
        },
        text,
    )
}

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

fn document(body: Vec<BlockNode>, definitions: Definitions) -> Document {
    Document::new(node(9_000_000), body, definitions).expect("a well-formed test document")
}

fn two_section_report(fill: usize) -> Document {
    let mut blocks = vec![heading(10, 1, "Alpha")];
    blocks.extend((0..fill).map(|i| body(100 + i as u64)));
    blocks.push(heading(20, 1, "Omega"));
    blocks.push(body(900));
    document(
        blocks,
        Definitions {
            sections: vec![letter_section(7_000_001)],
            ..Definitions::default()
        },
    )
}

fn pages(layout: &PaginatedLayout) -> usize {
    layout.pages.len()
}

fn placed_paragraphs(layout: &PaginatedLayout) -> Vec<NodeId> {
    let mut out = Vec::new();
    for page in &layout.pages {
        for placed in &page.placed {
            collect_paragraph_ids(&placed.fragment, &mut out);
        }
    }
    out.dedup();
    out
}

fn collect_paragraph_ids(fragment: &BlockFragment, out: &mut Vec<NodeId>) {
    match fragment {
        BlockFragment::Paragraph { id, .. } => out.push(*id),
        BlockFragment::TableRow { cells, .. } => {
            for cell in cells {
                for nested in &cell.blocks {
                    collect_paragraph_ids(nested, out);
                }
            }
        }
    }
}

fn fold(ids: &[u64]) -> FoldSet {
    ids.iter().map(|id| node(*id)).collect()
}

fn laid_out(document: &Document, folds: &FoldSet) -> PaginatedLayout {
    let shaper = ParleyShaper::new();
    paginate_document_folded(
        document,
        &shaper,
        ReviewView::Editing,
        LayoutView::Paged,
        folds,
    )
}

#[test]
fn an_empty_fold_set_is_byte_for_byte_the_old_layout() {
    let document = two_section_report(30);
    let shaper = ParleyShaper::new();
    let after = laid_out(&document, &FoldSet::EMPTY);
    assert_eq!(
        placed_paragraphs(&after),
        every_body_paragraph(&document),
        "with nothing folded, every body paragraph is laid out, in document order",
    );
    let before = paginate_document_in(&document, &shaper, ReviewView::Editing, LayoutView::Paged);
    assert_eq!(
        format!("{before:?}"),
        format!("{after:?}"),
        "the whole layout, not just its page count",
    );
}

fn every_body_paragraph(document: &Document) -> Vec<NodeId> {
    fn walk(block: &BlockNode, out: &mut Vec<NodeId>) {
        match block {
            BlockNode::Paragraph(paragraph) => out.push(paragraph.id),
            BlockNode::Table(table) => {
                for row in &table.rows {
                    for cell in &row.cells {
                        for nested in &cell.blocks {
                            walk(nested, out);
                        }
                    }
                }
            }
            BlockNode::Sdt(sdt) => {
                for nested in &sdt.blocks {
                    walk(nested, out);
                }
            }
            BlockNode::AltChunk(_) => {}
        }
    }
    let mut out = Vec::new();
    for block in document.body() {
        walk(block, &mut out);
    }
    out
}

#[test]
fn folding_a_heading_drops_pages() {
    let document = two_section_report(40);
    let unfolded = laid_out(&document, &FoldSet::EMPTY);
    let folded = laid_out(&document, &fold(&[10]));
    assert!(
        pages(&unfolded) >= 3,
        "the fixture must be long enough for pages to be lost: {} page(s)",
        pages(&unfolded),
    );
    assert!(
        pages(&folded) < pages(&unfolded),
        "folding `Alpha` must DROP pages: {} folded vs {} unfolded",
        pages(&folded),
        pages(&unfolded),
    );
    assert_eq!(
        pages(&folded),
        1,
        "with the whole body of `Alpha` hidden, two headings and one paragraph fit on one page",
    );
    assert_eq!(
        placed_paragraphs(&folded),
        vec![node(10), node(20), node(900)],
        "the collapsed heading, the next heading and its paragraph — nothing else",
    );
}

#[test]
fn the_collapsed_heading_stays_visible() {
    let document = two_section_report(12);
    let folded = laid_out(&document, &fold(&[10]));
    assert!(
        placed_paragraphs(&folded).contains(&node(10)),
        "the folded heading is the affordance; it cannot be what disappears",
    );
}

#[test]
fn a_fold_ends_at_the_next_sibling_or_higher_heading() {
    let document = document(
        vec![
            heading(10, 1, "Alpha"),
            heading(11, 2, "Alpha.one"),
            body(12),
            heading(13, 3, "Alpha.one.a"),
            body(14),
            heading(20, 1, "Omega"),
            body(21),
        ],
        Definitions {
            sections: vec![letter_section(7_000_001)],
            ..Definitions::default()
        },
    );
    assert_eq!(
        placed_paragraphs(&laid_out(&document, &fold(&[10]))),
        vec![node(10), node(20), node(21)],
        "folding the H1 hides every deeper heading and body under it, and stops at the next H1",
    );
    assert_eq!(
        placed_paragraphs(&laid_out(&document, &fold(&[11]))),
        vec![node(10), node(11), node(20), node(21)],
        "folding the H2 hides only its own subtree",
    );
    assert_eq!(
        placed_paragraphs(&laid_out(&document, &fold(&[13]))),
        vec![node(10), node(11), node(12), node(13), node(20), node(21)],
        "folding the H3 hides only the paragraph under it",
    );
}

#[test]
fn a_hidden_blocks_page_break_hides_with_it() {
    let document = document(
        vec![
            heading(10, 1, "Alpha"),
            paragraph_with(
                11,
                ParagraphProperties {
                    page_break_before: Some(true),
                    ..ParagraphProperties::default()
                },
                "after a forced break",
            ),
            heading(20, 1, "Omega"),
        ],
        Definitions {
            sections: vec![letter_section(7_000_001)],
            ..Definitions::default()
        },
    );
    assert_eq!(
        pages(&laid_out(&document, &FoldSet::EMPTY)),
        2,
        "unfolded, the forced break makes a second page",
    );
    assert_eq!(
        pages(&laid_out(&document, &fold(&[10]))),
        1,
        "folded, the break belongs to a block that laid nothing out, so it lays nothing out",
    );
}

#[test]
fn a_hidden_block_still_closes_its_section() {
    let mut first = letter_section(7_000_001);
    first.section_type = Some(SectionType::NextPage);
    first.headers = vec![HeaderFooterRef {
        kind: HeaderFooterKind::Default,
        reference: HeaderFooterId::new(node(500)),
    }];
    let mut second = letter_section(7_000_002);
    second.page_size = PageSize {
        width_twips: 15_840,
        height_twips: 12_240,
    };
    second.headers = vec![HeaderFooterRef {
        kind: HeaderFooterKind::Default,
        reference: HeaderFooterId::new(node(501)),
    }];

    let mut headers = DefinitionMap::default();
    headers.insert(
        HeaderFooterId::new(node(500)),
        HeaderFooter {
            blocks: vec![paragraph_with(
                600,
                ParagraphProperties::default(),
                "FIRST HEADER",
            )],
        },
    );
    headers.insert(
        HeaderFooterId::new(node(501)),
        HeaderFooter {
            blocks: vec![paragraph_with(
                601,
                ParagraphProperties::default(),
                "SECOND HEADER",
            )],
        },
    );

    let closer = BlockNode::Paragraph(Paragraph {
        id: node(11),
        properties: ParagraphProperties {
            section_break: Some(SectionId::new(node(7_000_001))),
            ..ParagraphProperties::default()
        }
        .into(),
        inlines: vec![run(1_011, "the last paragraph of section one")],
    });
    let document = document(
        vec![
            heading(10, 1, "Alpha"),
            closer,
            heading(20, 1, "Omega"),
            body(21),
        ],
        Definitions {
            sections: vec![first, second],
            headers,
            ..Definitions::default()
        },
    );

    let unfolded = laid_out(&document, &FoldSet::EMPTY);
    let folded = laid_out(&document, &fold(&[10]));
    assert!(
        pages(&unfolded) >= 2 && pages(&folded) >= 2,
        "both layouts must still have the two sections' pages: {} / {}",
        pages(&unfolded),
        pages(&folded),
    );
    assert_eq!(
        folded.pages[0].page_size, unfolded.pages[0].page_size,
        "page 1's geometry must not move because a block AFTER it was folded",
    );
    assert_eq!(
        folded.pages[0].content_area, unfolded.pages[0].content_area,
        "nor its content area",
    );
    assert_eq!(
        header_paragraphs(&folded, 0),
        header_paragraphs(&unfolded, 0),
        "page 1's running content must not change either",
    );
    assert_eq!(
        header_paragraphs(&folded, 0),
        vec![node(600)],
        "and it must still be the FIRST section's header (node 600), not the \
         second's (601)",
    );
}

fn header_paragraphs(layout: &PaginatedLayout, index: usize) -> Vec<NodeId> {
    let mut out = Vec::new();
    for placed in &layout.pages[index].header {
        collect_paragraph_ids(&placed.fragment, &mut out);
    }
    out
}

#[test]
fn a_fold_inside_a_numbered_list_keeps_the_visible_numbers() {
    let abstract_id = AbstractNumberingId::new(node(300));
    let instance_id = NumberingInstanceId::new(node(301));
    let mut definitions = Definitions {
        sections: vec![letter_section(7_000_001)],
        ..Definitions::default()
    };
    definitions.abstract_numbering.insert(
        abstract_id,
        AbstractNumbering {
            levels: vec![NumberingLevel {
                level: 0,
                start: 1,
                num_fmt: Some(NumberFormat::Decimal),
                lvl_text: Some("%1.".to_owned()),
                lvl_jc: None,
                suff: Some(LevelSuffix::Tab),
                is_lgl: false,
                paragraph_properties: Some(ParagraphProperties {
                    indentation: Some(Indentation {
                        start_twips: Some(720),
                        hanging_twips: Some(360),
                        ..Indentation::default()
                    }),
                    tabs: vec![TabStop {
                        position_twips: 720,
                        alignment: TabAlignment::Start,
                        leader: None,
                    }],
                    ..ParagraphProperties::default()
                }),
                run_properties: None,
                style_ref: None,
                lvl_restart: None,
                pstyle: None,
                template_code: None,
                tentative: false,
                picture_bullet: None,
            }],
            multi_level_type: None,
            num_style_link: None,
            style_link: None,
        },
    );
    definitions.numbering.insert(
        instance_id,
        NumberingInstance {
            abstract_ref: abstract_id,
            overrides: Vec::new(),
        },
    );
    let item = |id: u64| {
        paragraph_with(
            id,
            ParagraphProperties {
                numbering: Some(NumberingRef {
                    instance: instance_id,
                    level: 0,
                }),
                ..ParagraphProperties::default()
            },
            "an item",
        )
    };
    let mut blocks = vec![item(31), heading(33, 2, "Middle")];
    blocks.extend((2..=10).map(|n| item(40 + n)));
    blocks.push(heading(35, 1, "End"));
    blocks.push(item(60));
    let document = document(blocks, definitions);

    let unfolded = laid_out(&document, &FoldSet::EMPTY);
    let folded = laid_out(&document, &fold(&[33]));
    assert!(
        !placed_paragraphs(&folded).contains(&node(44)),
        "a hidden item must not be laid out",
    );
    let unfolded_marker = marker_glyphs(&unfolded, node(60));
    let folded_marker = marker_glyphs(&folded, node(60));
    assert_eq!(
        unfolded_marker, 3,
        "the fixture must really reach a two-digit marker (`11.` is 3 glyphs); \
         saw {unfolded_marker}",
    );
    assert_eq!(
        folded_marker, unfolded_marker,
        "the last visible item keeps the number the HIDDEN items advanced the \
         counter to: {folded_marker} glyph(s) folded against {unfolded_marker} \
         unfolded",
    );
}

fn marker_glyphs(layout: &PaginatedLayout, target: NodeId) -> usize {
    for page in &layout.pages {
        for placed in &page.placed {
            if let BlockFragment::Paragraph { id, lines, .. } = &placed.fragment
                && *id == target
                && let Some(line) = lines.lines.first()
                && let Some(marker) = line.runs.first()
            {
                return marker.glyphs.len();
            }
        }
    }
    0
}

#[test]
fn a_heading_inside_a_table_cell_folds_within_the_cell() {
    let table = BlockNode::Table(Box::new(Table {
        id: node(40),
        properties: TableProperties::default(),
        grid: vec![GridColumn {
            width_twips: Some(6_000),
        }],
        rows: vec![TableRow {
            id: node(42),
            properties: TableRowProperties::default(),
            cells: vec![TableCell {
                id: node(43),
                properties: TableCellProperties::default(),
                blocks: vec![
                    heading(44, 2, "Cell heading"),
                    paragraph_with(45, ParagraphProperties::default(), "under the cell heading"),
                ],
            }],
        }],
        grid_change: None,
    }));
    let document = document(
        vec![
            heading(10, 1, "Alpha"),
            table,
            paragraph_with(46, ParagraphProperties::default(), "after the table"),
        ],
        Definitions {
            sections: vec![letter_section(7_000_001)],
            ..Definitions::default()
        },
    );
    let unfolded = placed_paragraphs(&laid_out(&document, &FoldSet::EMPTY));
    assert!(
        unfolded.contains(&node(45)),
        "the fixture must lay the cell's second paragraph out when nothing is folded",
    );
    let folded = placed_paragraphs(&laid_out(&document, &fold(&[44])));
    assert!(
        folded.contains(&node(44)),
        "the cell's folded heading stays visible",
    );
    assert!(
        !folded.contains(&node(45)),
        "and the paragraph under it, in the same cell, hides",
    );
    assert!(
        folded.contains(&node(46)),
        "while the body paragraph after the table is untouched — the cell's fold \
         does not escape the cell",
    );
}

#[test]
fn a_float_in_a_folded_paragraph_does_not_paint_on_page_one() {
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
    let anchored = BlockNode::Paragraph(Paragraph {
        id: node(50),
        properties: ParagraphProperties::default().into(),
        inlines: vec![
            run(1_050, "a paragraph with a floating picture"),
            InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
                hyperlink: None,
                opacity: None,
                id: node(51),
                media: media_id,
                extent: Extent {
                    width_emu: 914_400,
                    height_emu: 914_400,
                },
                anchor: DrawingAnchor {
                    horizontal: AnchorHorizontal {
                        relative_from: HorizontalAnchor::Page,
                        position: HorizontalPosition::Offset(914_400),
                    },
                    vertical: AnchorVertical {
                        relative_from: VerticalAnchor::Page,
                        position: VerticalPosition::Offset(914_400),
                    },
                    wrap: WrapMode::Square,
                    wrap_text: None,
                    wrap_distances: Default::default(),
                    wrap_polygon: None,
                    behind_doc: false,
                    allow_overlap: true,
                },
                descr: Some("A floating logo".to_owned()),
                relative_height: None,
                crop: None,
                border: None,
                flip_h: false,
                flip_v: false,
                rotation: None,
            })),
        ],
    });
    let document = document(
        vec![
            heading(10, 1, "Alpha"),
            anchored,
            heading(20, 1, "Omega"),
            body(21),
        ],
        Definitions {
            sections: vec![letter_section(7_000_001)],
            media,
            ..Definitions::default()
        },
    );
    let unfolded = laid_out(&document, &FoldSet::EMPTY);
    assert_eq!(
        anchored_count(&unfolded),
        1,
        "the fixture must really place a float when nothing is folded",
    );
    let folded = laid_out(&document, &fold(&[10]));
    assert_eq!(
        anchored_count(&folded),
        0,
        "a float whose paragraph was not laid out must not be placed anywhere, \
         least of all on page 1",
    );
}

fn anchored_count(layout: &PaginatedLayout) -> usize {
    layout.pages.iter().map(|page| page.anchored.len()).sum()
}

#[test]
fn doubling_the_hidden_content_does_not_grow_the_layout() {
    let n = laid_out(&two_section_report(40), &fold(&[10]));
    let two_n = laid_out(&two_section_report(80), &fold(&[10]));
    assert_eq!(
        pages(&n),
        pages(&two_n),
        "twice as much folded content is still no pages",
    );
    assert_eq!(
        placed_paragraphs(&n).len(),
        placed_paragraphs(&two_n).len(),
        "and no extra laid-out blocks",
    );
    let unfolded_n = pages(&laid_out(&two_section_report(40), &FoldSet::EMPTY));
    let unfolded_2n = pages(&laid_out(&two_section_report(80), &FoldSet::EMPTY));
    assert!(
        unfolded_2n >= unfolded_n * 2 - 1,
        "the fixture must be sensitive to size at all: {unfolded_n} -> {unfolded_2n}",
    );
}

#[test]
fn the_galley_cache_treats_a_fold_set_as_a_generation() {
    let shaper = ParleyShaper::new();
    let document = two_section_report(30);
    let folds = fold(&[10]);
    let mut cache = GalleyCache::new();

    let first = paginate_document_after_edit_folded(
        &document,
        &shaper,
        &mut cache,
        &DirtySet::complete(Vec::new()),
        ReviewView::Editing,
        None,
        LayoutView::Paged,
        &folds,
    );
    let folded_pages = first.layout.pages.len();
    assert_eq!(
        folded_pages, 1,
        "the incremental path must fold exactly as the fresh one does",
    );

    let _ = paginate_document_after_edit_folded(
        &document,
        &shaper,
        &mut cache,
        &DirtySet::complete(Vec::new()),
        ReviewView::Editing,
        Some(first.layout),
        LayoutView::Paged,
        &folds,
    );
    let reused = cache.rebuilt_last_build();

    let unfolded = paginate_document_after_edit_folded(
        &document,
        &shaper,
        &mut cache,
        &DirtySet::complete(Vec::new()),
        ReviewView::Editing,
        None,
        LayoutView::Paged,
        &FoldSet::EMPTY,
    );
    assert!(
        unfolded.layout.pages.len() > folded_pages,
        "unfolding must bring the pages back: {} vs {}",
        unfolded.layout.pages.len(),
        folded_pages,
    );
    assert!(
        cache.rebuilt_last_build() > reused,
        "a fold change must re-derive the body ({} rebuilt) where a no-op edit at \
         a fixed fold set did not ({reused} rebuilt)",
        cache.rebuilt_last_build(),
    );
}
