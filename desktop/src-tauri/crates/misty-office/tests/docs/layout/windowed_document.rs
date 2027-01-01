use misty_office::docs::layout::document_layout::document_page_config;
use misty_office::docs::layout::document_layout::paginate_document;
use misty_office::docs::layout::incremental::PageRange;
use misty_office::docs::layout::measure::PageOutline;
use misty_office::docs::layout::shape::ParleyShaper;
use misty_office::docs::layout::units::Twip;
use misty_office::docs::layout::windowed::DEFAULT_LEAD_PAGES;
use misty_office::docs::layout::windowed::DEFAULT_PAINT_BUDGET_BYTES;
use misty_office::docs::layout::windowed::DocumentMeasures;
use misty_office::docs::layout::windowed::FlowResume;
use misty_office::docs::layout::windowed::NotWindowable;
use misty_office::docs::layout::windowed::WindowPolicy;
use misty_office::docs::layout::windowed::extend_measures;
use misty_office::docs::layout::windowed::measure_document;
use misty_office::docs::layout::windowed::measure_document_prefix;
use misty_office::docs::layout::windowed::page_paint_bytes;
use misty_office::docs::layout::windowed::window_of;
use misty_office::docs::model::NodeId;
use misty_office::docs::model::v1::{
    AbstractNumbering, AbstractNumberingId, AnchorHorizontal, AnchorVertical, AnchoredDrawing,
    BlockNode, Definitions, Document, DrawingAnchor, Extent, Field, FieldKind, HeaderFooter,
    HeaderFooterId, HeaderFooterKind, HeaderFooterRef, HorizontalAnchor, HorizontalPosition,
    InlineNode, LevelSuffix, LineNumberRestart, LineNumbering, MediaId, MediaReference,
    NumberFormat, NumberingInstance, NumberingInstanceId, NumberingLevel, NumberingRef,
    PageMargins, PageNumbering, PageSize, Paragraph, ParagraphProperties, Run, RunProperties,
    SectionBoundary, SectionColumns, SectionId, Spacing, VerticalAnchor, VerticalPosition,
    WrapDistances, WrapMode,
};

fn node(id: u64) -> NodeId {
    NodeId::from_parts(id, 1).unwrap()
}

const RUN_BAND: u64 = 5_000_000;

fn run(id: u64, text: &str) -> InlineNode {
    InlineNode::Run(Run {
        id: node(id),
        properties: RunProperties::default().into(),
        text: text.to_owned(),
    })
}

fn paragraph(id: u64, properties: ParagraphProperties, text: &str) -> BlockNode {
    BlockNode::Paragraph(Paragraph {
        id: node(id),
        properties: properties.into(),
        inlines: vec![run(id + RUN_BAND, text)],
    })
}

fn section(id: u64) -> SectionBoundary {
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

fn prose(count: u64, base: u64) -> Vec<BlockNode> {
    (0..count)
        .map(|i| {
            paragraph(
                base + i * 2,
                ParagraphProperties {
                    spacing: Some(Spacing {
                        before_twips: Some(120),
                        after_twips: Some(180),
                        ..Spacing::default()
                    }),
                    ..ParagraphProperties::default()
                },
                "The quick brown fox jumps over the lazy dog while the editor \
                 reflows this paragraph and every other one on the page.",
            )
        })
        .collect()
}

fn document_with(body: Vec<BlockNode>, definitions: Definitions) -> Document {
    Document::new(node(1), body, definitions).expect("the fixture body is valid")
}

fn plain(count: u64) -> Document {
    document_with(
        prose(count, 10_000),
        Definitions {
            sections: vec![section(9)],
            ..Definitions::default()
        },
    )
}

fn with_running_content(count: u64) -> Document {
    let header_id = HeaderFooterId::new(node(400));
    let footer_id = HeaderFooterId::new(node(410));
    let mut definitions = Definitions::default();
    definitions.headers.insert(
        header_id,
        HeaderFooter {
            blocks: vec![paragraph(
                420,
                ParagraphProperties::default(),
                "Chapter one",
            )],
        },
    );
    definitions.footers.insert(
        footer_id,
        HeaderFooter {
            blocks: vec![BlockNode::Paragraph(Paragraph {
                id: node(430),
                properties: ParagraphProperties::default().into(),
                inlines: vec![
                    InlineNode::Field(Box::new(Field {
                        id: node(431),
                        kind: FieldKind::Page,
                        instruction: "PAGE".to_owned(),
                        inlines: vec![run(432, "1")],
                        form: None,
                        update: Default::default(),
                    })),
                    run(433, " of "),
                    InlineNode::Field(Box::new(Field {
                        id: node(434),
                        kind: FieldKind::NumPages,
                        instruction: "NUMPAGES".to_owned(),
                        inlines: vec![run(435, "1")],
                        form: None,
                        update: Default::default(),
                    })),
                ],
            })],
        },
    );
    let mut boundary = section(9);
    boundary.headers = vec![HeaderFooterRef {
        kind: HeaderFooterKind::Default,
        reference: header_id,
    }];
    boundary.footers = vec![HeaderFooterRef {
        kind: HeaderFooterKind::Default,
        reference: footer_id,
    }];
    definitions.sections = vec![boundary];
    document_with(prose(count, 20_000), definitions)
}

fn contextual(count: u64) -> Document {
    document_with(
        (0..count)
            .map(|i| {
                paragraph(
                    40_000 + i * 2,
                    ParagraphProperties {
                        spacing: Some(Spacing {
                            before_twips: Some(240),
                            after_twips: Some(240),
                            ..Spacing::default()
                        }),
                        contextual_spacing: Some(true),
                        ..ParagraphProperties::default()
                    },
                    "The quick brown fox jumps over the lazy dog while the editor \
                     reflows this paragraph and every other one on the page.",
                )
            })
            .collect(),
        Definitions {
            sections: vec![section(9)],
            ..Definitions::default()
        },
    )
}

fn with_restarted_page_numbers(count: u64) -> Document {
    let mut boundary = section(9);
    boundary.page_numbering = PageNumbering {
        start: Some(7),
        format: Some(NumberFormat::UpperRoman),
    };
    let header_id = HeaderFooterId::new(node(500));
    let mut definitions = Definitions::default();
    definitions.headers.insert(
        header_id,
        HeaderFooter {
            blocks: vec![BlockNode::Paragraph(Paragraph {
                id: node(510),
                properties: ParagraphProperties::default().into(),
                inlines: vec![InlineNode::Field(Box::new(Field {
                    id: node(511),
                    kind: FieldKind::Page,
                    instruction: "PAGE".to_owned(),
                    inlines: vec![run(512, "1")],
                    form: None,
                    update: Default::default(),
                }))],
            })],
        },
    );
    boundary.headers = vec![HeaderFooterRef {
        kind: HeaderFooterKind::Default,
        reference: header_id,
    }];
    definitions.sections = vec![boundary];
    document_with(prose(count, 30_000), definitions)
}

fn windowable_corpus() -> Vec<(&'static str, Document)> {
    vec![
        ("plain prose, one page", plain(6)),
        ("plain prose, many pages", plain(200)),
        ("page and numpages in a footer", with_running_content(200)),
        (
            "page numbers restarted at VII",
            with_restarted_page_numbers(200),
        ),
        ("contextual spacing throughout", contextual(200)),
    ]
}

fn measures_of(document: &Document, shaper: &ParleyShaper) -> DocumentMeasures {
    measure_document(document, shaper).expect("the corpus document is windowable")
}

#[test]
fn measure_document_reports_exactly_the_pages_a_full_paginate_does() {
    let shaper = ParleyShaper::new();
    let mut multi_page = 0;
    for (name, doc) in windowable_corpus() {
        let full = paginate_document(&doc, &shaper);
        let measures = measures_of(&doc, &shaper);
        let expected: Vec<PageOutline> = full.pages.iter().map(PageOutline::of).collect();
        assert_eq!(
            measures.page_count(),
            full.pages.len(),
            "{name}: the measure tier must agree on the page count"
        );
        assert_eq!(
            measures.pages, expected,
            "{name}: every page boundary must match a full paginate, field for field"
        );
        if full.pages.len() > 1 {
            multi_page += 1;
        }
    }
    assert!(
        multi_page >= 3,
        "the corpus must paginate onto many pages, or agreeing proves nothing ({multi_page})"
    );
}

#[test]
fn every_window_equals_the_same_pages_of_a_full_paginate() {
    let shaper = ParleyShaper::new();
    let policy = WindowPolicy::default();
    let mut windows_past_a_checkpoint = 0;
    for (name, doc) in windowable_corpus() {
        let full = paginate_document(&doc, &shaper);
        let measures = measures_of(&doc, &shaper);
        let total = full.pages.len();
        let starts: Vec<usize> = (0..total)
            .step_by(4)
            .chain([total.saturating_sub(1)])
            .collect();
        for start in starts {
            let visible = PageRange::new(start, (start + 3).min(total));
            let window = window_of(&doc, &shaper, &measures, visible, policy);
            assert!(
                !window.viewport.pages.is_empty(),
                "{name}: window at page {start} built nothing"
            );
            assert_eq!(
                window.viewport.total_pages, total,
                "{name}: a window must report the document's real page count"
            );
            for (offset, visible_page) in window.viewport.pages.iter().enumerate() {
                let index = window.range.start + offset;
                assert_eq!(
                    &visible_page.page, &full.pages[index],
                    "{name}: windowed page {index} differs from the full layout"
                );
            }
            if window.resumed_at_page > 0 {
                windows_past_a_checkpoint += 1;
            }
        }
    }
    assert_eq!(
        windows_past_a_checkpoint, 0,
        "these fixtures are shorter than a checkpoint interval; a window that \
         resumed from a recorded checkpoint means the fixtures changed and this \
         test is no longer covering what its name says"
    );
}

#[test]
fn a_window_deep_in_a_long_document_equals_the_full_layout() {
    let shaper = ParleyShaper::new();
    let doc = plain(3_000);
    let full = paginate_document(&doc, &shaper);
    let measures = measures_of(&doc, &shaper);
    assert!(
        full.pages.len() > 64,
        "the fixture must be longer than one checkpoint interval ({} pages)",
        full.pages.len()
    );
    assert!(
        !measures.checkpoints.is_empty(),
        "a document this long must have recorded checkpoints"
    );
    let last = full.pages.len() - 1;
    let mut resumed_from_a_checkpoint = 0;
    for start in [full.pages.len() / 2, last.saturating_sub(1), last] {
        let visible = PageRange::new(start, (start + 1).min(full.pages.len()));
        let window = window_of(&doc, &shaper, &measures, visible, WindowPolicy::default());
        assert!(
            !window.viewport.pages.is_empty(),
            "window at page {start} built nothing"
        );
        for (offset, visible_page) in window.viewport.pages.iter().enumerate() {
            let index = window.range.start + offset;
            assert_eq!(
                &visible_page.page,
                &full.pages[index],
                "windowed page {index} of {} differs from the full layout",
                full.pages.len()
            );
        }
        if window.resumed_at_page > 0 {
            resumed_from_a_checkpoint += 1;
        }
    }
    assert_eq!(
        resumed_from_a_checkpoint, 3,
        "every window this deep must have resumed from a recorded checkpoint, \
         or the resume path is not what produced these pages"
    );
}

#[test]
fn a_deep_window_of_a_stateful_document_equals_the_full_layout() {
    let shaper = ParleyShaper::new();
    let doc = contextual(2_500);
    let full = paginate_document(&doc, &shaper);
    let measures = measures_of(&doc, &shaper);
    assert_eq!(measures.resume(), FlowResume::FromStart);
    assert!(
        !measures.checkpoints.is_empty(),
        "the fixture must be long enough to record a checkpoint ({} pages)",
        full.pages.len()
    );

    let last = full.pages.len() - 1;
    let past_first_checkpoint =
        (measures.checkpoints[0].page_index as usize + DEFAULT_LEAD_PAGES + 1).min(last);
    let mut resumed_from_a_checkpoint = 0;
    for start in [past_first_checkpoint, last] {
        let visible = PageRange::new(start, (start + 1).min(full.pages.len()));
        let window = window_of(&doc, &shaper, &measures, visible, WindowPolicy::default());
        assert!(!window.viewport.pages.is_empty());
        for (offset, visible_page) in window.viewport.pages.iter().enumerate() {
            let index = window.range.start + offset;
            assert_eq!(
                &visible_page.page, &full.pages[index],
                "windowed page {index} of a stateful document differs from the full layout"
            );
        }
        if window.resumed_at_page > 0 {
            resumed_from_a_checkpoint += 1;
        }
    }
    assert_eq!(
        resumed_from_a_checkpoint, 2,
        "both windows must have resumed from a recorded checkpoint"
    );
}

#[test]
fn a_plain_prose_document_can_resume_a_flow_at_any_block() {
    let shaper = ParleyShaper::new();
    let measures = measures_of(&plain(200), &shaper);
    assert_eq!(
        measures.resume(),
        FlowResume::AnyBlock,
        "plain prose carries no cross-block flow state"
    );
}

#[test]
fn a_contextually_spaced_document_must_flow_from_the_start() {
    let shaper = ParleyShaper::new();
    let measures = measures_of(&contextual(200), &shaper);
    assert_eq!(
        measures.resume(),
        FlowResume::FromStart,
        "contextual spacing carries state across a block boundary"
    );
}

#[test]
fn each_refusal_is_reachable_and_names_its_own_reason() {
    let shaper = ParleyShaper::new();

    let mut two_sections = Definitions {
        sections: vec![section(9), section(11)],
        ..Definitions::default()
    };
    two_sections.settings = Default::default();
    let multi_section = document_with(prose(40, 60_000), two_sections);

    let mut columns = section(9);
    columns.columns.count = 2;
    let multi_column = document_with(
        prose(40, 61_000),
        Definitions {
            sections: vec![columns],
            ..Definitions::default()
        },
    );

    let mut numbered_lines = section(9);
    numbered_lines.line_numbering = LineNumbering {
        start: Some(1),
        count_by: Some(1),
        distance: None,
        restart: Some(LineNumberRestart::NewPage),
    };
    let line_numbered = document_with(
        prose(40, 62_000),
        Definitions {
            sections: vec![numbered_lines],
            ..Definitions::default()
        },
    );

    let mut media = Definitions {
        sections: vec![section(9)],
        ..Definitions::default()
    };
    media.media.insert(
        MediaId::new(node(63_500)),
        MediaReference {
            relationship_id: "rId7".to_owned(),
            media_type: "image/png".to_owned(),
            part_name: "word/media/image1.png".to_owned(),
        },
    );
    let mut floated = prose(40, 63_000);
    floated.push(BlockNode::Paragraph(Paragraph {
        id: node(63_900),
        properties: ParagraphProperties::default().into(),
        inlines: vec![InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
            hyperlink: None,
            opacity: None,
            id: node(63_901),
            media: MediaId::new(node(63_500)),
            extent: Extent {
                width_emu: 914_400,
                height_emu: 914_400,
            },
            anchor: DrawingAnchor {
                horizontal: AnchorHorizontal {
                    relative_from: HorizontalAnchor::Column,
                    position: HorizontalPosition::Offset(0),
                },
                vertical: AnchorVertical {
                    relative_from: VerticalAnchor::Paragraph,
                    position: VerticalPosition::Offset(0),
                },
                wrap: WrapMode::Square,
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
        }))],
    }));
    let anchored = document_with(floated, media);

    let cases: Vec<(&str, Document, NotWindowable)> = vec![
        (
            "an anchored drawing",
            anchored,
            NotWindowable::AnchoredFloats,
        ),
        (
            "two sections",
            multi_section,
            NotWindowable::MultipleSections,
        ),
        ("two columns", multi_column, NotWindowable::MultipleColumns),
        (
            "line numbering",
            line_numbered,
            NotWindowable::LineNumbering,
        ),
    ];
    for (name, doc, expected) in cases {
        let refusal = measure_document(&doc, &shaper).err();
        assert_eq!(
            refusal,
            Some(expected),
            "{name}: expected the windowed path to refuse with {expected:?}"
        );
        assert!(
            !expected.reason().is_empty(),
            "{name}: a refusal must be able to say what it found"
        );
        assert!(
            !paginate_document(&doc, &shaper).pages.is_empty(),
            "{name}: the full driver must still be able to lay this out"
        );
    }
}

#[test]
fn the_window_policy_widens_by_a_screenful_and_clamps() {
    let policy = WindowPolicy {
        budget_bytes: DEFAULT_PAINT_BUDGET_BYTES,
        lead_pages: 2,
    };
    assert_eq!(
        policy.window_for(PageRange::new(10, 12), 100),
        PageRange::new(8, 14)
    );
    assert_eq!(
        policy.window_for(PageRange::new(0, 2), 100),
        PageRange::new(0, 4)
    );
    assert_eq!(
        policy.window_for(PageRange::new(98, 100), 100),
        PageRange::new(96, 100)
    );
}

#[test]
fn a_tight_byte_budget_still_builds_every_visible_page() {
    let shaper = ParleyShaper::new();
    let doc = plain(200);
    let measures = measures_of(&doc, &shaper);
    let full = paginate_document(&doc, &shaper);
    let one_page = page_paint_bytes(&full.pages[0]);
    assert!(one_page > 0, "a page of prose must cost something to paint");

    let visible = PageRange::new(10, 12);
    let starved = window_of(
        &doc,
        &shaper,
        &measures,
        visible,
        WindowPolicy {
            budget_bytes: 1,
            lead_pages: 4,
        },
    );
    assert!(
        starved.viewport.pages.len() < 10,
        "a starved window must drop its lead pages"
    );
    let built: Vec<u32> = starved
        .viewport
        .pages
        .iter()
        .map(|p| p.page.number)
        .collect();
    assert!(
        built.contains(&full.pages[10].number),
        "the visible page must be built whatever the budget says (built {built:?})"
    );

    let generous = window_of(
        &doc,
        &shaper,
        &measures,
        visible,
        WindowPolicy {
            budget_bytes: DEFAULT_PAINT_BUDGET_BYTES,
            lead_pages: 4,
        },
    );
    assert!(
        generous.viewport.pages.len() > starved.viewport.pages.len(),
        "a generous budget must build more than a starved one"
    );
    assert_eq!(
        generous.bytes,
        generous
            .viewport
            .pages
            .iter()
            .map(|p| page_paint_bytes(&p.page))
            .sum::<usize>(),
        "the reported byte cost must be the cost of what was built"
    );
}

#[test]
fn a_window_in_a_resumable_document_shapes_only_what_it_needs() {
    let shaper = ParleyShaper::new();
    let doc = plain(3_000);
    let measures = measures_of(&doc, &shaper);
    assert_eq!(measures.resume(), FlowResume::AnyBlock);
    let total = measures.page_count();
    let window = window_of(
        &doc,
        &shaper,
        &measures,
        PageRange::new(total - 2, total),
        WindowPolicy::default(),
    );
    assert!(
        window.shaped_fragments < doc.body().len() / 4,
        "a window at the end of a {}-block document re-shaped {} fragments; \
         resuming from a checkpoint must cost far less than the document",
        doc.body().len(),
        window.shaped_fragments
    );
}

#[test]
fn the_page_geometry_a_window_uses_is_the_document_geometry() {
    let shaper = ParleyShaper::new();
    let doc = plain(20);
    let measures = measures_of(&doc, &shaper);
    assert_eq!(
        measures.config().page_size,
        document_page_config(&doc).page_size
    );
    assert!(measures.config().content_area().size.width > Twip::ZERO);
}

#[test]
fn no_anchored_object_means_no_floats() {
    let shaper = ParleyShaper::new();
    for (name, doc) in windowable_corpus() {
        assert!(
            measure_document(&doc, &shaper).is_ok(),
            "{name}: expected the corpus to be windowable"
        );
        let full = paginate_document(&doc, &shaper);
        assert!(
            full.pages.iter().all(|page| page.anchored.is_empty()),
            "{name}: the driver accepted a document whose full layout DOES place \
             floats, so the refusal is not the superset it claims to be"
        );
    }
}

fn numbered(count: u64) -> Document {
    let abs_id = AbstractNumberingId::new(node(600));
    let inst_id = NumberingInstanceId::new(node(601));
    let mut definitions = Definitions::default();
    definitions.abstract_numbering.insert(
        abs_id,
        AbstractNumbering {
            levels: vec![NumberingLevel {
                level: 0,
                start: 1,
                num_fmt: Some(NumberFormat::Decimal),
                lvl_text: Some("%1.".to_owned()),
                lvl_jc: None,
                suff: Some(LevelSuffix::Space),
                is_lgl: false,
                paragraph_properties: None,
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
        inst_id,
        NumberingInstance {
            abstract_ref: abs_id,
            overrides: Vec::new(),
        },
    );
    definitions.sections = vec![section(9)];
    document_with(
        (0..count)
            .map(|i| {
                paragraph(
                    60_000 + i * 2,
                    ParagraphProperties {
                        numbering: Some(NumberingRef {
                            instance: inst_id,
                            level: 0,
                        }),
                        ..ParagraphProperties::default()
                    },
                    &format!(
                        "The quick brown fox jumps over the lazy dog while the \
                         editor reflows this paragraph{}",
                        " x".repeat((i % 30) as usize),
                    ),
                )
            })
            .collect(),
        definitions,
    )
}

#[test]
fn measuring_in_chunks_equals_measuring_whole() {
    let shaper = ParleyShaper::new();
    for (name, document) in [
        ("prose", plain(240)),
        ("contextual spacing", contextual(240)),
        ("numbered list", numbered(240)),
    ] {
        let whole = measure_document(&document, &shaper).expect("windowable");
        assert!(whole.is_complete(), "{name}: a whole measure is complete");

        for budget in [1, 2, 7, 64, 238] {
            let mut chunked =
                measure_document_prefix(&document, &shaper, budget).expect("windowable");
            assert!(
                !chunked.is_complete(),
                "{name}/{budget}: a prefix of a 240-block document is not the whole of it",
            );
            let mut rounds = 0;
            while !extend_measures(&mut chunked, &document, &shaper, budget) {
                rounds += 1;
                assert!(
                    rounds < 1_000,
                    "{name}/{budget}: extension did not terminate"
                );
            }
            assert_eq!(
                chunked.progress(),
                whole.progress(),
                "{name}/{budget}: every block measured",
            );
            assert_eq!(
                chunked.pages, whole.pages,
                "{name}/{budget}: a chunked measure must produce the SAME pages, \
                 not similar ones",
            );
            assert_eq!(
                chunked.checkpoints, whole.checkpoints,
                "{name}/{budget}: and the same checkpoints, or a window resumed \
                 from one lands somewhere the whole pass never put a page",
            );
        }
    }
}

#[test]
fn extending_a_prefix_never_moves_a_page_it_already_reported() {
    let shaper = ParleyShaper::new();
    let document = contextual(200);
    let mut measures = measure_document_prefix(&document, &shaper, 16).expect("windowable");
    let mut settled: Vec<PageOutline> = Vec::new();
    loop {
        let reported = &measures.pages[..measures.pages.len().saturating_sub(1)];
        assert!(
            reported.starts_with(&settled),
            "a page already reported was rewritten by a later extension",
        );
        settled = reported.to_vec();
        if extend_measures(&mut measures, &document, &shaper, 16) {
            break;
        }
    }
    assert_eq!(
        measures.pages,
        measure_document(&document, &shaper)
            .expect("windowable")
            .pages,
    );
}

#[test]
fn the_page_count_is_marked_inexact_until_the_document_is_measured() {
    let shaper = ParleyShaper::new();
    let document = plain(400);
    let mut measures = measure_document_prefix(&document, &shaper, 40).expect("windowable");
    assert!(!measures.is_complete());
    assert!(
        measures.estimated_page_count() > measures.page_count(),
        "an estimate that equals the measured count reads as exact and is not",
    );
    while !extend_measures(&mut measures, &document, &shaper, 40) {}
    assert!(measures.is_complete());
    assert_eq!(
        measures.estimated_page_count(),
        measures.page_count(),
        "once complete the estimate IS the count",
    );
}
